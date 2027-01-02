//! Crouching, toggled by [`PlayerInput::crouch`] and eased in and out. It shrinks the body with
//! the feet kept in place, slows walking and darkens the edges of the screen. Starting to sprint
//! or jumping stands up. Sliding (see [`Slide`]) lowers the body further.

use avian3d::prelude::*;
use bevy::{post_process::effect_stack::Vignette, prelude::*};

use super::movement::{BALL_SCALE, GroundSensor, MovementSettings, is_grounded};
use super::slide::Slide;
use super::{EYE_OFFSET, HEIGHT, Player, PlayerCamera, RADIUS, body_collider};
use crate::input::PlayerInput;

const HEIGHT_SCALE: f32 = 0.6;
/// Just above the lowest possible capsule, `2 * RADIUS`.
const SLIDE_HEIGHT_SCALE: f32 = 0.45;
/// Seconds to crouch or stand up fully, and to sink into a slide or rise from it.
const DURATION: f32 = 0.3;
const EASE: EaseFunction = EaseFunction::SmoothStep;
pub(super) const VIGNETTE_STANDING: f32 = 0.3;
const VIGNETTE_CROUCHED: f32 = 0.6;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        RunFixedMainLoop,
        move_camera.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
    );
}

#[derive(Component, Debug, Default)]
pub struct Crouch {
    pub active: bool,
    pose: Pose,
    /// `pose` before the last fixed tick, to move the camera smoothly between ticks.
    previous: Pose,
    /// Whether the last tick's input was sprinting: only the start of a sprint stands up.
    sprinting: bool,
}

/// Both are linear in time.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Pose {
    /// From standing (0) to crouched (1).
    crouch: f32,
    /// How far the crouched height is lowered to the sliding one, from 0 to 1.
    slide: f32,
}

impl Pose {
    fn height(self) -> f32 {
        let scale = HEIGHT_SCALE.lerp(SLIDE_HEIGHT_SCALE, EASE.sample_clamped(self.slide));
        HEIGHT.lerp(HEIGHT * scale, EASE.sample_clamped(self.crouch))
    }
}

impl Crouch {
    pub fn height(&self) -> f32 {
        self.pose.height()
    }

    pub fn is_standing(&self) -> bool {
        !self.active && self.pose == Pose::default()
    }

    pub(super) fn speed_scale(&self, settings: &MovementSettings) -> f32 {
        let crouched = settings.crouch_speed / settings.walk_speed;
        1.0.lerp(crouched, EASE.sample_clamped(self.pose.crouch))
    }
}

/// Advances the crouch. With [`resize_body`], runs last in the fixed tick, so movement saw the
/// same height as the ground cast did.
#[allow(clippy::type_complexity)]
pub(super) fn crouch(
    input: Res<PlayerInput>,
    time: Res<Time>,
    spatial: SpatialQuery,
    player: Single<
        (
            Entity,
            &mut Crouch,
            &Slide,
            &Position,
            &ShapeHits,
            &MovementSettings,
        ),
        With<Player>,
    >,
) {
    let (entity, mut crouch, slide, position, hits, settings) = player.into_inner();
    let sprint_started = input.sprinting() && !crouch.sprinting;
    crouch.sprinting = input.sprinting();
    // The same condition as in `jump`, which has just launched the player.
    let jumped = input.jump && is_grounded(hits, settings);
    if jumped {
        crouch.active = false;
    } else if input.crouch {
        crouch.active = !crouch.active;
    } else if sprint_started {
        crouch.active = false;
    }
    crouch.previous = crouch.pose;
    let step = time.delta_secs() / DURATION;
    let advance = |from: f32, on: bool| f32::from(on).clamp(from - step, from + step);
    crouch.pose = Pose {
        crouch: advance(crouch.pose.crouch, crouch.active),
        slide: advance(crouch.pose.slide, slide.active && crouch.active),
    };
    let (old, new) = (crouch.previous.height(), crouch.height());
    if new > old && head_hits(&spatial, entity, position.0, old, new - old) {
        // The attempt to stand up fails and the body sinks back into the crouch, or stays as low
        // as the slide left it.
        crouch.active = true;
        crouch.pose = crouch.previous;
    }
}

/// Fits the body to the crouch, keeping the feet in place. Separate from [`crouch`], whose
/// spatial query reads the colliders and positions written here.
pub(super) fn resize_body(
    player: Single<(&Crouch, &mut Collider, &mut ShapeCaster, &mut Position), With<Player>>,
) {
    let (crouch, mut collider, mut caster, mut position) = player.into_inner();
    let (old, new) = (crouch.previous.height(), crouch.height());
    if old == new {
        return;
    }
    *collider = body_collider(new);
    *caster = GroundSensor::caster(RADIUS, new);
    position.y += (new - old) / 2.0;
}

/// Whether the top of a body of `height`, centred at `center`, would hit something rising by `rise`.
fn head_hits(spatial: &SpatialQuery, player: Entity, center: Vec3, height: f32, rise: f32) -> bool {
    let ball = RADIUS * BALL_SCALE;
    // Thinner than the body so walls beside it do not count; the cast goes further to make up.
    let config = ShapeCastConfig::from_max_distance(rise + RADIUS - ball);
    spatial
        .cast_shape(
            &Collider::sphere(ball),
            center + Vec3::Y * (height / 2.0 - RADIUS),
            Quat::IDENTITY,
            Dir3::Y,
            &config,
            &SpatialQueryFilter::from_excluded_entities([player]),
        )
        .is_some()
}

fn move_camera(
    fixed: Res<Time<Fixed>>,
    crouch: Single<&Crouch, With<Player>>,
    camera: Single<(&mut Transform, &mut Vignette), With<PlayerCamera>>,
) {
    let (mut transform, mut vignette) = camera.into_inner();
    // Interpolated like the body, whose centre already moves by half the change.
    let height = crouch
        .previous
        .height()
        .lerp(crouch.height(), fixed.overstep_fraction());
    transform.translation.y = EYE_OFFSET - (HEIGHT - height) / 2.0;
    let amount = (HEIGHT - height) / (HEIGHT * (1.0 - HEIGHT_SCALE));
    // A slide is lower than a crouch but no darker.
    vignette.intensity = VIGNETTE_STANDING.lerp(VIGNETTE_CROUCHED, amount.min(1.0));
}
