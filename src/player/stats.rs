//! What the player's body is capable of. The pause menu shows it.

use bevy::prelude::*;

use super::movement::MovementSettings;

/// Each from [`Stats::MIN`] to [`Stats::MAX`]. All at [`Stats::AVERAGE`] give the values of
/// `MovementSettings::default()`.
// shortcut: nothing raises or lowers them during play yet; a change takes effect at the next spawn.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Stats {
    /// How high the player jumps, and how high an edge they can grab.
    pub agility: u8,
    /// How hard the player throws.
    pub strength: u8,
    /// How fast the player sprints and crouches. Walking stays the same.
    pub speed: u8,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            agility: Self::AVERAGE,
            strength: Self::AVERAGE,
            speed: Self::AVERAGE,
        }
    }
}

impl Stats {
    #[cfg(test)]
    pub const MIN: u8 = 1;
    pub const MAX: u8 = 10;
    const AVERAGE: u8 = 5;

    pub(super) fn movement(&self) -> MovementSettings {
        let above = |stat: u8| f32::from(stat) - f32::from(Self::AVERAGE);
        let average = MovementSettings::default();
        MovementSettings {
            jump_speed: average.jump_speed + 0.08 * above(self.agility),
            grab_reach: average.grab_reach + 0.04 * above(self.agility),
            sprint_speed: average.sprint_speed + 0.4 * above(self.speed),
            crouch_speed: average.crouch_speed + 0.2 * above(self.speed),
            ..average
        }
    }

    /// The speed that a throw gives to this mass in kg, in m/s.
    pub(super) fn throw_speed(&self, mass: f32) -> f32 {
        /// In kg m/s, for each point of strength.
        const IMPULSE: f32 = 12.0;
        /// An arm is no faster than this, however light the thing it throws.
        const FASTEST: f32 = 12.0;
        (IMPULSE * f32::from(self.strength) / mass).min(FASTEST)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::{LEVEL, SUBHEIGHT_SIZE};

    #[test]
    fn every_stat_keeps_the_rules_of_movement() {
        let mut last: Option<MovementSettings> = None;
        for stat in Stats::MIN..=Stats::MAX {
            let stats = Stats {
                agility: stat,
                strength: stat,
                speed: stat,
            };
            let it = stats.movement();
            // Crouching never reaches walking, and a walk never starts a slide.
            assert!(it.crouch_speed > 0.0 && it.crouch_speed < it.walk_speed);
            assert!(it.sprint_speed * 0.75 > it.walk_speed);
            // No agility reaches the next level from the floor.
            let highest = it.jump_speed.powi(2) / (2.0 * 9.81) + it.grab_reach;
            assert!(highest < LEVEL as f32 * SUBHEIGHT_SIZE, "{stat}: {highest}");
            if let Some(last) = last {
                assert!(it.jump_speed > last.jump_speed && it.grab_reach > last.grab_reach);
                assert!(it.sprint_speed > last.sprint_speed && it.crouch_speed > last.crouch_speed);
                assert_eq!(it.walk_speed, last.walk_speed);
            }
            last = Some(it);
        }
    }
}
