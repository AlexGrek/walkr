use avian3d::prelude::LinearVelocity;
use bevy::{
    anti_alias::fxaa::Fxaa,
    pbr::{ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel},
    post_process::{bloom::Bloom, effect_stack::ChromaticAberration},
    prelude::*,
};

use crate::player::{MovementSettings, Player, PlayerCamera};

const IDLE_ABERRATION: f32 = 0.0025;
const SPRINT_ABERRATION: f32 = 0.008;

pub struct CameraEffectsPlugin;

impl Plugin for CameraEffectsPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(add_camera_effects)
            .add_systems(Update, update_aberration);
    }
}

fn add_camera_effects(camera: On<Add<PlayerCamera>>, mut commands: Commands) {
    commands.entity(camera.entity).insert((
        // SSAO needs single-sampled depth and normals. FXAA smooths the finished image.
        Msaa::Off,
        Fxaa::default(),
        ScreenSpaceAmbientOcclusion {
            quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Medium,
            ..default()
        },
        Bloom {
            intensity: 0.09,
            ..Bloom::OLD_SCHOOL
        },
        ChromaticAberration {
            intensity: IDLE_ABERRATION,
            max_samples: 4,
            ..default()
        },
    ));
}

fn update_aberration(
    player: Single<(&LinearVelocity, &MovementSettings), With<Player>>,
    mut camera: Single<&mut ChromaticAberration, With<PlayerCamera>>,
) {
    let (velocity, movement) = *player;
    let speed_fraction = (velocity.length() / movement.sprint_speed).clamp(0.0, 1.0);
    camera.intensity = IDLE_ABERRATION.lerp(SPRINT_ABERRATION, speed_fraction);
}
