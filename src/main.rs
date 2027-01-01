mod input;
mod lighting;
mod pause;
mod player;
mod world;

use avian3d::prelude::*;
use bevy::prelude::*;

fn main() -> AppExit {
    App::new()
        .add_plugins((
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window {
                    title: "walkr".into(),
                    ..default()
                }),
                ..default()
            }),
            PhysicsPlugins::default(),
        ))
        .add_plugins((
            pause::PausePlugin,
            input::InputPlugin,
            player::PlayerPlugin,
            world::WorldPlugin,
            lighting::LightingPlugin,
        ))
        .run()
}
