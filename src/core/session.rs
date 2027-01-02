use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use bevy::{
    ecs::schedule::{InternedScheduleLabel, ScheduleLabel},
    prelude::*,
};

#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum GamePhase {
    #[default]
    Playing,
    Menu,
    /// The city is being built on a background thread; `LoadProgress` says how far it got.
    Loading,
    /// The player left the level; the "Level completed" screen stands alone, without a city.
    Completed,
}

/// Whether the app has phases. Headless tests of single plugins have none and start at once.
pub(crate) fn has_phases(app: &App) -> bool {
    app.world().contains_resource::<State<GamePhase>>()
}

/// Standalone gameplay plugins can still start immediately in headless tests.
pub(crate) fn game_start(app: &App) -> InternedScheduleLabel {
    if has_phases(app) {
        OnEnter(GamePhase::Playing).intern()
    } else {
        Startup.intern()
    }
}

pub(crate) fn game_is_playing(phase: Option<Res<State<GamePhase>>>) -> bool {
    phase.is_none_or(|phase| *phase.get() == GamePhase::Playing)
}

/// How far the city build has got, shared with the thread doing it.
#[derive(Resource, Clone, Default)]
pub(crate) struct LoadProgress(Arc<Steps>);

#[derive(Default)]
struct Steps {
    done: AtomicU32,
    total: AtomicU32,
}

impl LoadProgress {
    /// The number of steps may grow once the builder knows it, as long as it is set before they run.
    pub(crate) fn set_total(&self, total: u32) {
        self.0.total.store(total, Ordering::Relaxed);
    }

    pub(crate) fn step(&self) {
        self.0.done.fetch_add(1, Ordering::Relaxed);
    }

    /// From 0 to 1; 0 until the total is known.
    pub(crate) fn fraction(&self) -> f32 {
        let total = self.0.total.load(Ordering::Relaxed);
        let done = self.0.done.load(Ordering::Relaxed);
        if total == 0 {
            0.0
        } else {
            (done as f32 / total as f32).min(1.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_counts_steps_of_the_total() {
        let progress = LoadProgress::default();
        assert_eq!(progress.fraction(), 0.0);
        progress.set_total(4);
        progress.clone().step();
        assert_eq!(progress.fraction(), 0.25);
    }
}
