//! Picks the patrols from the seed and spawns an enemy on each.

use std::ops::RangeInclusive;

use bevy::{light::NotShadowCaster, prelude::*};
use rand::{SeedableRng, rngs::StdRng, seq::IndexedRandom};

use avian3d::prelude::*;

use super::{
    Enemy, RADIUS, SEARCH_LIMIT, hover_point, is_open, path, path::Place, sight::VIEW_RANGE,
};
use crate::world::{
    MapCollider, WorldConfig,
    doors::Panel,
    map::{HyperMap, TILE_SIZE},
    parts::{Extra, wants},
};

const COUNT: usize = 12;
/// Patrols to try before settling for fewer enemies.
const ATTEMPTS: usize = 200;
/// Tiles between the ends of a patrol, along the longer axis.
const PATROL_SPAN: RangeInclusive<i32> = 8..=20;
/// Longest way between the ends of a patrol, in tiles.
const PATROL_LENGTH: usize = 40;

pub(super) const GLOW: f32 = 1.5;
const LIGHT_INTENSITY: f32 = 60_000.0;
const LIGHT_RANGE: f32 = 5.0;

pub(super) fn plugin(app: &mut App) {
    // After the first physics tick of the world, because patrols avoid what physics knows of.
    app.add_systems(
        FixedLast,
        spawn_enemies.run_if(
            resource_exists::<HyperMap>
                .and_then(run_once)
                .and_then(wants(Extra::Enemies)),
        ),
    );
}

/// Patrols between random tiles, none within an enemy's view of the spawn point.
pub(super) fn patrols(map: &HyperMap, open: impl Fn(Place) -> bool, seed: u64) -> Vec<Vec<Place>> {
    let mut ends: Vec<Place> = map
        .tiles()
        .filter(|(_, tile)| tile.stairs.is_none())
        .collect();
    // The map is a hash map; sort so that the seed alone decides the result.
    ends.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));

    let mut rng = StdRng::seed_from_u64(seed ^ 0xE7E5_0000);
    (0..ATTEMPTS)
        .filter_map(|_| {
            let &from = ends.choose(&mut rng)?;
            let near: Vec<_> = ends
                .iter()
                .filter(|(at, _)| PATROL_SPAN.contains(&(at - from.0).abs().max_element()))
                .collect();
            let &&to = near.choose(&mut rng)?;
            if !open(from) || !open(to) {
                return None;
            }
            path::find(map, &open, from, to, SEARCH_LIMIT).filter(|path| {
                path.len() <= PATROL_LENGTH
                    && path
                        .iter()
                        .all(|(at, _)| at.as_vec2().length() * TILE_SIZE > VIEW_RANGE)
            })
        })
        .take(COUNT)
        .collect()
}

fn spawn_enemies(
    mut commands: Commands,
    map: Res<HyperMap>,
    config: Res<WorldConfig>,
    spatial: SpatialQuery,
    (ground, panels): (
        Single<Entity, With<MapCollider>>,
        Query<Entity, With<Panel>>,
    ),
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let filter = SpatialQueryFilter::from_excluded_entities(panels.iter().chain([*ground]));
    let mesh = meshes.add(Sphere::new(RADIUS));
    for patrol in patrols(&map, |place| is_open(&spatial, &filter, place), config.seed) {
        commands.spawn((
            Name::new("Enemy"),
            Transform::from_translation(hover_point(patrol[0])),
            TransformInterpolation,
            Enemy::new(patrol),
            Mesh3d(mesh.clone()),
            // One each, because `paint` recolours it with the mood.
            MeshMaterial3d(materials.add(StandardMaterial::default())),
            NotShadowCaster,
            PointLight {
                intensity: LIGHT_INTENSITY,
                range: LIGHT_RANGE,
                ..default()
            },
        ));
    }
}
