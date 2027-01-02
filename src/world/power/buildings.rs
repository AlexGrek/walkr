//! Power inside the buildings of the zones. Each building has one main panel by an entrance, which a
//! cable under the floor joins to the nearest pole of the city's grid, as a transformer pad is. It
//! feeds every ceiling light of the building, and its lifts.

use std::collections::BTreeMap;

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use rand::{RngExt, SeedableRng, rngs::StdRng};

use super::generator::{centre, facing, pipe_in, world};
use super::{Fixture, Kind, PowerMap};
use crate::world::map::{DIRECTIONS, Ground, HyperMap, LEVEL, SUBTILE_SIZE, TILE_SIZE, Tile};
use crate::world::pipes::PipeMap;

/// Ceiling lights hang on one tile in a square of this many tiles a side.
const SPACING: i32 = 6;
/// In halls, where they reach further.
const HALL_SPACING: i32 = 9;
/// Bottom of a main panel above the floor, in subheights.
const PANEL_BOTTOM: i32 = 9;

/// The building of each of its floor and stairs tiles, by column and height.
type Buildings = HashMap<(IVec2, i32), u32>;

/// Adds the panels and lights. Buildings get area numbers from `first` up. `tiles` are sorted;
/// `obstacles` are the pipes, supports and furniture.
pub(super) fn place(
    power: &mut PowerMap,
    map: &HyperMap,
    obstacles: &PipeMap,
    tiles: &[(IVec2, Tile)],
    first: u32,
    seed: u64,
) {
    let mut rng = StdRng::seed_from_u64(seed ^ 0xB11D_0000);
    let (buildings, count) = buildings(map, tiles, first);
    let poles: Vec<(Vec3, Vec3)> = power
        .fixtures
        .iter()
        .filter(|f| matches!(f.kind, Kind::Pole | Kind::TransformerPole | Kind::LampPost))
        .map(|pole| (pole.transform.translation, pole.terminals[0]))
        .collect();
    for building in first..first + count {
        let Some(panel) = panel(map, obstacles, tiles, &buildings, building, &poles) else {
            continue;
        };
        power.claimed.insert(panel.at);
        power.fixtures.push(panel);
    }

    // The tiles a light could hang over, by building and by how high up that is.
    let mut rooms: HashMap<(u32, bool), Vec<(IVec2, Tile)>> = HashMap::default();
    for &(at, tile) in tiles {
        let Some(&building) = buildings.get(&(at, tile.height)) else {
            continue;
        };
        let above = map.column(at).iter().filter(|t| t.height > tile.height);
        let Some(&ceiling) = above.min_by_key(|t| t.height) else {
            continue;
        };
        let under = ceiling.height - ceiling.thickness;
        if tile.stairs.is_none()
            && tile.walls == [false; 4]
            && ceiling.drops == [0; 4]
            && !pipe_in(obstacles, at, under - 1, under)
        {
            let hall = under - tile.height > LEVEL;
            rooms
                .entry((building, hall))
                .or_default()
                .push((at, ceiling));
        }
    }
    let mut rooms: Vec<_> = rooms.into_iter().collect();
    rooms.sort_by_key(|(key, _)| *key);
    for ((building, hall), spots) in rooms {
        let (kind, spacing) = if hall {
            (Kind::HallLight, HALL_SPACING)
        } else {
            (Kind::RoomLight, SPACING)
        };
        let phase = IVec2::new(rng.random_range(0..spacing), rng.random_range(0..spacing));
        // The spot nearest to each point of the pattern, where a support may be in the way.
        let mut nearest = BTreeMap::new();
        for spot in &spots {
            let cell = (spot.0 - phase + spacing / 2).div_euclid(IVec2::splat(spacing));
            let off = (cell * spacing + phase - spot.0).length_squared();
            let best = nearest.entry((cell.x, cell.y)).or_insert((off, spot));
            if off < best.0 {
                *best = (off, spot);
            }
        }
        let mut chosen: Vec<_> = nearest
            .into_values()
            .filter(|(off, _)| *off <= 4)
            .map(|(_, spot)| spot)
            .collect();
        if chosen.is_empty() {
            // A small shop may lie between the lights of the pattern.
            chosen.push(&spots[spots.len() / 2]);
        }
        for &&(at, ceiling) in &chosen {
            let under = ceiling.height - ceiling.thickness;
            power.fixtures.push(Fixture {
                kind,
                at,
                height: ceiling.height,
                transform: Transform::from_translation(
                    world(centre(at), under) - Vec3::Y * kind.spec().size.y,
                ),
                terminals: Vec::new(),
                area: Some(building),
            });
        }
    }

    power.lift_areas = map
        .lifts
        .iter()
        .map(|lift| buildings.get(&(lift.front.into(), lift.floors[0])).copied())
        .collect();
}

/// Floors and stairs that one can walk between without leaving the building, numbered from `first`
/// up, and how many buildings there are.
fn buildings(map: &HyperMap, tiles: &[(IVec2, Tile)], first: u32) -> (Buildings, u32) {
    let inside = |tile: Tile| tile.ground.is_building() && tile.ground != Ground::Roof;
    let mut buildings = Buildings::default();
    let mut count = 0;
    for &(at, tile) in tiles.iter().filter(|(_, tile)| inside(*tile)) {
        if buildings.contains_key(&(at, tile.height)) {
            continue;
        }
        buildings.insert((at, tile.height), first + count);
        let mut stack = vec![(at, tile)];
        while let Some((at, tile)) = stack.pop() {
            for step in DIRECTIONS {
                if let Some(next) = map.walkable(at, tile, step).filter(|&next| inside(next))
                    && !buildings.contains_key(&(at + step, next.height))
                {
                    buildings.insert((at + step, next.height), first + count);
                    stack.push((at + step, next));
                }
            }
        }
        count += 1;
    }
    (buildings, count)
}

/// On the inside of the wall nearest to an entrance, where nothing stands in front of it. `None`
/// without an entrance, a free wall or a pole.
fn panel(
    map: &HyperMap,
    obstacles: &PipeMap,
    tiles: &[(IVec2, Tile)],
    buildings: &Buildings,
    building: u32,
    poles: &[(Vec3, Vec3)],
) -> Option<Fixture> {
    let here = |at: IVec2, height| buildings.get(&(at, height)) == Some(&building);
    let door = map.doors.iter().find(|door| {
        here(door.at, door.height) && !buildings.contains_key(&(door.at + door.side, door.height))
    })?;
    let size = Kind::MainPanel.spec().size;
    let (at, side) = tiles
        .iter()
        .filter(|(at, tile)| {
            let h = tile.height;
            h == door.height
                && here(*at, h)
                && tile.stairs.is_none()
                && !map.is_doorway(*at, h)
                && !pipe_in(obstacles, *at, h, h + 2 * PANEL_BOTTOM)
        })
        .flat_map(|&(at, tile)| {
            let sides = DIRECTIONS.into_iter();
            sides
                .filter(move |&side| tile.has_wall(side))
                .map(move |side| (at, side))
        })
        .min_by_key(|(at, side)| ((at - door.at).length_squared(), *side != door.side))?;
    let xz = centre(at) + side.as_vec2() * (TILE_SIZE / 2.0 - SUBTILE_SIZE - size.z / 2.0);
    let origin = world(xz, door.height + PANEL_BOTTOM);
    let (_, terminal) = poles
        .iter()
        .min_by(|a, b| a.0.distance(origin).total_cmp(&b.0.distance(origin)))?;
    Some(Fixture {
        kind: Kind::MainPanel,
        at,
        height: door.height,
        transform: Transform::from_translation(origin).with_rotation(facing(-side)),
        terminals: vec![*terminal],
        area: Some(building),
    })
}

#[cfg(test)]
mod tests {
    use super::super::{generator::generate, grid::Grid};
    use super::*;
    use crate::world::{Mode, build, pipes};

    #[test]
    fn every_building_and_lift_runs_on_its_main_panel() {
        let (mut lifts, mut halls) = (0, 0);
        for seed in 0..20 {
            let (map, structure) = build(seed, Mode::ALL[seed as usize % 3]);
            let pipes = pipes::generator::generate(&map, &structure, seed);
            let power = generate(&map, &structure, &pipes, seed);
            let mut tiles: Vec<_> = map.tiles().collect();
            tiles.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));
            let (_, count) = buildings(&map, &tiles, 0);
            let panels: Vec<usize> = (0..power.fixtures.len())
                .filter(|&f| power.fixtures[f].kind == Kind::MainPanel)
                .collect();
            assert_eq!(panels.len(), count as usize, "seed {seed}");

            let mut grid = Grid::new(&power);
            for &f in &panels {
                let panel = &power.fixtures[f];
                let (at, h) = (panel.at, panel.height);
                assert!(!structure.fills(at, h, h + 1), "seed {seed}: {panel:?}");
                let lights: Vec<usize> = (0..power.fixtures.len())
                    .filter(|&l| l != f && power.fixtures[l].area == panel.area)
                    .collect();
                assert!(!lights.is_empty(), "seed {seed}: {panel:?}");
                halls += usize::from(power.fixtures[lights[0]].kind == Kind::HallLight);
                let area = panel.area.unwrap();
                assert!(lights.iter().all(|&l| grid.live(l)), "seed {seed}");
                assert!(grid.area_live(area));
                grid.set_on(f, false);
                assert!(lights.iter().all(|&l| !grid.live(l)), "seed {seed}");
                assert!(!grid.area_live(area));
            }
            assert_eq!(power.lift_areas.len(), map.lifts.len());
            for area in &power.lift_areas {
                let has_panel = |&f: &usize| power.fixtures[f].area == *area;
                assert!(
                    area.is_some() && panels.iter().any(has_panel),
                    "seed {seed}"
                );
                lifts += 1;
            }
        }
        assert!(lifts > 0 && halls > 0);
    }
}
