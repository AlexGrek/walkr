//! Props: voxel models from `assets/models`, scattered over the city, each with one box collider.
//! Models are built at 10x10 voxels per tile (9 cm voxels); the map itself stays at 5x5.

use std::f32::consts::TAU;

use bevy::prelude::*;
use rand::{RngExt, SeedableRng, rngs::StdRng};

use super::generator::zone;
use super::parts::{Extra, wants};
use super::pipes::PipeMap;
use super::power::PowerMap;
use super::structure::Structure;
use super::zones::{Zone, spawn_piece};
use super::{WorldConfig, WorldSetup};
use crate::core::session::game_start;
use crate::world::map::{Ground, HyperMap, SUBHEIGHT_SIZE, TILE_SIZE};

/// One kind of prop: its model, its box (width, height, depth; 9 cm voxels) and how likely a paved tile holds it.
struct Kind {
    name: &'static str,
    model: &'static str,
    size: Vec3,
    chance: f64,
}

const KINDS: [Kind; 9] = [
    Kind {
        name: "Chair",
        model: "chair",
        size: Vec3::new(0.54, 0.9, 0.54),
        chance: 1.0 / 30.0,
    },
    Kind {
        name: "Trash can",
        model: "trash_can",
        size: Vec3::new(0.54, 0.81, 0.54),
        chance: 1.0 / 40.0,
    },
    Kind {
        name: "Toilet",
        model: "toilet",
        size: Vec3::new(0.54, 0.81, 0.72),
        chance: 1.0 / 80.0,
    },
    Kind {
        name: "Hydrant",
        model: "hydrant",
        size: Vec3::new(0.54, 0.72, 0.54),
        chance: 1.0 / 60.0,
    },
    Kind {
        name: "Table",
        model: "table",
        size: Vec3::new(0.72, 0.72, 0.72),
        chance: 1.0 / 200.0,
    },
    // Crates move when pushed, see `super::crates`.
    Kind {
        name: "Crate",
        model: "crate_cardboard_small",
        size: Vec3::splat(0.45),
        chance: 1.0 / 400.0,
    },
    Kind {
        name: "Crate",
        model: "crate_cardboard_medium",
        size: Vec3::splat(0.9),
        chance: 1.0 / 400.0,
    },
    Kind {
        name: "Crate",
        model: "crate_plastic_small",
        size: Vec3::splat(0.45),
        chance: 1.0 / 400.0,
    },
    Kind {
        name: "Crate",
        model: "crate_wood_medium",
        size: Vec3::splat(0.9),
        chance: 1.0 / 400.0,
    },
];
/// Tiles around the spawn point that stay free, so nobody spawns inside a prop.
const SPAWN_CLEARANCE: i32 = 2;
/// How far a prop may sit off the tile centre, in metres.
const JITTER: f32 = 0.1;

pub struct PropsPlugin;

impl Plugin for PropsPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(
            start,
            spawn_props
                .in_set(WorldSetup::Spawn)
                .run_if(wants(Extra::Props)),
        );
    }
}

/// Whether the tile or one around it has a wall. Props there could seal a doorway or the way round.
pub(crate) fn near_wall(map: &HyperMap, at: IVec2, height: i32) -> bool {
    (-1..=1)
        .flat_map(|y| (-1..=1).map(move |x| at + IVec2::new(x, y)))
        .flat_map(|at| map.column(at))
        .any(|tile| tile.height == height && tile.walls.contains(&true))
}

/// Index into `KINDS`, where the prop stands (feet, world space) and which way it turns.
fn prop_spots(
    map: &HyperMap,
    structure: &Structure,
    pipes: &PipeMap,
    power: &PowerMap,
    seed: u64,
) -> Vec<(usize, Vec3, f32)> {
    let mut tiles: Vec<_> = map
        .tiles()
        .filter(|(at, tile)| {
            tile.ground == Ground::Paving
                // The other zones have their own furniture.
                && zone(map, *at) == Zone::Chaotic
                && tile.stairs.is_none()
                && !near_wall(map, *at, tile.height)
                && at.abs().max_element() > SPAWN_CLEARANCE
                // Pipes may stand on the tile, and a prop would sit inside them.
                && !pipes.0.keys().any(|cell| cell.truncate() == *at)
                && !power.claimed.contains(at)
                && !structure.fills(*at, tile.height, tile.height + 1)
        })
        .collect();
    // The map is a hash map; sort so that the seed alone decides the result.
    tiles.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));

    let mut rng = StdRng::seed_from_u64(seed ^ 0xC4A1_5000);
    let mut spots = Vec::new();
    for (at, tile) in tiles {
        // One roll per tile picks at most one kind; the chances add up.
        let mut roll: f64 = rng.random();
        let Some(kind) = KINDS.iter().position(|k| {
            roll -= k.chance;
            roll < 0.0
        }) else {
            continue;
        };
        let jitter = Vec2::new(
            rng.random_range(-JITTER..=JITTER),
            rng.random_range(-JITTER..=JITTER),
        );
        let centre = (at.as_vec2() + Vec2::splat(0.5)) * TILE_SIZE + jitter;
        let feet = Vec3::new(centre.x, tile.height as f32 * SUBHEIGHT_SIZE, centre.y);
        spots.push((kind, feet, rng.random_range(0.0..TAU)));
    }
    spots
}

fn spawn_props(
    mut commands: Commands,
    map: Res<HyperMap>,
    structure: Res<Structure>,
    pipes: Res<PipeMap>,
    power: Res<PowerMap>,
    config: Res<WorldConfig>,
    assets: Res<AssetServer>,
) {
    for (kind, feet, yaw) in prop_spots(&map, &structure, &pipes, &power, config.seed) {
        let Kind {
            name, model, size, ..
        } = KINDS[kind];
        let place = Transform::from_translation(feet).with_rotation(Quat::from_rotation_y(yaw));
        spawn_piece(&mut commands, &assets, name, model, size, place);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::Tile;

    fn spots(map: &HyperMap, seed: u64) -> Vec<(usize, Vec3, f32)> {
        let (structure, pipes, power) = Default::default();
        prop_spots(map, &structure, &pipes, &power, seed)
    }

    fn plaza() -> HyperMap {
        let mut map = HyperMap::default();
        for x in -20..20 {
            for y in -20..20 {
                map.set(IVec2::new(x, y), Tile::flat(Ground::Paving, 10));
            }
        }
        map
    }

    #[test]
    fn same_seed_same_props() {
        let map = plaza();
        assert_eq!(spots(&map, 7), spots(&map, 7));
        assert_ne!(spots(&map, 7), spots(&map, 8));
    }

    #[test]
    fn props_keep_off_walls_and_the_tiles_around_them() {
        let mut map = plaza();
        // Two lines of walls with a doorway two tiles wide, at y = 10.
        let door = 0..2;
        for x in (-20..20).filter(|x| !door.contains(x)) {
            let tile = Tile::flat(Ground::Paving, 10).walled(IVec2::Y);
            map.set(IVec2::new(x, 10), tile);
        }
        for seed in 0..20 {
            for (_, feet, _) in spots(&map, seed) {
                let y = (feet.z / TILE_SIZE).floor() as i32;
                assert!(!(9..=11).contains(&y), "seed {seed}: {feet}");
            }
        }
    }

    #[test]
    fn props_stand_on_the_ground_and_away_from_spawn() {
        let spots = spots(&plaza(), 1);
        // Every kind turns up on a big plaza.
        for (kind, k) in KINDS.iter().enumerate() {
            assert!(spots.iter().any(|s| s.0 == kind), "{}", k.name);
        }
        for (_, feet, _) in spots {
            assert_eq!(feet.y, 10.0 * SUBHEIGHT_SIZE);
            let tile = (feet.xz() / TILE_SIZE).floor().as_ivec2();
            assert!(tile.abs().max_element() > SPAWN_CLEARANCE);
        }
    }
}
