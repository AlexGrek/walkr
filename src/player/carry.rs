//! Carrying crates. Use picks up the crate in focus and puts it down again without a sound; throw
//! hurls it where the player looks, as hard as their strength allows. Both hands are then full: no
//! sprinting, jumping or grabbing edges, and the heavier the crate, the slower the player.
//!
//! A carried crate stays a body of the physics world, steered by velocity to a place in front of
//! the player, so walls and floors stop it as they would anything else.

use std::f32::consts::{FRAC_PI_2, PI};

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{Crouch, Grab, HEIGHT, LifeState, LookAngles, Player, RADIUS, Stats};
use crate::{
    input::{InputDevice, PlayerInput},
    interaction::{Focus, Interact, Interactable},
    world::crates::{Crate, LIFT_LIMIT},
};

/// A crate of this many kg would stop the player. More than [`LIFT_LIMIT`].
const STOPPING_MASS: f32 = 80.0;
/// Between the body and the crate, in metres.
const GAP: f32 = 0.1;
/// Above the feet of a standing player, in metres: the top stays below the eyes if it can.
const TOP: f32 = 1.45;
const BOTTOM: std::ops::RangeInclusive<f32> = 0.1..=0.6;
/// Speed of closing the distance to the crate's place, in m/s per metre.
const CATCH_UP_RATE: f32 = 12.0;
/// m/s
const CATCH_UP_SPEED: f32 = 5.0;
/// m/s. Slower downwards, so that the crate rides up stairs instead of pressing into them.
const SINK_SPEED: f32 = 1.0;
/// Radians per second at which an empty crate swings around the player.
const SWING_SPEED: f32 = 10.0;
/// A crate this far from its place, in metres, for this many seconds slips out of the hands.
const SLIP_DISTANCE: f32 = 0.5;
const SLIP_TIME: f32 = 1.0;
/// m/s
const LOWERING_SPEED: f32 = 1.5;
/// Above the floor, in metres, at which a lowered crate is let go.
const TOUCHDOWN: f32 = 0.03;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Focus>()
        .init_resource::<InputDevice>()
        .add_message::<Interact>()
        // After `Update`, which sends `Interact`, and before `Last`, which clears the press.
        .add_systems(PostUpdate, use_hands)
        .add_systems(OnEnter(LifeState::Dead), drop_crate);
}

#[derive(Component, Debug, Default)]
pub struct Carry(Option<Load>);

impl Carry {
    pub fn is_holding(&self) -> bool {
        self.0.is_some()
    }

    pub(super) fn speed_factor(&self) -> f32 {
        self.0
            .as_ref()
            .map_or(1.0, |load| 1.0 - load.mass / STOPPING_MASS)
    }
}

#[derive(Debug)]
struct Load {
    entity: Entity,
    mass: f32,
    /// Where it is around the player. Follows the look.
    yaw: f32,
    /// Its rotation relative to `yaw`: whole quarter turns, so that one side faces the player.
    turn: f32,
    /// On its way down to the floor.
    lowering: bool,
    /// How long it has been out of place or on its way down, in seconds.
    late: f32,
}

type Body = (
    &'static Crate,
    &'static Position,
    &'static Rotation,
    &'static Collider,
    &'static mut LinearVelocity,
    &'static mut AngularVelocity,
    &'static mut GravityScale,
    &'static mut Interactable,
);

fn use_hands(
    input: Res<PlayerInput>,
    device: Res<InputDevice>,
    focus: Res<Focus>,
    mut interacts: MessageReader<Interact>,
    player: Single<(&mut Carry, &Grab, &LookAngles), With<Player>>,
    mut crates: Query<Body, Without<Player>>,
) {
    let (mut carry, grab, angles) = player.into_inner();
    let used: Vec<Entity> = interacts.read().map(|interact| interact.0).collect();
    if let Some(load) = &mut carry.0 {
        // Doors and buttons still work with an elbow.
        let busy = focus.0.is_some_and(|focus| !crates.contains(focus));
        if input.interact && !busy && !load.lowering {
            load.lowering = true;
            load.late = 0.0;
        }
        return;
    }
    for entity in used {
        if let Ok((it, _, rotation, .., mut gravity, mut interactable)) = crates.get_mut(entity)
            && it.mass <= LIFT_LIMIT
            && !grab.is_holding()
        {
            let (own, ..) = rotation.0.to_euler(EulerRot::YXZ);
            carry.0 = Some(Load {
                entity,
                mass: it.mass,
                yaw: angles.yaw,
                turn: ((own - angles.yaw) / FRAC_PI_2).round() * FRAC_PI_2,
                lowering: false,
                late: 0.0,
            });
            gravity.0 = 0.0;
            interactable.prompt = format!("Put down, [{}] Throw", device.throw_label());
            return;
        }
    }
}

/// Runs before everything else that reads the input in a fixed tick.
pub(super) fn keep_hands_on(mut input: ResMut<PlayerInput>, carry: Single<&Carry, With<Player>>) {
    if carry.is_holding() {
        input.sprint = false;
        input.jump = false;
    }
}

/// Runs last in the fixed tick, so the crate moves with the velocity the player ends up with.
#[allow(clippy::type_complexity)]
pub(super) fn carry(
    time: Res<Time>,
    input: Res<PlayerInput>,
    stats: Res<Stats>,
    spatial: SpatialQuery,
    player: Single<
        (
            &mut Carry,
            &LookAngles,
            &Position,
            &LinearVelocity,
            &Crouch,
            &ShapeHits,
        ),
        With<Player>,
    >,
    mut crates: Query<Body, Without<Player>>,
) {
    let (mut carry, angles, body, own_velocity, crouch, hits) = player.into_inner();
    let Some(load) = &mut carry.0 else {
        return;
    };
    let Ok((it, position, rotation, collider, mut velocity, mut spin, mut gravity, mut aim)) =
        crates.get_mut(load.entity)
    else {
        // It fell out of the city.
        carry.0 = None;
        return;
    };
    let dt = time.delta_secs();
    let mut let_go = false;
    if load.lowering {
        load.late += dt;
        let below = SpatialQueryFilter::from_excluded_entities([load.entity]);
        let landed = spatial.cast_shape(
            collider,
            position.0,
            rotation.0,
            Dir3::NEG_Y,
            &ShapeCastConfig::from_max_distance(TOUCHDOWN),
            &below,
        );
        let_go = landed.is_some() || load.late > SLIP_TIME;
        velocity.0 = if let_go {
            Vec3::ZERO
        } else {
            Vec3::NEG_Y * LOWERING_SPEED
        };
        spin.0 = Vec3::ZERO;
    } else if input.throw {
        velocity.0 = own_velocity.0 + angles.rotation() * Vec3::NEG_Z * stats.throw_speed(it.mass);
        let_go = true;
    } else if hits.iter().any(|hit| hit.entity == load.entity) || load.late > SLIP_TIME {
        // Standing on what one lifts would be flying.
        let_go = true;
    } else {
        let arm =
            |yaw: f32| Quat::from_rotation_y(yaw) * Vec3::NEG_Z * (RADIUS + GAP + it.size / 2.0);
        let before = arm(load.yaw);
        // What is caught on something waits there, instead of being pulled through the player.
        if load.late == 0.0 {
            let swing = SWING_SPEED * (1.0 - it.mass / STOPPING_MASS) * dt;
            let off = (angles.yaw - load.yaw + PI).rem_euclid(2.0 * PI) - PI;
            load.yaw += off.clamp(-swing, swing);
        }
        let held = arm(load.yaw);
        let bottom = (TOP - it.size).clamp(*BOTTOM.start(), *BOTTOM.end());
        let lift = (bottom - HEIGHT / 2.0) * crouch.height() / HEIGHT;
        let off = body.0 + held + Vec3::Y * lift - position.0;
        load.late = if off.length() > SLIP_DISTANCE {
            load.late + dt
        } else {
            0.0
        };
        let mut catch_up = (off * CATCH_UP_RATE).clamp_length_max(CATCH_UP_SPEED);
        catch_up.y = catch_up.y.max(-SINK_SPEED);
        velocity.0 = own_velocity.0 + (held - before) / dt + catch_up;
        let upright = Quat::from_rotation_y(load.yaw + load.turn) * rotation.0.inverse();
        // The short way round.
        let upright = if upright.w < 0.0 { -upright } else { upright };
        spin.0 = upright.to_scaled_axis() * CATCH_UP_RATE;
    }
    if let_go {
        gravity.0 = 1.0;
        aim.prompt = it.prompt();
        carry.0 = None;
    }
}

fn drop_crate(
    carry: Option<Single<&mut Carry, With<Player>>>,
    mut crates: Query<(&Crate, &mut GravityScale, &mut Interactable), Without<Player>>,
) {
    if let Some(mut carry) = carry
        && let Some(load) = carry.0.take()
        && let Ok((it, mut gravity, mut aim)) = crates.get_mut(load.entity)
    {
        gravity.0 = 1.0;
        aim.prompt = it.prompt();
    }
}
