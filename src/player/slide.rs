//! Sliding: crouching at a fast sprint. The slide itself is the braking in `walk`, and the
//! lower body comes from [`Crouch`]; this decides when it starts and ends.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{
    Player,
    crouch::Crouch,
    movement::{MovementSettings, is_grounded},
};
use crate::input::PlayerInput;

/// The slowest speed that starts a slide, relative to full sprint speed.
const MIN_SPEED_RATIO: f32 = 0.75;

#[derive(Component, Debug, Default)]
pub struct Slide {
    pub active: bool,
}

/// Runs after [`super::crouch::crouch`], so `crouch.active` already includes this tick's press.
pub(super) fn slide(
    input: Res<PlayerInput>,
    player: Single<
        (
            &mut Slide,
            &Crouch,
            &LinearVelocity,
            &ShapeHits,
            &MovementSettings,
        ),
        With<Player>,
    >,
) {
    let (mut slide, crouch, velocity, hits, settings) = player.into_inner();
    let speed = velocity.xz().length();
    slide.active = crouch.active
        && if slide.active {
            speed > settings.walk_speed * crouch.speed_scale(settings)
        } else {
            input.crouch
                && is_grounded(hits, settings)
                && speed >= settings.sprint_speed * MIN_SPEED_RATIO
        };
}
