mod core;
mod debug;
mod enemies;
mod input;
mod interaction;
mod objective;
mod player;
mod rendering;
mod ui;
mod world;

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, WindowMode};

use core::session::GamePhase;
use world::{MapPart, Mode, WorldConfig};

/// The desktop binary calls this; on Android `bevy_main` makes it the entry point of the library.
#[bevy_main]
pub fn main() -> AppExit {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let mode = if args.iter().any(|arg| arg == "--windowed") {
        WindowMode::Windowed
    } else {
        // Primary, not Current: there is no current monitor before the window exists.
        WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
    };
    let seed = args.iter().position(|arg| arg == "--seed").map(|at| {
        args.get(at + 1)
            .and_then(|seed| seed.to_str())
            .and_then(|seed| seed.parse().ok())
            .unwrap_or_else(|| {
                eprintln!("--seed needs a whole number from 0 to {}", u64::MAX);
                std::process::exit(2);
            })
    });
    let map_mode = args.iter().position(|arg| arg == "--mode").map(|at| {
        args.get(at + 1)
            .and_then(|mode| mode.to_str())
            .and_then(|mode| mode.parse().ok())
            .unwrap_or_else(|| {
                eprintln!("--mode needs one of: floating, wall, ground");
                std::process::exit(2);
            })
    });

    let part = MapPart::from_args(std::env::args_os().skip(1)).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    });
    if part.is_some() && map_mode.is_some() {
        eprintln!("--mode shapes a generated city, so it cannot be used with --map");
        std::process::exit(2);
    }

    let mut app = App::new();
    // First, so that a bad script is reported before anything starts.
    app.add_plugins(debug::DebugPlugin);
    let debug = app.world().contains_resource::<debug::Script>();
    app.add_plugins((
        DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "walkr".into(),
                mode,
                // Waiting for the screen would hide what a frame costs.
                present_mode: if debug {
                    PresentMode::AutoNoVsync
                } else {
                    PresentMode::default()
                },
                ..default()
            }),
            ..default()
        }),
        PhysicsPlugins::default(),
    ));
    // Per-pass GPU timings for `info`; needs the render app, so after `DefaultPlugins`.
    if args.iter().any(|arg| arg == "--gpu-passes") {
        app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin);
    }

    if debug || seed.is_some() || part.is_some() {
        let seed = seed.unwrap_or_else(rand::random);
        app.insert_resource(WorldConfig {
            seed,
            mode: match part {
                Some(_) => Mode::Floating,
                None => map_mode.unwrap_or_else(|| Mode::from_seed(seed)),
            },
        });
        if let Some(part) = part {
            app.insert_resource(part);
        } else if !debug {
            ui::main_menu::remember_seed(seed);
        }
        app.insert_state(GamePhase::Loading);
    } else {
        app.insert_state(GamePhase::Menu);
    }

    app.add_plugins((
        ui::main_menu::MainMenuPlugin { mode: map_mode },
        ui::main_menu::MenuGlitchPlugin,
    ))
    .add_plugins((
        core::settings::SettingsPlugin,
        ui::pause::PausePlugin,
        ui::death_screen::DeathScreenPlugin,
        core::awake::AwakePlugin,
        input::InputPlugin,
        input::touch::TouchPlugin,
        player::PlayerPlugin,
        ui::hud::HudPlugin,
        world::WorldPlugin,
        world::pipes::PipesPlugin,
        world::power::PowerPlugin,
        world::props::PropsPlugin,
        rendering::fallback::FallbackPlugin,
        rendering::palette::CityPalettePlugin,
        rendering::lighting::LightingPlugin,
    ))
    .add_plugins((
        ui::loading_screen::LoadingScreenPlugin,
        ui::level_complete::LevelCompletePlugin,
        rendering::camera_effects::CameraEffectsPlugin,
        rendering::dizzy::DizzyPlugin,
        ui::fps::FpsPlugin,
        interaction::InteractionPlugin,
        enemies::EnemiesPlugin,
        world::doors::DoorsPlugin,
        world::stations::StationsPlugin,
        world::lifts::LiftsPlugin,
        world::hoists::HoistsPlugin,
        world::crates::CratesPlugin,
        world::zones::FurniturePlugin,
        objective::ObjectivePlugin,
        objective::scan::ScanPlugin,
    ))
    .run()
}
