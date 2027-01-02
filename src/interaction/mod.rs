//! Looking at things and using them: the player aims at an [`Interactable`] within reach, a prompt
//! appears, and pressing the interact key (F, the gamepad's west button, or the touch Use button)
//! sends an [`Interact`] message. The module knows nothing about what it is pointed at; the owners
//! of interactable entities read the message and keep the prompt text current.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    core::session::{GamePhase, game_is_playing},
    input::PlayerInput,
    player::{LifeState, Player, PlayerCamera},
    ui::pause::PauseState,
};

mod prompt;
#[cfg(test)]
mod tests;

/// How far from the eye an interactable can be used, in metres.
const REACH: f32 = 2.2;
/// An obstacle must be this much nearer than the aim box to hide it.
const OCCLUSION_MARGIN: f32 = 0.05;

/// Something the player can use. The aim box is in the entity's local frame.
#[derive(Component, Clone, Debug)]
pub struct Interactable {
    /// What pressing the key does, such as "Switch off electrical box".
    pub prompt: String,
    pub centre: Vec3,
    pub half_size: Vec3,
}

/// How far the player has got holding the use action on an [`Interactable`], 0 to 1. The owner of
/// an interactable that must be held puts it on the same entity and updates it from
/// `PlayerInput::using`; the prompt draws a bar under its text while it is above 0.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct HoldProgress(pub f32);

/// The interactable the player is looking at, if any.
#[derive(Resource, Default, Debug)]
pub struct Focus(pub Option<Entity>);

/// The player used this entity.
#[derive(Message, Clone, Copy, Debug)]
pub struct Interact(pub Entity);

pub struct InteractionPlugin;

impl Plugin for InteractionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Focus>()
            .add_message::<Interact>()
            .add_systems(
                Update,
                (
                    update_focus.run_if(active),
                    clear_focus.run_if(not(active)),
                    send_interact,
                )
                    .chain(),
            )
            .add_plugins(prompt::PromptPlugin);
    }
}

/// Whether the player is in control: a world exists and the game is neither paused nor over.
pub(crate) fn active(
    phase: Option<Res<State<GamePhase>>>,
    pause: Res<State<PauseState>>,
    life: Res<State<LifeState>>,
) -> bool {
    game_is_playing(phase) && *pause.get() == PauseState::Running && *life.get() == LifeState::Alive
}

/// Distance along the ray at which it enters the box, clamped at 0, in the box's local frame.
/// The ray direction must be unit length in world space, so the result is in metres.
fn entry_distance(
    ray: Ray3d,
    to_local: bevy::math::Affine3A,
    interactable: &Interactable,
) -> Option<f32> {
    let origin = to_local.transform_point3(ray.origin) - interactable.centre;
    let direction = to_local.transform_vector3(*ray.direction);
    let (mut near, mut far) = (0.0_f32, f32::INFINITY);
    for axis in 0..3 {
        let (o, d, h) = (origin[axis], direction[axis], interactable.half_size[axis]);
        if d.abs() < 1e-6 {
            if o.abs() > h {
                return None;
            }
        } else {
            let (a, b) = ((-h - o) / d, (h - o) / d);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
    }
    (near <= far).then_some(near)
}

fn update_focus(
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    player: Single<Entity, With<Player>>,
    interactables: Query<(Entity, &GlobalTransform, &Interactable)>,
    spatial: SpatialQuery,
    mut focus: ResMut<Focus>,
) {
    let ray = Ray3d::new(camera.translation(), camera.forward());
    let filter = SpatialQueryFilter::from_excluded_entities([*player]);
    let best = interactables
        .iter()
        .filter(|(_, transform, it)| {
            let slack = it.centre.length() + it.half_size.length();
            transform.translation().distance(ray.origin) <= REACH + slack
        })
        .filter_map(|(entity, transform, it)| {
            let t = entry_distance(ray, transform.affine().inverse(), it)?;
            (t <= REACH).then_some((entity, t))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        // The target's own collider sits inside its aim box, so it never hides itself.
        .filter(|&(_, t)| {
            spatial
                .cast_ray(ray.origin, ray.direction, t, true, &filter)
                .is_none_or(|hit| hit.distance >= t - OCCLUSION_MARGIN)
        })
        .map(|(entity, _)| entity);
    if focus.0 != best {
        focus.0 = best;
    }
}

fn clear_focus(mut focus: ResMut<Focus>) {
    if focus.0.is_some() {
        focus.0 = None;
    }
}

fn send_interact(input: Res<PlayerInput>, focus: Res<Focus>, mut out: MessageWriter<Interact>) {
    if let (true, Some(entity)) = (input.interact, focus.0) {
        out.write(Interact(entity));
    }
}
