//! Rotational lag for the HUD pivot.

use bevy::prelude::*;

use crate::player::{LookAngles, Player};

/// Natural frequency (rad/s) and damping ratio (< 1 for slight rubber-band overshoot).
const SPRING_OMEGA: f32 = 18.0;
const SPRING_ZETA: f32 = 0.48;
/// Keeps fast flicks inside the corner of the view instead of wrapping behind the camera.
const MAX_LAG: f32 = 14.0_f32.to_radians();
const MAX_DT: f32 = 0.1;
const SUBSTEP: f32 = 1.0 / 120.0;

/// Stays at the origin like [`HudCamera`](super::HudCamera), so camera translations never move the panel.
#[derive(Component)]
pub(super) struct HudPivot;

#[derive(Component, Default)]
pub(super) struct RubberBand {
    orientation: Quat,
    angular_velocity: Vec3,
    initialized: bool,
}

pub(super) fn reset_rubber_band(mut bands: Query<&mut RubberBand>) {
    for mut band in &mut bands {
        band.initialized = false;
        band.angular_velocity = Vec3::ZERO;
    }
}

/// Shortest-arc axis and angle (in `[0, PI]`) rotating `from` onto `to`.
fn shortest_rotation(from: Quat, to: Quat) -> (Vec3, f32) {
    let mut delta = (to * from.inverse()).normalize();
    if delta.w < 0.0 {
        delta = -delta;
    }
    let (axis, angle) = delta.to_axis_angle();
    if angle > 1e-6 && axis.is_finite() {
        (axis, angle)
    } else {
        (Vec3::Y, 0.0)
    }
}

pub(super) fn update_rubber_band(
    time: Res<Time>,
    angles: Single<&LookAngles, With<Player>>,
    pivot: Single<(&mut RubberBand, &mut Transform), With<HudPivot>>,
) {
    let target = angles.rotation();
    let (mut band, mut transform) = pivot.into_inner();
    if !band.initialized {
        band.orientation = target;
        band.angular_velocity = Vec3::ZERO;
        band.initialized = true;
    }

    let (axis, angle) = shortest_rotation(band.orientation, target);
    if angle > MAX_LAG {
        band.orientation =
            (Quat::from_axis_angle(axis, angle - MAX_LAG) * band.orientation).normalize();
        let outward = band.angular_velocity.dot(axis);
        if outward < 0.0 {
            band.angular_velocity -= axis * outward;
        }
    }

    let dt = time.delta_secs().min(MAX_DT);
    if dt > 0.0 {
        let steps = (dt / SUBSTEP).ceil() as u32;
        let h = dt / steps as f32;
        let stiffness = SPRING_OMEGA * SPRING_OMEGA;
        let damping = 2.0 * SPRING_ZETA * SPRING_OMEGA;
        for _ in 0..steps {
            let (axis, angle) = shortest_rotation(band.orientation, target);
            let error = axis * angle;
            let accel = stiffness * error - damping * band.angular_velocity;
            band.angular_velocity += accel * h;
            band.orientation =
                (Quat::from_scaled_axis(band.angular_velocity * h) * band.orientation).normalize();
        }
    }

    transform.rotation = (target.inverse() * band.orientation).normalize();
}
