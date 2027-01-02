//! Picks the patrols from the seed and spawns an enemy on each.

use std::{collections::BTreeMap, ops::RangeInclusive};

use bevy::{light::NotShadowCaster, prelude::*};
use rand::{
    SeedableRng,
    rngs::StdRng,
    seq::{IndexedRandom, SliceRandom},
};

use avian3d::prelude::*;

use super::{Enemy, RADIUS, hover_point, is_open, path, path::Place, sight::VIEW_RANGE};
use crate::core::session::{GamePhase, game_is_playing};
use crate::player::SpawnPoint;
use crate::world::{
    MapCollider, WorldConfig, block,
    doors::Panel,
    map::{Ground, HyperMap, LEVEL, TILE_SIZE},
    parts::{Extra, wants},
};

const COUNT: usize = 60;
/// Patrols to try before settling for fewer enemies.
const ATTEMPTS: usize = 1000;
/// Tiles between the ends of a patrol, along the longer axis.
const PATROL_SPAN: RangeInclusive<i32> = 8..=20;
/// Longest way between the ends of a patrol, in tiles.
const PATROL_LENGTH: usize = 40;
/// Tiles to look at for one patrol. Failing searches run to this limit, and all patrols are planned
/// in one tick.
const PATROL_SEARCH: usize = 600;

pub(super) const GLOW: f32 = 1.5;
const LIGHT_INTENSITY: f32 = 60_000.0;
const LIGHT_RANGE: f32 = 5.0;

pub(super) fn plugin(app: &mut App) {
    // After the first physics tick of the world, because patrols avoid what physics knows of.
    app.add_systems(
        FixedLast,
        spawn_enemies.run_if(
            game_is_playing
                .and_then(resource_exists::<HyperMap>)
                .and_then(any_match_filter::<Added<MapCollider>>)
                .and_then(wants(Extra::Enemies)),
        ),
    );
}

/// Patrols between random tiles, none within an enemy's view of `spawn` (world xz). Attempts take
/// turns over the blocks of every level, so enemies spread evenly over the city.
pub(super) fn patrols(
    map: &HyperMap,
    open: impl Fn(Place) -> bool,
    seed: u64,
    spawn: Vec2,
) -> Vec<Vec<Place>> {
    let mut ends: Vec<Place> = map
        .tiles()
        .filter(|(_, tile)| tile.stairs.is_none() && tile.ground != Ground::Roof)
        .collect();
    // The map is a hash map; sort so that the seed alone decides the result.
    ends.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));
    let mut rng = StdRng::seed_from_u64(seed ^ 0xE7E5_0000);
    // Ordered, again so that the seed alone decides the result.
    let mut cells: BTreeMap<_, Vec<Place>> = BTreeMap::new();
    for &place in &ends {
        let cell = block(place.0);
        cells
            .entry((cell.x, cell.y, place.1.height.div_euclid(LEVEL)))
            .or_default()
            .push(place);
    }
    let mut cells: Vec<_> = cells.into_values().collect();
    cells.shuffle(&mut rng);
    (0..ATTEMPTS)
        .filter_map(|attempt| {
            let starts = cells.get(attempt.checked_rem(cells.len())?)?;
            let &from = starts.choose(&mut rng)?;
            let near: Vec<_> = ends
                .iter()
                .filter(|(at, tile)| {
                    // Farther levels are seldom in reach, and searching for them is slow.
                    PATROL_SPAN.contains(&(at - from.0).abs().max_element())
                        && (tile.height - from.1.height).abs() <= LEVEL
                })
                .collect();
            let &&to = near.choose(&mut rng)?;
            if !open(from) || !open(to) {
                return None;
            }
            path::find(map, &open, from, to, PATROL_SEARCH).filter(|path| {
                path.len() <= PATROL_LENGTH
                    && path
                        .iter()
                        .all(|(at, _)| (at.as_vec2() * TILE_SIZE).distance(spawn) > VIEW_RANGE)
            })
        })
        .take(COUNT)
        .collect()
}

fn spawn_enemies(
    mut commands: Commands,
    map: Res<HyperMap>,
    (config, spawn): (Res<WorldConfig>, Option<Res<SpawnPoint>>),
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
    let spawn = spawn.map_or(Vec2::ZERO, |spawn| spawn.position.xz());
    let open = |place| is_open(&spatial, &filter, place);
    for patrol in patrols(&map, open, config.seed, spawn) {
        commands.spawn((
            Name::new("Enemy"),
            DespawnOnExit(GamePhase::Playing),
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
