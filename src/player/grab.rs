//! Grabbing edges: pushing forward in the air at an edge within reach hangs on to it. Jump then
//! climbs up, back or crouch lets go, and left and right move along the edge.
//!
//! The physics world is asked for the edge again every tick, so anything solid with a level top
//! can be held, and the hold ends when its edge is gone.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{
    Carry, Player, RADIUS,
    crouch::Crouch,
    health::SAFE_FALL_SPEED,
    look::LookAngles,
    movement::{BALL_SCALE, GAP_CLOSING_RATE, MovementSettings, is_grounded},
};
use crate::input::PlayerInput;

/// The lowest edge that the hands hold, above the feet. `MovementSettings::grab_reach` is the highest.
const LOWEST: f32 = 0.5;
/// A falling player lets the edge rise to this height, which leaves the eyes just above it.
const HANGING: f32 = 1.5;
/// How far the hands reach from the body.
const ARM: f32 = 0.3;
/// Distance of each hand from the middle. Both need a hold, so poles and corners give none.
const HAND_SPREAD: f32 = 0.2;
/// How far the hands reach over the edge.
const HAND_INSET: f32 = 0.05;
/// An edge ends this far ahead of the hands that move along it.
const LOOK_AHEAD: f32 = 0.1;
/// Between the body and what it hangs on or climbs over.
const GAP: f32 = 0.02;
/// How far past the edge a climb ends: about the middle of a wall, which is 0.18 m thick.
const STEP_IN: f32 = 0.08;
/// m/s
const CLIMB_SPEED: f32 = 1.5;
/// m/s
const SIDE_SPEED: f32 = 1.0;
/// Backward input that lets go. A stick pushed sideways is rarely level.
const LET_GO: f32 = -0.5;

#[derive(Component, Debug, Default)]
pub struct Grab(Option<Hold>);

impl Grab {
    pub(super) fn is_holding(&self) -> bool {
        self.0.is_some()
    }
}

#[derive(Debug, Clone, Copy)]
struct Hold {
    edge: Edge,
    climbing: bool,
}

#[derive(Debug, Clone, Copy)]
struct Edge {
    /// Where the edge is nearest to the player.
    point: Vec3,
    /// Horizontal, from the edge towards the player.
    normal: Vec3,
}

pub(super) fn hands_free(grab: Single<&Grab, With<Player>>) -> bool {
    !grab.is_holding()
}

/// Runs between `follow_ground` and `jump`: it overrides the velocity of a player who has just
/// caught an edge, and those two and `walk` rest while the edge is held.
#[allow(clippy::type_complexity)]
pub(super) fn grab(
    input: Res<PlayerInput>,
    world_gravity: Res<Gravity>,
    spatial: SpatialQuery,
    player: Single<
        (
            Entity,
            &mut Grab,
            &mut LinearVelocity,
            &mut GravityScale,
            &Position,
            &LookAngles,
            &Crouch,
            &ShapeHits,
            &MovementSettings,
            &Carry,
        ),
        With<Player>,
    >,
) {
    let (
        entity,
        mut grab,
        mut velocity,
        mut gravity,
        position,
        angles,
        crouch,
        hits,
        settings,
        carry,
    ) = player.into_inner();
    let surroundings = Surroundings {
        spatial: &spatial,
        filter: SpatialQueryFilter::from_excluded_entities([entity]),
        highest: settings.grab_reach,
    };
    let feet = position.0 - Vec3::Y * crouch.height() / 2.0;

    let hold = match grab.0 {
        // `crouch` handles the same press afterwards.
        Some(_) if input.movement.y < LET_GO || input.crouch => None,
        Some(hold) if hold.climbing => Some(hold),
        Some(hold) => surroundings.edge(feet, -hold.edge.normal).map(|edge| Hold {
            edge,
            climbing: input.jump && surroundings.can_climb(position.0, crouch.height(), edge),
        }),
        None => {
            // No faster than a harmless landing, so that a grab never saves from fall damage.
            let ready = input.movement.y > 0.0
                && velocity.y >= -SAFE_FALL_SPEED
                && !is_grounded(hits, settings)
                && crouch.is_standing()
                && !carry.is_holding();
            // A jump that will clear the edge by itself is left alone.
            let lowest = if velocity.y > 0.0 {
                velocity.y.powi(2) / (2.0 * world_gravity.0.length())
            } else {
                HANGING
            };
            ready
                .then(|| surroundings.edge(feet, angles.yaw_rotation() * Vec3::NEG_Z))
                .flatten()
                .filter(|edge| edge.point.y - feet.y > lowest)
                .map(|edge| Hold {
                    edge,
                    climbing: false,
                })
        }
    };

    let distance = |edge: Edge| (position.0 - edge.point).dot(edge.normal);
    let hold = hold.filter(|hold| !hold.climbing || distance(hold.edge) > -STEP_IN);
    if let Some(Hold { edge, climbing }) = hold {
        gravity.0 = 0.0;
        velocity.0 = if !climbing {
            // Left and right as the player sees them, wherever they look.
            let right = angles.yaw_rotation() * Vec3::X;
            let along = right
                .reject_from_normalized(edge.normal)
                .normalize_or_zero();
            let ahead = along * input.movement.x.signum() * LOOK_AHEAD;
            let side_speed = if surroundings.edge(feet + ahead, -edge.normal).is_some() {
                input.movement.x * SIDE_SPEED
            } else {
                0.0
            };
            along * side_speed - edge.normal * (distance(edge) - RADIUS - GAP) * GAP_CLOSING_RATE
        } else if feet.y < edge.point.y + GAP {
            Vec3::Y * CLIMB_SPEED
        } else {
            -edge.normal * CLIMB_SPEED
        };
    } else if grab.is_holding() {
        gravity.0 = 1.0;
    }
    grab.0 = hold;
}

struct Surroundings<'a> {
    spatial: &'a SpatialQuery<'a, 'a>,
    filter: SpatialQueryFilter,
    /// Above the feet that the hands reach.
    highest: f32,
}

impl Surroundings<'_> {
    /// The edge that a player with these feet can hold, looking horizontally along `into`.
    fn edge(&self, feet: Vec3, into: Vec3) -> Option<Edge> {
        // Covers every height within reach at once, so it does not miss a thin slab.
        let thin = 0.02;
        let highest = self.highest;
        let face = self.spatial.cast_shape(
            &Collider::capsule(thin, highest - LOWEST),
            feet + Vec3::Y * (LOWEST + highest) / 2.0,
            Quat::IDENTITY,
            Dir3::new(into).ok()?,
            &ShapeCastConfig::from_max_distance(RADIUS + ARM - thin),
            &self.filter,
        )?;
        if face.normal1.y.abs() > 0.1 {
            return None;
        }
        let normal = face.normal1.with_y(0.0).try_normalize()?;
        let distance = (feet - face.point1).dot(normal);
        let hand = |side: f32| {
            let body = feet + normal.cross(Vec3::Y) * side;
            let above = body - normal * (distance + HAND_INSET) + Vec3::Y * highest;
            let reach = highest - LOWEST;
            let top = (self.spatial).cast_ray(above, Dir3::NEG_Y, reach, true, &self.filter)?;
            let height = above.y - top.distance;
            // Also rules out a wall that goes on above, where the ray down started inside it.
            let blocked = self.spatial.cast_ray(
                body.with_y(height + HAND_INSET),
                Dir3::new(-normal).ok()?,
                distance + HAND_INSET,
                true,
                &self.filter,
            );
            (top.normal.y > 0.99 && blocked.is_none()).then_some(height)
        };
        let (left, right) = (hand(-HAND_SPREAD)?, hand(HAND_SPREAD)?);
        ((left - right).abs() < GAP).then(|| Edge {
            point: (feet - normal * distance).with_y(left),
            normal,
        })
    }

    /// Whether a standing body fits all the way up and over the edge.
    fn can_climb(&self, center: Vec3, height: f32, edge: Edge) -> bool {
        // Thinner than the body, so what it only touches does not count.
        let body = Collider::capsule(RADIUS * BALL_SCALE, height - 2.0 * RADIUS);
        let clear = |from: Vec3, to: Vec3| {
            let Ok((direction, distance)) = Dir3::new_and_length(to - from) else {
                return true;
            };
            let config = ShapeCastConfig::from_max_distance(distance);
            self.spatial
                .cast_shape(
                    &body,
                    from,
                    Quat::IDENTITY,
                    direction,
                    &config,
                    &self.filter,
                )
                .is_none()
        };
        let above = center.with_y(edge.point.y + GAP + height / 2.0);
        let end = (edge.point - edge.normal * STEP_IN).with_y(above.y);
        clear(center, above) && clear(above, end)
    }
}
