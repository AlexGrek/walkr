//! Keeps the display and the computer awake while playing. Gamepad input alone does not count
//! as activity for the operating system. Pausing allows sleep again.

use bevy::prelude::*;
use keepawake::KeepAwake;

use super::session::{GamePhase, game_is_playing};
use crate::ui::pause::PauseState;

pub struct AwakePlugin;

impl Plugin for AwakePlugin {
    fn build(&self, app: &mut App) {
        app.init_non_send::<AwakeLock>()
            .add_systems(
                OnEnter(PauseState::Running),
                stay_awake.run_if(game_is_playing),
            )
            .add_systems(OnEnter(GamePhase::Playing), stay_awake)
            .add_systems(OnExit(GamePhase::Playing), allow_sleep)
            .add_systems(OnEnter(PauseState::Paused), allow_sleep);
    }
}

/// Non-send because Windows ties the request to the thread that made it.
#[derive(Default)]
struct AwakeLock(Option<KeepAwake>);

fn stay_awake(mut lock: NonSendMut<AwakeLock>) {
    match keepawake::Builder::default()
        .display(true)
        .idle(true)
        .reason("Game is running")
        .app_name("walkr")
        .create()
    {
        Ok(awake) => lock.0 = Some(awake),
        Err(error) => warn!("Cannot prevent sleep: {error}"),
    }
}

fn allow_sleep(mut lock: NonSendMut<AwakeLock>) {
    lock.0 = None;
}
