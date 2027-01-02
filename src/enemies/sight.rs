//! Estimates how much of the player's capsule is visible from an enemy's position.

use std::f32::consts::FRAC_PI_4;

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::player::{HEIGHT, RADIUS};

/// Metres.
pub(super) const VIEW_RANGE: f32 = 12.0;
/// Angle between the facing direction and the edge of the view cone.
const VIEW_HALF_ANGLE: f32 = FRAC_PI_4;

pub(super) fn exposure(
    spatial: &SpatialQuery,
    filter: &SpatialQueryFilter,
    eye: &Transform,
    center: Vec3,
    height: f32,
) -> f32 {
    // No sampling for far enemies; the margin is for samples that lie off the centre.
    if eye.translation.distance_squared(center) > (VIEW_RANGE + HEIGHT).powi(2) {
        return 0.0;
    }
    // Sample the capsule's upper, lower, and side regions as well as its centre.
    let vertical = Vec3::Y * (0.4 * height);
    let sideways = Vec3::Y
        .cross(center - eye.translation)
        .try_normalize()
        .unwrap_or(Vec3::X)
        * (0.75 * RADIUS);
    let samples = [
        center,
        center + vertical,
        center - vertical,
        center + sideways,
        center - sideways,
    ];
    let visible = samples
        .into_iter()
        .filter(|&point| can_see(spatial, filter, eye, point))
        .count();
    let fraction_visible = visible as f32 / samples.len() as f32;
    fraction_visible * (height / HEIGHT)
}

pub(super) fn can_see(
    spatial: &SpatialQuery,
    filter: &SpatialQueryFilter,
    eye: &Transform,
    target: Vec3,
) -> bool {
    let offset = target - eye.translation;
    let Ok((direction, distance)) = Dir3::new_and_length(offset) else {
        return true;
    };
    distance <= VIEW_RANGE
        && eye.forward().angle_between(*direction) <= VIEW_HALF_ANGLE
        && spatial
            .cast_ray(eye.translation, direction, distance, true, filter)
            .is_none()
}
