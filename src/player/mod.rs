//! First-person player: a physics capsule with a camera at eye height.

mod carry;
mod crouch;
mod death;
mod energy;
mod grab;
mod health;
mod look;
mod movement;
mod slide;
mod stats;
#[cfg(test)]
mod tests;

use avian3d::prelude::*;
use bevy::{post_process::effect_stack::Vignette, prelude::*};

use crate::{
    core::session::{GamePhase, game_start},
    rendering::palette::CityPalette,
    world::WorldConfig,
};

pub use carry::Carry;
pub use crouch::Crouch;
pub use death::LifeState;
pub use energy::Energy;
use grab::Grab;
pub use health::Health;
pub use look::LookAngles;
use movement::GroundSensor;
pub(crate) use movement::MovementSettings;
use slide::Slide;
pub use stats::Stats;

pub const RADIUS: f32 = 0.4;
pub const HEIGHT: f32 = 1.8;
/// Eye position relative to the capsule center.
const EYE_OFFSET: f32 = 0.7;
const MASS: f32 = 90.0;
const FOV_DEGREES: f32 = 75.0;
/// Where the player starts without a [`SpawnPoint`], as in maps without stations.
const SPAWN_POINT: Vec3 = Vec3::new(0.0, HEIGHT / 2.0 + 0.1, 0.0);

/// Where the player spawns and respawns: the capsule's centre, and the yaw to face.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SpawnPoint {
    pub position: Vec3,
    pub yaw: f32,
}

impl Default for SpawnPoint {
    fn default() -> Self {
        Self {
            position: SPAWN_POINT,
            yaw: 0.0,
        }
    }
}

impl SpawnPoint {
    /// Standing with the feet at `feet`, facing horizontally along `facing`.
    pub fn standing(feet: Vec3, facing: Vec3) -> Self {
        Self {
            position: feet + Vec3::Y * (HEIGHT / 2.0 + 0.1),
            // Yaw 0 faces -Z, as the camera does by default.
            yaw: (-facing.x).atan2(-facing.z),
        }
    }
}

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.init_resource::<Stats>()
            .add_plugins((
                look::plugin,
                movement::plugin,
                carry::plugin,
                crouch::plugin,
                health::plugin,
                death::plugin,
            ))
            .add_systems(start, spawn_player);
    }
}

/// The player's physics body. It never rotates: facing lives in [`LookAngles`].
#[derive(Component)]
pub struct Player;

#[derive(Component)]
pub struct PlayerCamera;

fn body_collider(height: f32) -> Collider {
    Collider::capsule(RADIUS, height - 2.0 * RADIUS)
}

/// Every player component that play changes, as at spawn. Respawning inserts it again.
/// The camera needs no reset: it follows these components every frame.
fn initial_state(spawn: SpawnPoint, stats: &Stats) -> impl Bundle + use<> {
    (
        Transform::from_translation(spawn.position),
        LinearVelocity::ZERO,
        GravityScale::default(),
        LookAngles {
            yaw: spawn.yaw,
            ..default()
        },
        Crouch::default(),
        Slide::default(),
        Grab::default(),
        Carry::default(),
        Health::default(),
        Energy::default(),
        stats.movement(),
        body_collider(HEIGHT),
        GroundSensor::caster(RADIUS, HEIGHT),
    )
}

fn spawn_player(
    mut commands: Commands,
    config: Option<Res<WorldConfig>>,
    spawn: Option<Res<SpawnPoint>>,
    stats: Res<Stats>,
) {
    let seed = config.map_or(0, |config| config.seed);
    let spawn = spawn.map_or_else(SpawnPoint::default, |spawn| *spawn);
    commands.spawn((
        Name::new("Player"),
        DespawnOnExit(GamePhase::Playing),
        Player,
        initial_state(spawn, &stats),
        Visibility::default(),
        (
            RigidBody::Dynamic,
            Mass(MASS),
            LockedAxes::ROTATION_LOCKED,
            // Movement code does all the braking; friction would make the player stick to walls.
            Friction::ZERO.with_combine_rule(CoefficientCombine::Min),
            Restitution::ZERO.with_combine_rule(CoefficientCombine::Min),
            TransformInterpolation,
        ),
        children![(
            Name::new("Player camera"),
            PlayerCamera,
            Camera3d::default(),
            CityPalette::from_seed(seed).fog(),
            Projection::from(PerspectiveProjection {
                fov: FOV_DEGREES.to_radians(),
                ..default()
            }),
            Transform::from_xyz(0.0, EYE_OFFSET, 0.0),
            Vignette {
                intensity: crouch::VIGNETTE_STANDING,
                ..default()
            },
        )],
    ));
}
