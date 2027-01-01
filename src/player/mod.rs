//! First-person player: a physics capsule with a camera at eye height.

mod death;
mod look;
mod movement;
#[cfg(test)]
mod tests;

use avian3d::prelude::*;
use bevy::prelude::*;

pub use look::LookAngles;
use movement::{GroundSensor, MovementSettings};

pub const RADIUS: f32 = 0.4;
pub const HEIGHT: f32 = 1.8;
/// Eye position relative to the capsule center.
const EYE_OFFSET: f32 = 0.7;
const MASS: f32 = 80.0;
const FOV_DEGREES: f32 = 75.0;
const SPAWN_POINT: Vec3 = Vec3::new(0.0, HEIGHT / 2.0 + 0.1, 0.0);

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((look::plugin, movement::plugin, death::plugin))
            .add_systems(Startup, spawn_player);
    }
}

/// The player's physics body. It never rotates: facing lives in [`LookAngles`].
#[derive(Component)]
pub struct Player;

#[derive(Component)]
pub struct PlayerCamera;

fn spawn_player(mut commands: Commands) {
    commands.spawn((
        Name::new("Player"),
        Player,
        LookAngles::default(),
        MovementSettings::default(),
        Transform::from_translation(SPAWN_POINT),
        Visibility::default(),
        (
            RigidBody::Dynamic,
            Collider::capsule(RADIUS, HEIGHT - 2.0 * RADIUS),
            Mass(MASS),
            LockedAxes::ROTATION_LOCKED,
            // Movement code does all the braking; friction would make the player stick to walls.
            Friction::ZERO.with_combine_rule(CoefficientCombine::Min),
            Restitution::ZERO.with_combine_rule(CoefficientCombine::Min),
            TransformInterpolation,
            GravityScale::default(),
            GroundSensor::caster(RADIUS, HEIGHT),
        ),
        children![(
            Name::new("Player camera"),
            PlayerCamera,
            Camera3d::default(),
            Projection::from(PerspectiveProjection {
                fov: FOV_DEGREES.to_radians(),
                ..default()
            }),
            Transform::from_xyz(0.0, EYE_OFFSET, 0.0),
        )],
    ));
}
