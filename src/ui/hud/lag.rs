//! Rotational lag for the HUD pivot.

use std::f32::consts::LN_2;

use bevy::prelude::*;

use crate::player::{LookAngles, Player};

/// Turn speeds in radians per second at which the lag starts and reaches full strength.
const START_SPEED: f32 = 150.0_f32.to_radians();
const FULL_SPEED: f32 = 720.0_f32.to_radians();
/// Keeps fast flicks inside the corner of the view instead of wrapping behind the camera.
const MAX_LAG: f32 = 14.0_f32.to_radians();
const HALF_LIFE: f32 = 0.045;

/// Stays at the origin like [`HudCamera`](super::HudCamera), so camera translations never move the panel.
#[derive(Component)]
pub(super) struct HudPivot;

#[derive(Component, Default)]
pub(super) struct PanelLag {
    previous_look: Option<Quat>,
    offset: Vec3,
}

pub(super) fn reset_panel_lag(mut panels: Query<&mut PanelLag>) {
    for mut lag in &mut panels {
        *lag = PanelLag::default();
    }
}

pub(super) fn update_panel_lag(
    time: Res<Time>,
    angles: Single<&LookAngles, With<Player>>,
    pivot: Single<(&mut PanelLag, &mut Transform), With<HudPivot>>,
) {
    let look = angles.rotation();
    let (mut lag, mut transform) = pivot.into_inner();
    let dt = time.delta_secs();
    if let Some(previous) = lag.previous_look.replace(look)
        && dt > 0.0
    {
        // The inverse of the turn, in camera space. Pick the shortest arc across yaw wrap.
        let mut turn = look.inverse() * previous;
        if turn.w < 0.0 {
            turn = -turn;
        }
        let turn = turn.to_scaled_axis();
        let speed = turn.length() / dt;
        let speed_fraction = ((speed - START_SPEED) / (FULL_SPEED - START_SPEED)).clamp(0.0, 1.0);
        let strength = speed_fraction * speed_fraction * (3.0 - 2.0 * speed_fraction);
        let desired_offset = turn.normalize_or_zero() * (MAX_LAG * strength);

        // This exponentially approaches the target. At rest the offset shrinks along the same axis.
        let blend = -(-LN_2 * dt / HALF_LIFE).exp_m1();
        lag.offset = lag.offset.lerp(desired_offset, blend);
    }

    transform.rotation = Quat::from_scaled_axis(lag.offset);
}
