mod awake;
mod debug;
mod input;
mod lighting;
mod pause;
mod player;
mod touch;
mod world;

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, WindowMode};

fn main() -> AppExit {
    let mode = if std::env::args().any(|arg| arg == "--windowed") {
        WindowMode::Windowed
    } else {
        // Primary, not Current: there is no current monitor before the window exists.
        WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
    };

    App::new()
        // First, so that a bad script is reported before anything starts.
        .add_plugins(debug::DebugPlugin)
        .add_plugins((
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window {
                    title: "walkr".into(),
                    mode,
                    ..default()
                }),
                ..default()
            }),
            PhysicsPlugins::default(),
        ))
        .add_plugins((
            pause::PausePlugin,
            awake::AwakePlugin,
            input::InputPlugin,
            touch::TouchPlugin,
            player::PlayerPlugin,
            world::WorldPlugin,
            lighting::LightingPlugin,
        ))
        .run()
}
