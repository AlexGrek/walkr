//! Player health: fall damage, death at zero, and delayed regeneration.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{
    LifeState, Player,
    movement::{follow_ground, jump},
};

/// One 3.6 m platform drop reaches ~8.3 m/s, so single-level drops deal no damage.
const SAFE_FALL_SPEED: f32 = 9.0;
/// Three 3.6 m platform levels (10.8 m) reach ~14.4 m/s and are lethal.
const LETHAL_FALL_SPEED: f32 = 14.0;
/// Seconds without taking damage before health begins regenerating.
const REGEN_DELAY: f32 = 4.0;
/// Health restored per second once regeneration starts.
const REGEN_RATE: f32 = 20.0;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        (
            track_fall_before_ground.before(follow_ground),
            finish_landing_and_regenerate
                .after(follow_ground)
                .before(jump),
        )
            .run_if(in_state(LifeState::Alive)),
    );
}

#[derive(Component, Debug)]
pub struct Health {
    pub current: f32,
    since_damage: f32,
    falling_speed: f32,
}

impl Health {
    pub const MAX: f32 = 100.0;

    pub fn fraction(&self) -> f32 {
        (self.current / Self::MAX).clamp(0.0, 1.0)
    }

    pub fn damage(&mut self, amount: f32) {
        if amount > 0.0 {
            self.current = (self.current - amount).max(0.0);
            self.since_damage = 0.0;
        }
    }
}

impl Default for Health {
    fn default() -> Self {
        Self {
            current: Self::MAX,
            since_damage: 0.0,
            falling_speed: 0.0,
        }
    }
}

fn fall_damage(impact_speed: f32) -> f32 {
    if impact_speed <= SAFE_FALL_SPEED {
        0.0
    } else {
        ((impact_speed - SAFE_FALL_SPEED) / (LETHAL_FALL_SPEED - SAFE_FALL_SPEED)) * Health::MAX
    }
}

/// Compares airborne downward speed before [`follow_ground`] runs. Avian's contact solver runs in
/// `FixedPostUpdate`, so a hard landing can zero `velocity.y` before the next tick sees ground.
fn track_fall_before_ground(
    player: Single<(&LinearVelocity, &GravityScale, &mut Health), With<Player>>,
) {
    let (velocity, gravity, mut health) = player.into_inner();
    if gravity.0 != 0.0 {
        let downward = (-velocity.y).max(0.0);
        if downward < health.falling_speed {
            let impact = health.falling_speed - downward;
            health.damage(fall_damage(impact));
        }
        health.falling_speed = downward;
    } else {
        health.falling_speed = 0.0;
    }
}

/// Catches landings snapped within `LANDING_GAP` by [`follow_ground`], kills the player at zero
/// health, and regenerates health after [`REGEN_DELAY`] seconds without damage.
fn finish_landing_and_regenerate(
    time: Res<Time>,
    mut next_life: ResMut<NextState<LifeState>>,
    player: Single<(&Transform, &LinearVelocity, &GravityScale, &mut Health), With<Player>>,
) {
    let (transform, velocity, gravity, mut health) = player.into_inner();
    if gravity.0 == 0.0 && health.falling_speed > 0.0 {
        let post_downward = (-velocity.y).max(0.0);
        let impact = (health.falling_speed - post_downward).max(0.0);
        health.damage(fall_damage(impact));
        health.falling_speed = 0.0;
    }

    if health.current <= 0.0 {
        info!("Player died at {}", transform.translation);
        next_life.set(LifeState::Dead);
        return;
    }

    if health.current < Health::MAX {
        health.since_damage += time.delta_secs();
        if health.since_damage >= REGEN_DELAY {
            health.current = (health.current + REGEN_RATE * time.delta_secs()).min(Health::MAX);
        }
    }
}
