use std::f32::consts::TAU;

use bevy::{light::CascadeShadowConfigBuilder, prelude::*};

use super::palette::CityPalette;
use crate::{
    core::session::{GamePhase, game_start},
    world::WorldConfig,
};

/// High enough that platforms under other platforms stay readable.
const AMBIENT_BRIGHTNESS: f32 = 250.0;
const MOON_ILLUMINANCE: f32 = 600.0;
/// Radians off vertical, so that edges read.
const MOON_TILT: f32 = 0.35;
/// Covers the diagonal of the 99 x 99 m city.
const SHADOW_DISTANCE: f32 = 140.0;
const FIRST_CASCADE_FAR_BOUND: f32 = 8.0;

pub struct LightingPlugin;

impl Plugin for LightingPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(start, setup_night_light);
    }
}

fn setup_night_light(mut commands: Commands, config: Res<WorldConfig>) {
    let palette = CityPalette::from_seed(config.seed);
    commands.insert_resource(GlobalAmbientLight {
        color: palette.ambient_light(),
        brightness: AMBIENT_BRIGHTNESS,
        ..default()
    });
    commands.spawn((
        Name::new("Moon"),
        DespawnOnExit(GamePhase::Playing),
        DirectionalLight {
            color: palette.moonlight(),
            illuminance: MOON_ILLUMINANCE,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(
            EulerRot::YXZ,
            MOON_TILT,
            MOON_TILT - TAU / 4.0,
            0.0,
        )),
        CascadeShadowConfigBuilder {
            first_cascade_far_bound: FIRST_CASCADE_FAR_BOUND,
            maximum_distance: SHADOW_DISTANCE,
            ..default()
        }
        .build(),
    ));
}
