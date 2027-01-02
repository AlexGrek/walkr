//! The health and energy strips share a tilted 3D panel in the top-left corner. An overlay camera
//! renders the panel, and fast look rotations ease it away from its resting position.

pub(crate) mod arrow;
mod lag;
mod panel;
#[cfg(test)]
mod tests;
mod threat;

use bevy::{
    camera::{Hdr, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
};

use crate::{
    core::session::{GamePhase, game_start},
    player::{LifeState, PlayerCamera},
};

use lag::{HudPivot, PanelLag, reset_panel_lag, update_panel_lag};
use panel::{panel_bundle, update_panel};

const HUD_LAYER: usize = 1;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_plugins(threat::ThreatPlugin)
            .add_systems(start, spawn_hud)
            .add_systems(OnEnter(LifeState::Respawning), reset_panel_lag)
            .add_systems(OnEnter(LifeState::Alive), reset_panel_lag)
            .add_systems(
                RunFixedMainLoop,
                (sync_hud_camera, update_panel_lag, update_panel)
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
        DespawnOnExit(GamePhase::Playing),
        HudCamera,
        Camera3d::default(),
        // Match the player camera's target format and sample count so the overlay loads
        // its completed image. That image has already been tone-mapped.
        Hdr,
        Msaa::Off,
        Tonemapping::None,
        DebandDither::Disabled,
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
        DespawnOnExit(GamePhase::Playing),
        HudPivot,
        PanelLag::default(),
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
