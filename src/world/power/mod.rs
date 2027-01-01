//! The power grid: transformers, street poles, electrical boxes on walls and the wires between
//! them, laid out by a seeded generator as a real network. Every wire belongs to a tree rooted at a
//! transformer, and every fixture in it is fed. Fixtures are static bodies with a glb model and box
//! colliders; all wires are one mesh and one compound collider.

mod generator;
mod spawn;
mod trunks;

use bevy::platform::collections::HashSet;
use bevy::prelude::*;

use super::pipes::PipeMap;
use super::{WorldConfig, WorldSetup};
use crate::core::session::game_start;
use crate::world::map::HyperMap;
use crate::world::structure::Structure;

/// One kind of fixture. Models are built in `tools/blender/props.py` at 9 cm voxels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// A small box on a wall face.
    Box,
    /// A larger two-door cabinet on a wall face.
    Panel,
    /// A street pole on the rim of a platform.
    Pole,
    /// A pole with a transformer can; the root of a tree.
    TransformerPole,
    /// A transformer block on open paving; the root of a tree, fed to a pole underground.
    TransformerPad,
}

pub struct Spec {
    pub name: &'static str,
    /// File name in `assets/models`, without `.glb`.
    pub model: &'static str,
    /// Width (local x), height and depth (local z) of the collider box, in metres. For poles this
    /// is the shaft only; the origin is at the bottom centre.
    pub size: Vec3,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Box,
        Kind::Panel,
        Kind::Pole,
        Kind::TransformerPole,
        Kind::TransformerPad,
    ];

    pub const fn spec(self) -> Spec {
        match self {
            Kind::Box => Spec {
                name: "Electrical box",
                model: "electric_box",
                size: Vec3::new(0.36, 0.45, 0.18),
            },
            Kind::Panel => Spec {
                name: "Electrical panel",
                model: "electric_panel",
                size: Vec3::new(0.54, 0.81, 0.18),
            },
            Kind::Pole => Spec {
                name: "Pole",
                model: "pole",
                size: Vec3::new(0.18, 2.52, 0.18),
            },
            Kind::TransformerPole => Spec {
                name: "Transformer pole",
                model: "pole_transformer",
                size: Vec3::new(0.18, 2.52, 0.18),
            },
            Kind::TransformerPad => Spec {
                name: "Transformer",
                model: "transformer_pad",
                size: Vec3::new(0.72, 0.9, 0.54),
            },
        }
    }
}

/// Where the two cables attach to a pole, in its local frame. A pole's local +z points inwards,
/// away from the platform edge, so the crossarm runs across the edge and cables run along it.
pub const POLE_ANCHORS: [Vec3; 2] = [Vec3::new(0.0, 2.52, 0.315), Vec3::new(0.0, 2.52, -0.315)];
/// Wire thickness (half a voxel), in metres.
pub const WIRE_RADIUS: f32 = 0.0225;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fixture {
    pub kind: Kind,
    /// The tile it stands on, or whose wall holds it.
    pub at: IVec2,
    /// That tile's surface, in subheights.
    pub height: i32,
    /// The model's origin (bottom centre) in world space; local +z is the model's front.
    pub transform: Transform,
}

/// One wire between two world points, hanging `sag` metres below the chord at its middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wire {
    pub from: Vec3,
    pub to: Vec3,
    pub sag: f32,
}

impl Wire {
    /// A parabola close to a catenary, for `t` in 0..=1. Shared by the generator and the mesh.
    pub fn point(&self, t: f32) -> Vec3 {
        self.from.lerp(self.to, t) - Vec3::Y * 4.0 * self.sag * t * (1.0 - t)
    }
}

#[derive(Resource, Default, Debug, PartialEq)]
pub struct PowerMap {
    pub fixtures: Vec<Fixture>,
    pub wires: Vec<Wire>,
    /// Tile columns that props must leave alone.
    pub claimed: HashSet<IVec2>,
}

pub struct PowerPlugin;

impl Plugin for PowerPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(
            start,
            (
                generate_power.in_set(WorldSetup::Power),
                spawn::spawn_power.in_set(WorldSetup::Spawn),
            ),
        );
    }
}

fn generate_power(
    mut commands: Commands,
    map: Res<HyperMap>,
    structure: Res<Structure>,
    pipes: Res<PipeMap>,
    config: Res<WorldConfig>,
) {
    commands.insert_resource(generator::generate(&map, &structure, &pipes, config.seed));
}
