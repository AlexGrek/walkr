use avian3d::prelude::*;
use bevy::prelude::*;

use super::{Player, look::LookAngles};
use crate::input::PlayerInput;

/// How far below the feet still counts as standing.
const GROUND_TOLERANCE: f32 = 0.1;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(FixedUpdate, (walk, jump));
}

#[derive(Component)]
pub struct MovementSettings {
    /// m/s
    pub walk_speed: f32,
    /// m/s², also used for braking.
    pub ground_acceleration: f32,
    /// m/s²
    pub air_acceleration: f32,
    /// Upward speed right after a jump, in m/s.
    pub jump_speed: f32,
    /// Steepest surface that counts as ground, in radians.
    pub max_slope: f32,
}

impl Default for MovementSettings {
    fn default() -> Self {
        Self {
            walk_speed: 6.0,
            ground_acceleration: 60.0,
            air_acceleration: 15.0,
            jump_speed: 5.5,
            max_slope: 45_f32.to_radians(),
        }
    }
}

pub struct GroundSensor;

impl GroundSensor {
    /// Casts a ball, slightly thinner than the capsule so walls are not hit, down to the feet.
    pub fn caster(radius: f32, height: f32) -> ShapeCaster {
        let ball = radius * 0.9;
        ShapeCaster::new(
            Collider::sphere(ball),
            Vec3::ZERO,
            Quat::IDENTITY,
            Dir3::NEG_Y,
        )
        .with_max_distance(height / 2.0 - ball + GROUND_TOLERANCE)
    }
}

pub fn is_grounded(hits: &ShapeHits, settings: &MovementSettings) -> bool {
    hits.iter()
        .any(|hit| hit.normal1.angle_between(Vec3::Y) <= settings.max_slope)
}

fn walk(
    input: Res<PlayerInput>,
    time: Res<Time>,
    player: Single<
        (
            &mut LinearVelocity,
            &LookAngles,
            &ShapeHits,
            &MovementSettings,
        ),
        With<Player>,
    >,
) {
    let (mut velocity, angles, hits, settings) = player.into_inner();
    let direction = angles.yaw_rotation() * Vec3::new(input.movement.x, 0.0, -input.movement.y);
    let acceleration = if is_grounded(hits, settings) {
        settings.ground_acceleration
    } else {
        settings.air_acceleration
    };
    let horizontal = Vec3::new(velocity.x, 0.0, velocity.z).move_towards(
        direction * settings.walk_speed,
        acceleration * time.delta_secs(),
    );
    velocity.x = horizontal.x;
    velocity.z = horizontal.z;
}

fn jump(
    input: Res<PlayerInput>,
    player: Single<(&mut LinearVelocity, &ShapeHits, &MovementSettings), With<Player>>,
) {
    let (mut velocity, hits, settings) = player.into_inner();
    if input.jump && is_grounded(hits, settings) {
        velocity.y = settings.jump_speed;
    }
}
