//! Player energy spent during sprinting.

use bevy::prelude::*;

const SPRINT_DRAIN_PER_SECOND: f32 = 10.0;

#[derive(Component)]
pub struct Energy {
    pub current: f32,
}

impl Energy {
    const MAX: f32 = 100.0;

    pub fn fraction(&self) -> f32 {
        (self.current / Self::MAX).clamp(0.0, 1.0)
    }

    pub(super) fn drain_sprint(&mut self, seconds: f32) {
        self.current = (self.current - SPRINT_DRAIN_PER_SECOND * seconds).max(0.0);
    }
}

impl Default for Energy {
    fn default() -> Self {
        Self { current: Self::MAX }
    }
}
