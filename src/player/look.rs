use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;

use super::{Player, PlayerCamera};
use crate::input::{GatherInput, PlayerInput};

/// Just short of straight up or down, where yaw would become ambiguous.
const PITCH_LIMIT: f32 = FRAC_PI_2 - 0.01;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        RunFixedMainLoop,
        (
            update_look_angles
                .after(GatherInput)
                .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
            // After the fixed loop, because respawning there resets the angles.
            rotate_camera.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
        ),
    );
}

/// Where the player is facing, in radians.
#[derive(Component, Debug, Default)]
pub struct LookAngles {
    pub yaw: f32,
    pub pitch: f32,
}

impl LookAngles {
    pub fn yaw_rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw)
    }

    pub fn rotation(&self) -> Quat {
        self.yaw_rotation() * Quat::from_rotation_x(self.pitch)
    }
}

fn update_look_angles(input: Res<PlayerInput>, mut angles: Single<&mut LookAngles, With<Player>>) {
    angles.yaw = (angles.yaw - input.look.x) % TAU;
    angles.pitch = (angles.pitch + input.look.y).clamp(-PITCH_LIMIT, PITCH_LIMIT);
}

fn rotate_camera(
    angles: Single<&LookAngles, With<Player>>,
    mut camera: Single<&mut Transform, With<PlayerCamera>>,
) {
    camera.rotation = angles.rotation();
}
