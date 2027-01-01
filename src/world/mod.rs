//! The static world: a generated [`HyperMap`], drawn as voxels and walked on as a smooth surface.

mod faces;
mod generator;
pub mod map;
mod mesh;
mod mode;
pub(crate) mod pipes;
pub(crate) mod power;
pub(crate) mod props;
pub(crate) mod structure;
#[cfg(test)]
pub use generator::build;
#[cfg(test)]
pub use mesh::collider;
pub use mode::Mode;

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{core::session::game_start, rendering::palette::CityPalette};

use map::{HyperMap, LEVEL, SUBHEIGHT_SIZE};

/// Platform levels between the lowest platform and the death trigger.
const DEATH_DEPTH: i32 = 10;

/// World height below which a falling player dies.
#[derive(Resource)]
pub struct DeathHeight(pub f32);

#[derive(Resource)]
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
        .add_systems(start, generate_map.in_set(WorldSetup::Map))
        .add_systems(
            start,
            (spawn_map, structure::spawn::spawn_structure).in_set(WorldSetup::Spawn),
        );
    }
}

fn generate_map(mut commands: Commands, config: Res<WorldConfig>) {
    let WorldConfig { seed, mode } = *config;
    let mode_name = mode.name();
    info!("Map seed {seed}, pass `--seed {seed} --mode {mode_name}` to play it again");
    let (map, structure) = generator::build(seed, mode);
    let lowest = map.tiles().map(|(_, tile)| tile.height).min().unwrap_or(0);
    let death = (lowest - DEATH_DEPTH * LEVEL) as f32 * SUBHEIGHT_SIZE;
    commands.insert_resource(map);
    commands.insert_resource(structure);
    commands.insert_resource(DeathHeight(death));
}

fn spawn_map(
    mut commands: Commands,
    config: Res<WorldConfig>,
    map: Res<HyperMap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    // One collider for the whole map: chunk seams would trip the player.
    commands.spawn((
        Name::new("Ground"),
        RigidBody::Static,
        mesh::collider(&map),
        Transform::default(),
    ));

    // The tint multiplies the voxel colours already stored in the mesh vertices.
    let material = materials.add(StandardMaterial {
        base_color: CityPalette::from_seed(config.seed).surface_tint(),
        base_color_texture: Some(images.add(faces::voxel_texture())),
        perceptual_roughness: 0.95,
        ..default()
    });
    for chunk in map.chunks() {
        commands.spawn((
            Name::new(format!("Chunk {chunk}")),
            Mesh3d(meshes.add(mesh::chunk_mesh(&map, chunk))),
            MeshMaterial3d(material.clone()),
        ));
    }
}
