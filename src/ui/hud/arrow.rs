//! The chevron around the crosshair that points towards something in the world.

use std::f32::consts::FRAC_PI_4;

use bevy::prelude::*;

use crate::{core::session::GamePhase, player::LookAngles};

/// A hidden chevron at the crosshair, for the caller to name, mark, aim and show.
pub(crate) fn chevron(color: Color) -> impl Bundle {
    let arm = |left, angle| {
        (
            Node {
                position_type: PositionType::Absolute,
                left: px(left),
                top: px(6),
                width: px(15),
                height: px(4),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(color),
            UiTransform::from_rotation(Rot2::radians(angle)),
            Pickable::IGNORE,
        )
    };
    (
        DespawnOnExit(GamePhase::Playing),
        Visibility::Hidden,
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            left: percent(50),
            top: percent(50),
            width: px(26),
            height: px(16),
            margin: UiRect::axes(px(-13), px(-8)),
            ..default()
        },
        children![arm(0.0, -FRAC_PI_4), arm(11.0, FRAC_PI_4)],
    )
}

/// Places a chevron `radius_px` from the crosshair, towards `offset` from the player.
pub(crate) fn aim(look: &LookAngles, offset: Vec3, radius_px: f32) -> UiTransform {
    // Ahead is up on the screen. Use height when a target is directly above or below.
    let local = look.yaw_rotation().inverse() * offset;
    let bearing =
        local
            .xz()
            .try_normalize()
            .unwrap_or(if local.y < 0.0 { Vec2::Y } else { Vec2::NEG_Y });
    let position = radius_px * bearing;
    UiTransform {
        translation: Val2::px(position.x, position.y),
        rotation: Rot2::radians(bearing.x.atan2(-bearing.y)),
        ..default()
    }
}

/// Colours the arms of a chevron.
pub(crate) fn paint(arms: &Children, color: Color, colors: &mut Query<&mut BackgroundColor>) {
    for arm in arms.iter() {
        if let Ok(mut background) = colors.get_mut(arm) {
            background.set_if_neq(BackgroundColor(color));
        }
    }
}
