use avian3d::prelude::*;
use bevy::prelude::*;

use super::{HEIGHT, Player, RADIUS, look::LookAngles};
use crate::input::PlayerInput;

/// Radius of the cast ball relative to the capsule.
const BALL_SCALE: f32 = 0.9;
/// How far below the feet still counts as standing.
const GROUND_TOLERANCE: f32 = 0.1;
/// A falling player lands once the feet are this close to the ground.
const LANDING_GAP: f32 = 0.02;
/// Speed of closing the gap between feet and ground, in m/s per metre.
const GAP_CLOSING_RATE: f32 = 16.0;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(FixedUpdate, (walk, follow_ground, jump).chain());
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
    /// One hit is enough: the capsule stops at a wall before the ball can reach it.
    pub fn caster(radius: f32, height: f32) -> ShapeCaster {
        let ball = radius * BALL_SCALE;
        ShapeCaster::new(
            Collider::sphere(ball),
            Vec3::ZERO,
            Quat::IDENTITY,
            Dir3::NEG_Y,
        )
        .with_max_distance(height / 2.0 - ball + GROUND_TOLERANCE)
    }
}

fn ground<'a>(hits: &'a ShapeHits, settings: &MovementSettings) -> Option<&'a ShapeHitData> {
    hits.iter()
        .find(|hit| hit.normal1.angle_between(Vec3::Y) <= settings.max_slope)
}

pub fn is_grounded(hits: &ShapeHits, settings: &MovementSettings) -> bool {
    ground(hits, settings).is_some()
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

/// Keeps a standing player on the ground, so slopes neither launch nor slide them.
/// Gravity is off exactly while the player is held to the ground this way.
fn follow_ground(
    player: Single<
        (
            &mut LinearVelocity,
            &mut GravityScale,
            &ShapeHits,
            &MovementSettings,
        ),
        With<Player>,
    >,
) {
    let (mut velocity, mut gravity, hits, settings) = player.into_inner();
    let held = gravity.0 == 0.0;
    let Some(hit) = ground(hits, settings) else {
        if held {
            // Walking off a ledge starts a plain fall, without the speed of the slope.
            gravity.0 = 1.0;
            velocity.y = 0.0;
        }
        return;
    };

    let normal = hit.normal1;
    // The ball is thinner than the capsule, so it travels further the steeper the ground is.
    let resting_distance = HEIGHT / 2.0 - RADIUS + RADIUS * (1.0 - BALL_SCALE) / normal.y;
    let gap = hit.distance - resting_distance;
    let slope_speed = -(normal.x * velocity.x + normal.z * velocity.z) / normal.y;
    // The cast still reaches the ground when a jump starts, so the rising player must be let go.
    let landed = gap <= LANDING_GAP && velocity.y <= slope_speed;
    if held || landed {
        gravity.0 = 0.0;
        velocity.y = slope_speed - gap * GAP_CLOSING_RATE;
    }
}

fn jump(
    input: Res<PlayerInput>,
    player: Single<
        (
            &mut LinearVelocity,
            &mut GravityScale,
            &ShapeHits,
            &MovementSettings,
        ),
        With<Player>,
    >,
) {
    let (mut velocity, mut gravity, hits, settings) = player.into_inner();
    if input.jump && is_grounded(hits, settings) {
        gravity.0 = 1.0;
        velocity.y = settings.jump_speed;
    }
}
