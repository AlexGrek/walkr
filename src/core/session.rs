use bevy::{
    ecs::schedule::{InternedScheduleLabel, ScheduleLabel},
    prelude::*,
};

#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum GamePhase {
    #[default]
    Playing,
    Menu,
}

/// Standalone gameplay plugins can still start immediately in headless tests.
pub(crate) fn game_start(app: &App) -> InternedScheduleLabel {
    if app.world().contains_resource::<State<GamePhase>>() {
        OnEnter(GamePhase::Playing).intern()
    } else {
        Startup.intern()
    }
}

pub(crate) fn game_is_playing(phase: Option<Res<State<GamePhase>>>) -> bool {
    phase.is_none_or(|phase| *phase.get() == GamePhase::Playing)
}
