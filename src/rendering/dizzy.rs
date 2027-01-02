//! Double-vision ghosting while the player is dizzy from a fall (see `Health::dizziness`).

use bevy::{
    anti_alias::fxaa::fxaa,
    core_pipeline::{
        Core3dSystems,
        fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin},
    },
    ecs::{schedule::ScheduleConfigs, system::BoxedSystem},
    prelude::*,
    render::{RenderApp, extract_component::ExtractComponent, render_resource::ShaderType},
    shader::ShaderRef,
};

use crate::player::{Health, Player, PlayerCamera};

pub struct DizzyPlugin;

impl Plugin for DizzyPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FullscreenMaterialPlugin::<Dizzy>::default())
            .add_systems(Update, update_dizzy);
    }
}

/// Lives on the player camera only while dizzy, so the pass costs nothing otherwise.
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType, Default)]
#[extract_app(RenderApp)]
struct Dizzy {
    amount: f32,
    time: f32,
}

impl FullscreenMaterial for Dizzy {
    fn fragment_shader() -> ShaderRef {
        "shaders/dizzy.wesl".into()
    }

    // Ghost the antialiased image after tonemapping. Order the passes because they both
    // read and flip the view target.
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(Core3dSystems::PostProcess).after(fxaa)
    }
}

fn update_dizzy(
    mut commands: Commands,
    time: Res<Time>,
    health: Single<&Health, With<Player>>,
    camera: Single<Entity, With<PlayerCamera>>,
) {
    let amount = health.dizziness();
    let mut camera = commands.entity(*camera);
    if amount > 0.0 {
        camera.insert(Dizzy {
            amount,
            time: time.elapsed_secs(),
        });
    } else {
        camera.remove::<Dizzy>();
    }
}
