//! Pipelines: voxel pipe segments laid out by a seeded generator, mostly overhead, sometimes
//! through walls and up through platforms. Each segment is a static body with box colliders.
//!
//! Pipes live on a grid of cells, one tile wide and one layer (0.9 m) high. A cell is addressed by
//! an `IVec3` of tile x, tile y and layer, so `z` is up here, unlike in the world. A pipe joins the
//! neighbouring cells its ports point at.

pub(super) mod generator;

use avian3d::prelude::*;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use super::parts::{Extra, wants};
use super::{WorldConfig, WorldSetup};
use crate::core::session::{GamePhase, game_start};
use crate::rendering::fallback::FallbackBox;
use crate::world::map::{HyperMap, SUBHEIGHT_SIZE, TILE_SIZE};
use crate::world::structure::Structure;

/// The six directions between cells.
const DIRS: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

/// Colliders follow the models: a pipe is 4 voxels thick and a stacked pair fills the cell. An arm
/// runs from 2 voxels behind the cell centre to the cell edge.
const THIN: f32 = 4.0 * SUBHEIGHT_SIZE;
const ARM: f32 = 7.0 * SUBHEIGHT_SIZE;
const ARM_OFFSET: f32 = 1.5 * SUBHEIGHT_SIZE;

/// One cell of pipe: one port is an open end, two opposite ports a straight, two others an elbow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pipe {
    pub ports: Vec<IVec3>,
    /// Two pipes side by side along this horizontal axis, instead of one.
    pub stack: Option<IVec3>,
}

#[derive(Resource, Default, PartialEq, Eq)]
pub struct PipeMap(pub HashMap<IVec3, Pipe>);

pub struct PipesPlugin;

impl Plugin for PipesPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.init_resource::<PipeMap>()
            .add_systems(
                start,
                (
                    generate_pipes
                        .in_set(WorldSetup::Pipes)
                        .run_if(wants(Extra::Pipes)),
                    spawn_pipes.in_set(WorldSetup::Spawn),
                ),
            )
            .add_systems(OnExit(GamePhase::Playing), clear_pipes);
    }
}

fn clear_pipes(mut pipes: ResMut<PipeMap>) {
    pipes.0.clear();
}

fn generate_pipes(
    mut commands: Commands,
    map: Res<HyperMap>,
    structure: Res<Structure>,
    config: Res<WorldConfig>,
) {
    commands.insert_resource(generator::generate(&map, &structure, config.seed));
}

/// A cell direction in world axes: cells put layers on `z`, the world puts height on `y`.
fn world(dir: IVec3) -> Vec3 {
    Vec3::new(dir.x as f32, dir.z as f32, dir.y as f32)
}

impl Pipe {
    fn model(&self) -> String {
        let shape = match self.ports[..] {
            [a, b] if a + b != IVec3::ZERO => "elbow",
            [_, _] => "straight",
            _ => "end",
        };
        let count = if self.stack.is_some() { "2" } else { "" };
        format!("models/pipe{count}_{shape}.glb")
    }

    /// Turns the model, which has its pipe along +x (elbows: +x and +z, and the second pipe of a
    /// pair along y), onto these ports.
    fn rotation(&self) -> Quat {
        let axes = match self.ports[..] {
            [a, b] if a + b != IVec3::ZERO => {
                let (a, b) = (world(a), world(b));
                Mat3::from_cols(a, b.cross(a), b)
            }
            _ => {
                let along = world(self.ports[0]);
                let side = self.stack.map_or(along.any_orthonormal_vector(), world);
                Mat3::from_cols(along, side, along.cross(side))
            }
        };
        Quat::from_mat3(&axes)
    }

    /// One box per port, from behind the centre to the cell edge.
    fn collider(&self) -> Collider {
        let stack = self.stack.map_or(Vec3::ZERO, world);
        let arms = self.ports.iter().map(|&port| {
            let port = world(port);
            let size = Vec3::from_array(std::array::from_fn(|i| {
                if port[i] != 0.0 {
                    ARM
                } else if stack[i] != 0.0 {
                    TILE_SIZE
                } else {
                    THIN
                }
            }));
            (
                port * ARM_OFFSET,
                Quat::IDENTITY,
                Collider::cuboid(size.x, size.y, size.z),
            )
        });
        Collider::compound(arms.collect())
    }
}

fn spawn_pipes(mut commands: Commands, pipes: Res<PipeMap>, assets: Res<AssetServer>) {
    let mut models = HashMap::new();
    for (&cell, pipe) in &pipes.0 {
        let model = models
            .entry(pipe.model())
            .or_insert_with_key(|path| {
                assets.load(GltfAssetLabel::Scene(0).from_asset(path.clone()))
            })
            .clone();
        let centre = (Vec3::new(cell.x as f32, cell.z as f32, cell.y as f32) + 0.5) * TILE_SIZE;
        commands.spawn((
            DespawnOnExit(GamePhase::Playing),
            Name::new("Pipe"),
            Transform::from_translation(centre),
            Visibility::default(),
            RigidBody::Static,
            pipe.collider(),
            // The model's origin is the cell centre. If it fails to load, the red block sits
            // half a cell too high and ignores the rotation, which still shows something is wrong.
            children![(
                WorldAssetRoot(model),
                FallbackBox(Vec3::splat(TILE_SIZE)),
                // Slightly larger than its cell, or it would flicker against floors and walls.
                Transform::from_rotation(pipe.rotation()).with_scale(Vec3::splat(1.002)),
            )],
        ));
    }
}
