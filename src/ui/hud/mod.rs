//! The health and energy strips share a tilted 3D panel in the top-left corner. An overlay camera
//! renders the panel, and an underdamped spring makes it lag behind look rotations.

mod panel;
mod spring;
#[cfg(test)]
mod tests;
mod threat;

use bevy::{camera::visibility::RenderLayers, prelude::*};

use crate::{
    core::session::game_start,
    player::{LifeState, PlayerCamera},
};

use panel::{panel_bundle, update_panel};
use spring::{HudPivot, RubberBand, reset_rubber_band, update_rubber_band};

const HUD_LAYER: usize = 1;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_plugins(threat::ThreatPlugin)
            .add_systems(start, spawn_hud)
            .add_systems(OnEnter(LifeState::Respawning), reset_rubber_band)
            .add_systems(OnEnter(LifeState::Alive), reset_rubber_band)
            .add_systems(
                RunFixedMainLoop,
                (sync_hud_camera, update_rubber_band, update_panel)
                    .chain()
                    .in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
            );
    }
}

#[derive(Component)]
struct HudCamera;

fn spawn_hud(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Renders after the world camera without clearing colour, so walls cannot clip the panel,
    // while menus and the death screen still draw on top through Bevy's highest-order UI pick.
    commands.spawn((
        Name::new("HUD camera"),
        HudCamera,
        Camera3d::default(),
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        RenderLayers::layer(HUD_LAYER),
        Transform::IDENTITY,
    ));
    commands.spawn((
        Name::new("HUD pivot"),
        HudPivot,
        RubberBand::default(),
        Transform::IDENTITY,
        Visibility::default(),
        children![panel_bundle(&mut meshes, &mut materials)],
    ));
}

fn sync_hud_camera(
    player_camera: Single<&Camera, With<PlayerCamera>>,
    player_projection: Single<Ref<Projection>, With<PlayerCamera>>,
    mut hud_camera: Single<&mut Camera, (With<HudCamera>, Without<PlayerCamera>)>,
    mut hud_projection: Single<&mut Projection, (With<HudCamera>, Without<PlayerCamera>)>,
) {
    if hud_camera.is_active != player_camera.is_active {
        hud_camera.is_active = player_camera.is_active;
    }
    if player_projection.is_changed() || hud_projection.is_added() {
        **hud_projection = (**player_projection).clone();
    }
}
