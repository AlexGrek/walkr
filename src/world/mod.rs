//! The static world: a generated [`HyperMap`], drawn as voxels and walked on as a smooth surface.

pub(crate) mod crates;
pub(crate) mod doors;
mod faces;
mod generator;
pub(crate) mod hoists;
pub(crate) mod lifts;
pub mod map;
mod material;
mod mesh;
mod mode;
pub(crate) mod parts;
pub(crate) mod pipes;
pub(crate) mod power;
pub(crate) mod props;
pub(crate) mod stations;
pub(crate) mod structure;
pub(crate) mod zones;
pub(crate) use generator::block;
#[cfg(test)]
pub use generator::build;
#[cfg(test)]
pub use mesh::collider;
pub use mode::Mode;
pub use parts::MapPart;

use avian3d::prelude::*;
use bevy::{light::NotShadowCaster, platform::collections::HashMap, prelude::*};

use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};

use crate::{
    core::session::{GamePhase, LoadProgress, game_start, has_phases},
    player::SpawnPoint,
    rendering::palette::CityPalette,
};

use map::{HyperMap, LEVEL, SUBHEIGHT_SIZE, WallMaterial};
use parts::Extra;
use stations::Stations;
use structure::Structure;

/// Platform levels between the lowest platform and the death trigger.
const DEATH_DEPTH: i32 = 10;

/// The one collider of the whole map: floors, stairs and walls.
#[derive(Component)]
pub struct MapCollider;

/// World height below which a falling player dies.
#[derive(Resource)]
pub struct DeathHeight(pub f32);

#[derive(Resource, Clone, Copy)]
pub struct WorldConfig {
    /// The same seed always builds the same city.
    pub seed: u64,
    pub mode: Mode,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum WorldSetup {
    Map,
    Pipes,
    Power,
    Spawn,
}

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.configure_sets(
            start,
            (
                WorldSetup::Map,
                WorldSetup::Pipes,
                WorldSetup::Power,
                WorldSetup::Spawn,
            )
                .chain(),
        )
        .add_systems(
            start,
            (spawn_map, structure::spawn::spawn_structure).in_set(WorldSetup::Spawn),
        );
        if has_phases(app) {
            app.add_systems(OnEnter(GamePhase::Loading), start_loading)
                .add_systems(OnExit(GamePhase::Playing), clear_world)
                .add_systems(Update, finish_loading.run_if(in_state(GamePhase::Loading)));
        } else {
            app.add_systems(start, generate_map.in_set(WorldSetup::Map));
        }
    }
}

fn clear_world(mut commands: Commands, phase: Option<Res<State<GamePhase>>>) {
    commands.remove_resource::<HyperMap>();
    commands.remove_resource::<Structure>();
    commands.remove_resource::<DeathHeight>();
    commands.remove_resource::<Stations>();
    commands.remove_resource::<SpawnPoint>();
    // On exit, the state already holds the destination. Restart reloads these same inputs.
    if phase.is_none_or(|phase| *phase.get() != GamePhase::Loading) {
        commands.remove_resource::<WorldConfig>();
        commands.remove_resource::<MapPart>();
    }
}

/// The map and everything drawn or collided from it, built off the main thread.
struct Built {
    map: HyperMap,
    structure: Structure,
    stations: Option<Stations>,
    parts: MapParts,
}

/// The collider and chunk meshes of the map, waiting for `spawn_map`.
#[derive(Resource)]
struct MapParts {
    collider: Collider,
    chunks: Vec<(IVec2, mesh::ChunkMeshes)>,
}

#[derive(Resource)]
struct LoadTask(Task<Built>);

/// `part` replaces the generated city.
fn build_world(config: &WorldConfig, part: Option<&MapPart>, progress: &LoadProgress) -> Built {
    let WorldConfig { seed, mode } = *config;
    progress.set_total(1);
    let (map, mut structure) = if let Some(part) = part {
        info!("Playing a custom map with seed {seed}");
        let map = part
            .map()
            .expect("a custom map is checked when it is loaded");
        let mut structure = Structure::default();
        for furniture in &map.furniture {
            let (low, high) = furniture.tiles();
            let top = furniture.height + furniture.kind.voxels().z;
            structure.furnish(low, high, furniture.height, top);
        }
        (map, structure)
    } else {
        let mode_name = mode.name();
        info!("Map seed {seed}, pass `--seed {seed} --mode {mode_name}` to play it again");
        generator::build(seed, mode)
    };
    let stations = part
        .is_none_or(|part| part.extras.contains(&Extra::Stations))
        .then(|| stations::generator::generate(&map, &mut structure, mode, seed));
    let chunks: Vec<_> = map.chunks().collect();
    // Steps: the map, the collider, then each chunk, which take nearly all the time.
    progress.set_total(2 + chunks.len() as u32);
    progress.step();
    let collider = mesh::collider(&map);
    progress.step();
    let chunks = chunks
        .into_iter()
        .map(|chunk| {
            let meshes = mesh::chunk_meshes(&map, chunk);
            progress.step();
            (chunk, meshes)
        })
        .collect();
    Built {
        map,
        structure,
        stations,
        parts: MapParts { collider, chunks },
    }
}

fn insert(
    commands: &mut Commands,
    Built {
        map,
        structure,
        stations,
        parts,
    }: Built,
) {
    // The player arrives, and respawns, in the first station's cab, facing the square.
    if let Some(arrival) = stations.as_ref().and_then(|stations| stations.list.first()) {
        let facing = -arrival.out.as_vec2();
        let feet = arrival.dock().translation;
        commands.insert_resource(SpawnPoint::standing(
            feet,
            Vec3::new(facing.x, 0.0, facing.y),
        ));
    }
    if let Some(stations) = stations {
        commands.insert_resource(stations);
    }
    let lowest = map.tiles().map(|(_, tile)| tile.height).min().unwrap_or(0);
    let death = (lowest - DEATH_DEPTH * LEVEL) as f32 * SUBHEIGHT_SIZE;
    commands.insert_resource(map);
    commands.insert_resource(structure);
    commands.insert_resource(parts);
    commands.insert_resource(DeathHeight(death));
}

/// Without phases, as in headless tests, the city is built at once.
fn generate_map(mut commands: Commands, config: Res<WorldConfig>, part: Option<Res<MapPart>>) {
    insert(
        &mut commands,
        build_world(&config, part.as_deref(), &LoadProgress::default()),
    );
}

fn start_loading(mut commands: Commands, config: Res<WorldConfig>, part: Option<Res<MapPart>>) {
    let (config, progress) = (*config, LoadProgress::default());
    let part = part.as_deref().cloned();
    let shared = progress.clone();
    let task = AsyncComputeTaskPool::get()
        .spawn(async move { build_world(&config, part.as_ref(), &shared) });
    commands.insert_resource(progress);
    commands.insert_resource(LoadTask(task));
}

/// The rest of the world (pipes, power, props) is quick and builds on entering `Playing`.
fn finish_loading(
    mut task: ResMut<LoadTask>,
    mut next: ResMut<NextState<GamePhase>>,
    mut commands: Commands,
) {
    if let Some(built) = check_ready(&mut task.0) {
        insert(&mut commands, built);
        commands.remove_resource::<LoadTask>();
        commands.remove_resource::<LoadProgress>();
        next.set(GamePhase::Playing);
    }
}

fn spawn_map(
    mut commands: Commands,
    config: Res<WorldConfig>,
    mut parts: ResMut<MapParts>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    // One collider for the whole map: chunk seams would trip the player.
    commands.spawn((
        Name::new("Ground"),
        DespawnOnExit(GamePhase::Playing),
        MapCollider,
        RigidBody::Static,
        parts.collider.clone(),
        Transform::default(),
    ));

    let tint = CityPalette::from_seed(config.seed).surface_tint();
    let surfaces: HashMap<_, _> = WallMaterial::ALL
        .into_iter()
        .map(Some)
        .chain([None])
        .map(|material| {
            let surface = material::surface(material, tint, &mut images);
            (material, materials.add(surface))
        })
        .collect();
    for (chunk, parts) in std::mem::take(&mut parts.chunks) {
        for (material, mesh) in parts {
            let mut part = commands.spawn((
                Name::new(format!("Chunk {chunk} {material:?}")),
                DespawnOnExit(GamePhase::Playing),
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(surfaces[&material].clone()),
            ));
            if material == Some(WallMaterial::Glass) {
                part.insert(NotShadowCaster);
            }
        }
    }
    commands.remove_resource::<MapParts>();
}
