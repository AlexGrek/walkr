mod awake;
mod death_screen;
mod debug;
mod fallback;
mod health_bar;
mod input;
mod lighting;
mod pause;
mod player;
mod props;
mod settings;
mod touch;
mod world;

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, WindowMode};

fn main() -> AppExit {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let mode = if args.iter().any(|arg| arg == "--windowed") {
        WindowMode::Windowed
    } else {
        // Primary, not Current: there is no current monitor before the window exists.
        WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
    };
    let seed = match args.iter().position(|arg| arg == "--seed") {
        None => rand::random(),
        Some(at) => args
            .get(at + 1)
            .and_then(|seed| seed.to_str())
            .and_then(|seed| seed.parse().ok())
            .unwrap_or_else(|| {
                eprintln!("--seed needs a whole number from 0 to {}", u64::MAX);
                std::process::exit(2);
            }),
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
            settings::SettingsPlugin,
            pause::PausePlugin,
            death_screen::DeathScreenPlugin,
            awake::AwakePlugin,
            input::InputPlugin,
            touch::TouchPlugin,
            player::PlayerPlugin,
            health_bar::HealthBarPlugin,
            world::WorldPlugin { seed },
            props::PropsPlugin { seed },
            fallback::FallbackPlugin,
            lighting::LightingPlugin,
        ))
        .run()
}
