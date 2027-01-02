//! The power grid: transformers, street poles, electrical boxes on walls, the wires between them
//! and the lights they feed, laid out by a seeded generator as a real network. `Grid` holds its live
//! state: switches, intact wires and what that leaves powered. Fixtures and wires share one mesh
//! for the wires and one compound collider.

mod buildings;
pub(super) mod generator;
pub(super) mod grid;
mod lights;
mod spawn;
mod switch;
mod trunks;

use bevy::platform::collections::HashSet;
use bevy::prelude::*;

use super::parts::{Extra, wants};
use super::pipes::PipeMap;
use super::{WorldConfig, WorldSetup};
use crate::core::session::{GamePhase, game_start};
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
    /// A street pole with a lamp on an arm; cabled in the pole line like a pole.
    LampPost,
    /// A short lamp on open paving, with no wire: lit while a box on its area is live.
    ShortLight,
    /// A lamp under a slab, with no wire: lit while a box on that slab's area is live.
    CeilingLight,
    /// The same inside a building, lit while its main panel is live.
    RoomLight,
    /// Under the roof of a hall, and much brighter.
    HallLight,
    /// The cabinet inside a building that feeds its lights and lifts.
    MainPanel,
}

pub struct Spec {
    pub name: &'static str,
    /// File name in `assets/models`, without `.glb`.
    pub model: &'static str,
    /// Width (local x), height and depth (local z) of the collider box, in metres. For poles this
    /// is the shaft only; the origin is at the bottom centre.
    pub size: Vec3,
    /// The glowing part, for lights. Drawn by Bevy, not the model, so it can go dark.
    pub lamp: Option<Lamp>,
}

/// A bulb in a fixture's local frame; the light source sits at its centre.
pub struct Lamp {
    pub centre: Vec3,
    pub size: Vec3,
}

impl Kind {
    pub const ALL: [Kind; 11] = [
        Kind::Box,
        Kind::Panel,
        Kind::Pole,
        Kind::TransformerPole,
        Kind::TransformerPad,
        Kind::LampPost,
        Kind::ShortLight,
        Kind::CeilingLight,
        Kind::RoomLight,
        Kind::HallLight,
        Kind::MainPanel,
    ];

    pub const fn spec(self) -> Spec {
        match self {
            Kind::Box => Spec {
                name: "Electrical box",
                model: "electric_box",
                size: Vec3::new(0.36, 0.45, 0.18),
                lamp: None,
            },
            Kind::Panel => Spec {
                name: "Electrical panel",
                model: "electric_panel",
                size: Vec3::new(0.54, 0.81, 0.18),
                lamp: None,
            },
            Kind::Pole => Spec {
                name: "Pole",
                model: "pole",
                size: Vec3::new(0.18, 2.52, 0.18),
                lamp: None,
            },
            Kind::TransformerPole => Spec {
                name: "Transformer pole",
                model: "pole_transformer",
                size: Vec3::new(0.18, 2.52, 0.18),
                lamp: None,
            },
            Kind::TransformerPad => Spec {
                name: "Transformer",
                model: "transformer_pad",
                size: Vec3::new(0.72, 0.9, 0.54),
                lamp: None,
            },
            // The pole's shaft, crossarm and anchors, plus an arm inwards at 2.16 m.
            Kind::LampPost => Spec {
                name: "Lamp post",
                model: "lamp_post",
                size: Vec3::new(0.18, 2.52, 0.18),
                lamp: Some(Lamp {
                    centre: Vec3::new(0.0, 2.055, 0.63),
                    size: Vec3::new(0.3, 0.03, 0.3),
                }),
            },
            // A shaft with a cap; the bulb is the gap between them.
            Kind::ShortLight => Spec {
                name: "Short light",
                model: "light_short",
                size: Vec3::new(0.18, 1.08, 0.18),
                lamp: Some(Lamp {
                    centre: Vec3::new(0.0, 0.945, 0.0),
                    size: Vec3::new(0.2, 0.09, 0.2),
                }),
            },
            // The origin is the bottom of the housing, whose top touches the slab.
            Kind::CeilingLight => Spec {
                name: "Ceiling light",
                model: "light_ceiling",
                size: Vec3::new(0.45, 0.09, 0.18),
                lamp: Some(Lamp {
                    centre: Vec3::new(0.0, -0.01, 0.0),
                    size: Vec3::new(0.36, 0.02, 0.12),
                }),
            },
            Kind::RoomLight => Spec {
                name: "Room light",
                model: "light_ceiling",
                size: Vec3::new(0.45, 0.09, 0.18),
                lamp: Some(Lamp {
                    centre: Vec3::new(0.0, -0.01, 0.0),
                    size: Vec3::new(0.36, 0.02, 0.12),
                }),
            },
            Kind::HallLight => Spec {
                name: "Hall light",
                model: "light_ceiling",
                size: Vec3::new(0.45, 0.09, 0.18),
                lamp: Some(Lamp {
                    centre: Vec3::new(0.0, -0.01, 0.0),
                    size: Vec3::new(0.36, 0.02, 0.12),
                }),
            },
            Kind::MainPanel => Spec {
                name: "Main panel",
                model: "electric_panel",
                size: Vec3::new(0.54, 0.81, 0.18),
                lamp: None,
            },
        }
    }
}

/// Where the two cables attach to a pole, in its local frame. A pole's local +z points inwards,
/// away from the platform edge, so the crossarm runs across the edge and cables run along it.
pub const POLE_ANCHORS: [Vec3; 2] = [Vec3::new(0.0, 2.52, 0.315), Vec3::new(0.0, 2.52, -0.315)];
/// Wire thickness (half a voxel), in metres.
pub const WIRE_RADIUS: f32 = 0.0225;

#[derive(Clone, Debug, PartialEq)]
pub struct Fixture {
    pub kind: Kind,
    /// The tile it stands on, or whose wall holds it.
    pub at: IVec2,
    /// That tile's surface, in subheights.
    pub height: i32,
    /// The model's origin (bottom centre) in world space; local +z is the model's front.
    pub transform: Transform,
    /// World points where wires end on it, all joined inside it. Wires join where their ends meet.
    pub terminals: Vec<Vec3>,
    /// The flat area that boxes and panels feed, and that short and ceiling lights draw from.
    pub area: Option<u32>,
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
    /// Where trunk cables bring power in from outside; always live.
    pub feeds: Vec<Vec3>,
    /// The area each lift of the map draws from, in the same order.
    pub lift_areas: Vec<Option<u32>>,
}

pub struct PowerPlugin;

impl Plugin for PowerPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.init_resource::<PowerMap>()
            .add_systems(
                start,
                (
                    generate_power
                        .in_set(WorldSetup::Power)
                        .run_if(wants(Extra::Power)),
                    spawn::spawn_power.in_set(WorldSetup::Spawn),
                ),
            )
            .add_systems(OnExit(GamePhase::Playing), clear_power)
            .add_systems(
                Update,
                (
                    switch::toggle.run_if(resource_exists::<grid::Grid>),
                    switch::sync.run_if(resource_exists_and_changed::<grid::Grid>),
                )
                    .chain(),
            );
    }
}

fn clear_power(mut power: ResMut<PowerMap>, mut commands: Commands) {
    *power = PowerMap::default();
    commands.remove_resource::<grid::Grid>();
    commands.remove_resource::<switch::Leds>();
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
