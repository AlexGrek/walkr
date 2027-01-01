//! First-person player: a physics capsule with a camera at eye height.

mod crouch;
mod death;
mod energy;
mod health;
mod look;
mod movement;
mod slide;
#[cfg(test)]
mod tests;

use avian3d::prelude::*;
use bevy::{post_process::effect_stack::Vignette, prelude::*};

use crate::{core::session::game_start, rendering::palette::CityPalette, world::WorldConfig};

pub use crouch::Crouch;
pub use death::LifeState;
pub use energy::Energy;
pub use health::Health;
pub use look::LookAngles;
use movement::{GroundSensor, MovementSettings};
use slide::Slide;

pub const RADIUS: f32 = 0.4;
pub const HEIGHT: f32 = 1.8;
/// Eye position relative to the capsule center.
const EYE_OFFSET: f32 = 0.7;
const MASS: f32 = 90.0;
const FOV_DEGREES: f32 = 75.0;
const SPAWN_POINT: Vec3 = Vec3::new(0.0, HEIGHT / 2.0 + 0.1, 0.0);

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_plugins((
            look::plugin,
            movement::plugin,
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
fn initial_state() -> impl Bundle {
    (
        Transform::from_translation(SPAWN_POINT),
        LinearVelocity::ZERO,
        GravityScale::default(),
        LookAngles::default(),
        Crouch::default(),
        Slide::default(),
        Health::default(),
        Energy::default(),
        MovementSettings::default(),
        body_collider(HEIGHT),
        GroundSensor::caster(RADIUS, HEIGHT),
    )
}

fn spawn_player(mut commands: Commands, config: Option<Res<WorldConfig>>) {
    let seed = config.map_or(0, |config| config.seed);
    commands.spawn((
        Name::new("Player"),
        Player,
        initial_state(),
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
