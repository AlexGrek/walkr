//! The static world: a generated [`HyperMap`], drawn as voxels and walked on as a smooth surface.

mod generator;
pub mod map;
mod mesh;

use avian3d::prelude::*;
use bevy::prelude::*;

use map::{HyperMap, LEVEL, SUBHEIGHT_SIZE};

/// Platform levels between the lowest platform and the death trigger.
const DEATH_DEPTH: i32 = 10;

/// World height below which a falling player dies.
#[derive(Resource)]
pub struct DeathHeight(pub f32);

pub struct WorldPlugin {
    /// The same seed always builds the same city.
    pub seed: u64,
}

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        info!(
            "Map seed {}, pass `--seed {}` to play it again",
            self.seed, self.seed
        );
        let map = generator::generate(self.seed);
        let lowest = map.tiles().map(|(_, tile)| tile.height).min().unwrap_or(0);
        let death = (lowest - DEATH_DEPTH * LEVEL) as f32 * SUBHEIGHT_SIZE;
        app.insert_resource(map)
            .insert_resource(DeathHeight(death))
            .add_systems(Startup, spawn_map);
    }
}

fn spawn_map(
    mut commands: Commands,
    map: Res<HyperMap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // One collider for the whole map: chunk seams would trip the player.
    commands.spawn((
        Name::new("Ground"),
        RigidBody::Static,
        mesh::collider(&map),
        Transform::default(),
    ));

    // White, because the colours are in the mesh vertices.
    let material = materials.add(StandardMaterial {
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
