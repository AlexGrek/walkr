//! Keeps the display and the computer awake while playing. Gamepad input alone does not count
//! as activity for the operating system. Pausing allows sleep again.

#[cfg(target_os = "android")]
use bevy::android::{ANDROID_APP, android_activity::WindowManagerFlags as Flags};
use bevy::prelude::*;
#[cfg(not(target_os = "android"))]
use keepawake::KeepAwake;

use super::session::{GamePhase, game_is_playing};
use crate::ui::pause::PauseState;

pub struct AwakePlugin;

impl Plugin for AwakePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_os = "android"))]
        app.init_non_send::<AwakeLock>();
        app.add_systems(
            OnEnter(PauseState::Running),
            stay_awake.run_if(game_is_playing),
        )
        .add_systems(OnEnter(GamePhase::Playing), stay_awake)
        .add_systems(OnExit(GamePhase::Playing), allow_sleep)
        .add_systems(OnEnter(PauseState::Paused), allow_sleep);
    }
}

/// Non-send because Windows ties the request to the thread that made it.
#[cfg(not(target_os = "android"))]
#[derive(Default)]
struct AwakeLock(Option<KeepAwake>);

#[cfg(not(target_os = "android"))]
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

#[cfg(not(target_os = "android"))]
fn allow_sleep(mut lock: NonSendMut<AwakeLock>) {
    lock.0 = None;
}

#[cfg(target_os = "android")]
fn stay_awake() {
    if let Some(app) = ANDROID_APP.get() {
        app.set_window_flags(Flags::KEEP_SCREEN_ON, Flags::empty());
    }
}

#[cfg(target_os = "android")]
fn allow_sleep() {
    if let Some(app) = ANDROID_APP.get() {
        app.set_window_flags(Flags::empty(), Flags::KEEP_SCREEN_ON);
    }
}
