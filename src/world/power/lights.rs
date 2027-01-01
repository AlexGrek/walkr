//! Lights the grid feeds: lamp posts in the pole lines, and short lights and ceiling lights, which
//! have no wire and draw from a box or panel on their area. Those go only on areas with one, so
//! every light is lit while the grid is on.

use std::f32::consts::FRAC_PI_2;

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use rand::{RngExt, SeedableRng, rngs::StdRng};

use super::generator::{HEADROOM, centre, open, pipe_in, world};
use super::{Fixture, Kind, PowerMap, Wire};
use crate::world::generator::BLOCK;
use crate::world::map::{DIRECTIONS, Ground, HyperMap, STAIRS_RISE, SUBHEIGHT_SIZE, Tile};
use crate::world::pipes::PipeMap;

/// Share of plain poles that carry a lamp.
const LAMP_POST_CHANCE: f64 = 1.0 / 3.0;
/// Ceiling lights go on one tile in a square of this many tiles a side.
const CEILING_SPACING: i32 = 8;
/// Height of a ceiling light's housing, in subheights.
const HOUSING: i32 = (Kind::CeilingLight.spec().size.y / SUBHEIGHT_SIZE + 0.5) as i32;
/// How close a wire may pass a ceiling light's housing, in metres.
const WIRE_CLEARANCE: f32 = 0.3;
/// Chance of a short light, per eligible tile.
const SHORT_CHANCE: f64 = 1.0 / 12.0;
/// Fewest tiles between a short light and another short light, a pole or a pad.
const SHORT_SPACING: i32 = 4;
/// Space a short light keeps free of pipes and supports, in subheights: its height and a margin.
const SHORT_TOP: i32 = (Kind::ShortLight.spec().size.y / SUBHEIGHT_SIZE + 0.5) as i32 + 2;

/// The area of each flat tile, by column and surface height.
pub(super) type Areas = HashMap<(IVec2, i32), u32>;

/// The block a tile belongs to. A square lies well inside its block, so cutting areas at block
/// edges splits the streets between squares halfway and gives each square its own area.
pub(super) fn block(at: IVec2) -> IVec2 {
    (at + BLOCK / 2).div_euclid(IVec2::splat(BLOCK))
}

/// Flat tiles at one height whose surfaces join with no wall between them, within one block,
/// numbered in the order of `tiles`: a square and the level stubs of its streets.
pub(super) fn areas(map: &HyperMap, tiles: &[(IVec2, Tile)]) -> Areas {
    let mut areas = Areas::new();
    let mut next = 0;
    for &(at, tile) in tiles.iter().filter(|(_, tile)| tile.stairs.is_none()) {
        if areas.contains_key(&(at, tile.height)) {
            continue;
        }
        areas.insert((at, tile.height), next);
        let mut stack = vec![(at, tile)];
        while let Some((at, tile)) = stack.pop() {
            for step in DIRECTIONS {
                if block(at + step) != block(at) || tile.has_wall(step) {
                    continue;
                }
                let Some(other) = map
                    .joined(at, tile, step)
                    .filter(|other| other.stairs.is_none() && other.height == tile.height)
                    .filter(|other| !other.has_wall(-step))
                else {
                    continue;
                };
                if !areas.contains_key(&(at + step, other.height)) {
                    areas.insert((at + step, other.height), next);
                    stack.push((at + step, other));
                }
            }
        }
        next += 1;
    }
    areas
}

/// Turns some poles into lamp posts and adds short and ceiling lights. `obstacles` are the pipes
/// and supports, and `tiles` are sorted.
pub(super) fn place(
    power: &mut PowerMap,
    map: &HyperMap,
    obstacles: &PipeMap,
    tiles: &[(IVec2, Tile)],
    areas: &Areas,
    seed: u64,
) {
    // A stream of its own, so lights never move the rest of the grid.
    let mut rng = StdRng::seed_from_u64(seed ^ 0x1A4D_0000);
    for pole in power.fixtures.iter_mut().filter(|f| f.kind == Kind::Pole) {
        if rng.random_bool(LAMP_POST_CHANCE) {
            pole.kind = Kind::LampPost;
        }
    }

    let mut fed: Vec<u32> = power
        .fixtures
        .iter()
        .filter(|f| matches!(f.kind, Kind::Box | Kind::Panel))
        .filter_map(|f| f.area)
        .collect();
    fed.sort_unstable();
    fed.dedup();
    let phases: HashMap<u32, IVec2> = fed
        .into_iter()
        .map(|area| {
            let phase = IVec2::new(
                rng.random_range(0..CEILING_SPACING),
                rng.random_range(0..CEILING_SPACING),
            );
            (area, phase)
        })
        .collect();

    let size = Kind::CeilingLight.spec().size;
    for &(at, tile) in tiles {
        let Some(&area) = areas.get(&(at, tile.height)) else {
            continue;
        };
        if phases.get(&area) != Some(&at.rem_euclid(IVec2::splat(CEILING_SPACING))) {
            continue;
        }
        // Tiles have `thickness`, not `THICKNESS`: stairways and the slabs beside them may reach
        // the ground.
        let under = tile.height - tile.thickness;
        // It must light a surface below, and hang above the heads of the people on it.
        let below = map
            .column(at)
            .iter()
            .filter(|other| other.height < tile.height)
            .map(|other| other.height + other.stairs.map_or(0, |_| STAIRS_RISE))
            .max();
        if !below.is_some_and(|top| top + HEADROOM <= under - HOUSING)
            || pipe_in(obstacles, at, under - HOUSING, under)
        {
            continue;
        }
        let origin = world(centre(at), under) - Vec3::Y * size.y;
        if wire_near(
            &power.wires,
            origin + Vec3::Y * size.y / 2.0,
            WIRE_CLEARANCE,
        ) {
            continue;
        }
        let yaw = if rng.random_bool(0.5) { FRAC_PI_2 } else { 0.0 };
        power.fixtures.push(Fixture {
            kind: Kind::CeilingLight,
            at,
            height: tile.height,
            transform: Transform::from_translation(origin)
                .with_rotation(Quat::from_rotation_y(yaw)),
            terminals: Vec::new(),
            area: Some(area),
        });
    }

    for &(at, tile) in tiles {
        let h = tile.height;
        let Some(&area) = areas.get(&(at, h)) else {
            continue;
        };
        // Where a prop could stand, so it never blocks a way a prop would not.
        if !phases.contains_key(&area)
            || tile.ground != Ground::Paving
            || !open(map, at, tile)
            || power.claimed.contains(&at)
            || pipe_in(obstacles, at, h, h + SHORT_TOP)
            || !rng.random_bool(SHORT_CHANCE)
        {
            continue;
        }
        let crowded = power.fixtures.iter().any(|f| {
            matches!(
                f.kind,
                Kind::Pole
                    | Kind::TransformerPole
                    | Kind::TransformerPad
                    | Kind::LampPost
                    | Kind::ShortLight
            ) && (f.at - at).abs().max_element() < SHORT_SPACING
        });
        if crowded {
            continue;
        }
        power.fixtures.push(Fixture {
            kind: Kind::ShortLight,
            at,
            height: h,
            transform: Transform::from_translation(world(centre(at), h)),
            terminals: Vec::new(),
            area: Some(area),
        });
        power.claimed.insert(at);
    }
}

/// Whether a wire passes within `reach` metres of a point, following its sag in eight pieces.
fn wire_near(wires: &[Wire], point: Vec3, reach: f32) -> bool {
    wires.iter().any(|wire| {
        let (low, high) = (
            wire.from.min(wire.to) - Vec3::Y * wire.sag,
            wire.from.max(wire.to),
        );
        if point.distance(point.clamp(low, high)) >= reach {
            return false;
        }
        (0..8).any(|i| {
            let (a, b) = (wire.point(i as f32 / 8.0), wire.point((i + 1) as f32 / 8.0));
            let t = ((point - a).dot(b - a) / (b - a).length_squared().max(f32::EPSILON))
                .clamp(0.0, 1.0);
            point.distance(a.lerp(b, t)) < reach
        })
    })
}
