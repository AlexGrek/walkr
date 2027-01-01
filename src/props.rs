//! Props: voxel models from `assets/models`, scattered over the city, each with one box collider.
//! Models are built at 10x10 voxels per tile (9 cm voxels); the map itself stays at 5x5.

use std::f32::consts::TAU;

use avian3d::prelude::*;
use bevy::prelude::*;
use rand::{RngExt, SeedableRng, rngs::StdRng};

use crate::fallback::FallbackBox;
use crate::world::map::{Ground, HyperMap, SUBHEIGHT_SIZE, TILE_SIZE};

/// Width, height and depth of the chair model: 6 x 10 x 6 voxels.
const CHAIR_SIZE: Vec3 = Vec3::new(0.54, 0.9, 0.54);
/// Chance that a paved tile holds a chair.
const CHAIR_CHANCE: f64 = 1.0 / 30.0;
/// Tiles around the spawn point that stay free, so nobody spawns inside a chair.
const SPAWN_CLEARANCE: i32 = 2;
/// How far a chair may sit off the tile centre, in metres.
const JITTER: f32 = 0.1;

pub struct PropsPlugin {
    /// Usually the world seed, so that one seed always gives one city.
    pub seed: u64,
}

#[derive(Resource)]
struct PropsSeed(u64);

impl Plugin for PropsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(PropsSeed(self.seed))
            .add_systems(Startup, spawn_chairs);
    }
}

/// Where chairs stand (feet, world space) and which way they turn.
fn chair_spots(map: &HyperMap, seed: u64) -> Vec<(Vec3, f32)> {
    let mut tiles: Vec<_> = map
        .tiles()
        .filter(|(at, tile)| {
            tile.ground == Ground::Paving
                && tile.stairs.is_none()
                && at.abs().max_element() > SPAWN_CLEARANCE
        })
        .collect();
    // The map is a hash map; sort so that the seed alone decides the result.
    tiles.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));

    let mut rng = StdRng::seed_from_u64(seed ^ 0xC4A1_5000);
    let mut spots = Vec::new();
    for (at, tile) in tiles {
        if !rng.random_bool(CHAIR_CHANCE) {
            continue;
        }
        let jitter = Vec2::new(
            rng.random_range(-JITTER..=JITTER),
            rng.random_range(-JITTER..=JITTER),
        );
        let centre = (at.as_vec2() + Vec2::splat(0.5)) * TILE_SIZE + jitter;
        let feet = Vec3::new(centre.x, tile.height as f32 * SUBHEIGHT_SIZE, centre.y);
        spots.push((feet, rng.random_range(0.0..TAU)));
    }
    spots
}

fn spawn_chairs(
    mut commands: Commands,
    map: Res<HyperMap>,
    seed: Res<PropsSeed>,
    assets: Res<AssetServer>,
) {
    let model = assets.load(GltfAssetLabel::Scene(0).from_asset("models/chair.glb"));
    for (feet, yaw) in chair_spots(&map, seed.0) {
        commands.spawn((
            Name::new("Chair"),
            Transform::from_translation(feet).with_rotation(Quat::from_rotation_y(yaw)),
            Visibility::default(),
            RigidBody::Static,
            children![
                (WorldAssetRoot(model.clone()), FallbackBox(CHAIR_SIZE)),
                (
                    // The model's origin is at the feet, the box is centred on the body.
                    Collider::cuboid(CHAIR_SIZE.x, CHAIR_SIZE.y, CHAIR_SIZE.z),
                    Transform::from_xyz(0.0, CHAIR_SIZE.y / 2.0, 0.0),
                ),
            ],
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::Tile;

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
    fn same_seed_same_chairs() {
        let map = plaza();
        assert_eq!(chair_spots(&map, 7), chair_spots(&map, 7));
        assert_ne!(chair_spots(&map, 7), chair_spots(&map, 8));
    }

    #[test]
    fn chairs_stand_on_the_ground_and_away_from_spawn() {
        let spots = chair_spots(&plaza(), 1);
        assert!(!spots.is_empty());
        for (feet, _) in spots {
            assert_eq!(feet.y, 10.0 * SUBHEIGHT_SIZE);
            let tile = (feet.xz() / TILE_SIZE).floor().as_ivec2();
            assert!(tile.abs().max_element() > SPAWN_CLEARANCE);
        }
    }
}
