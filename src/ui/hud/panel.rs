//! Geometry, layout, and colors for the health and energy strips.

use bevy::{
    camera::visibility::RenderLayers,
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
    window::PrimaryWindow,
};

use crate::player::{Energy, Health, Player, PlayerCamera};

use super::HUD_LAYER;

/// Distance from the overlay camera to the panel's left edge, in metres.
pub(super) const DEPTH: f32 = 0.5;
const HEALTH_THICKNESS_PX: f32 = 4.0;
const ENERGY_THICKNESS_PX: f32 = 1.5;
const ROW_SPACING_PX: f32 = 8.0;
const MARGIN_X_PX: f32 = 36.0;
const MARGIN_Y_PX: f32 = 32.0;
const BAR_WIDTH_FRACTION: f32 = 0.22;
/// Recedes into depth toward the right so perspective tapers the bar inward from the corner.
const TILT_YAW: f32 = 7.0_f32.to_radians();
const TILT_PITCH: f32 = 0.0;
const DEFAULT_FOV: f32 = 75.0_f32.to_radians();

const HEALTH_TRACK_COLOR: Color = Color::srgba(0.15, 0.45, 0.55, 0.25);
const ENERGY_TRACK_COLOR: Color = Color::srgba(0.6, 0.6, 0.6, 0.25);

#[derive(Component)]
pub(super) struct HudPanel;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Bar {
    Health,
    Energy,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Fill,
    Track,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) struct Segment {
    pub(super) bar: Bar,
    pub(super) part: Part,
}

struct BarLayout {
    left: f32,
    top: f32,
    pixel_size: f32,
    full_length: f32,
}

impl BarLayout {
    fn compute(window: &Window, projection: &Projection) -> Self {
        let fov = match projection {
            Projection::Perspective(perspective) => perspective.fov,
            _ => DEFAULT_FOV,
        };
        let frustum_height = 2.0 * DEPTH * (fov * 0.5).tan();
        let pixel_size = frustum_height / window.height().max(1.0);
        let frustum_width = pixel_size * window.width().max(1.0);
        Self {
            left: -0.5 * frustum_width + MARGIN_X_PX * pixel_size,
            top: 0.5 * frustum_height - MARGIN_Y_PX * pixel_size,
            pixel_size,
            full_length: BAR_WIDTH_FRACTION * frustum_width,
        }
    }
}

fn anchor_rotation() -> Quat {
    Quat::from_euler(EulerRot::YXZ, TILT_YAW, TILT_PITCH, 0.0)
}

pub(super) fn fill_color(bar: Bar, fraction: f32) -> Color {
    let (low, mid, high, midpoint) = match bar {
        Bar::Health => (
            Vec4::new(1.0, 0.15, 0.25, 0.80),
            Vec4::new(1.0, 0.72, 0.15, 0.75),
            Vec4::new(0.15, 0.95, 1.0, 0.72),
            0.5,
        ),
        Bar::Energy => (
            Vec4::new(1.0, 0.36, 0.0, 0.80),
            Vec4::new(1.0, 0.91, 0.15, 0.80),
            Vec4::new(1.0, 1.0, 1.0, 0.80),
            0.25,
        ),
    };
    let fraction = fraction.clamp(0.0, 1.0);
    let rgba = if fraction < midpoint {
        low.lerp(mid, fraction / midpoint)
    } else {
        mid.lerp(high, (fraction - midpoint) / (1.0 - midpoint))
    };
    Color::srgba(rgba.x, rgba.y, rgba.z, rgba.w)
}

pub(super) fn panel_bundle(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> impl Bundle {
    let quad = meshes.add(Rectangle::new(1.0, 1.0));
    let mut material = |base_color| {
        materials.add(StandardMaterial {
            base_color,
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        })
    };
    (
        Name::new("HUD panel"),
        HudPanel,
        Transform::from_xyz(0.0, 0.0, -DEPTH).with_rotation(anchor_rotation()),
        Visibility::default(),
        children![
            segment_bundle(
                "Health bar fill",
                Bar::Health,
                Part::Fill,
                quad.clone(),
                material(fill_color(Bar::Health, 1.0)),
            ),
            segment_bundle(
                "Health bar track",
                Bar::Health,
                Part::Track,
                quad.clone(),
                material(HEALTH_TRACK_COLOR),
            ),
            segment_bundle(
                "Energy bar fill",
                Bar::Energy,
                Part::Fill,
                quad.clone(),
                material(fill_color(Bar::Energy, 1.0)),
            ),
            segment_bundle(
                "Energy bar track",
                Bar::Energy,
                Part::Track,
                quad,
                material(ENERGY_TRACK_COLOR),
            ),
        ],
    )
}

fn segment_bundle(
    name: &'static str,
    bar: Bar,
    part: Part,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
) -> impl Bundle {
    (
        Name::new(name),
        Segment { bar, part },
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::default(),
        Visibility::Hidden,
        RenderLayers::layer(HUD_LAYER),
        NotShadowCaster,
        NotShadowReceiver,
    )
}

pub(super) fn update_panel(
    window: Single<&Window, With<PrimaryWindow>>,
    projection: Single<&Projection, With<PlayerCamera>>,
    vitals: Single<(&Health, &Energy), With<Player>>,
    mut panel: Single<&mut Transform, (With<HudPanel>, Without<Segment>)>,
    mut segments: Query<(
        &Segment,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let layout = BarLayout::compute(&window, &projection);
    panel.translation = Vec3::new(layout.left, layout.top, -DEPTH);
    let (health, energy) = vitals.into_inner();

    // Placed edge-to-edge so semi-transparent quads never overlap or double-blend.
    for (segment, mut transform, mut visibility, material_handle) in &mut segments {
        let (fraction, row_px, thickness_px) = match segment.bar {
            Bar::Health => (health.fraction(), 0.0, HEALTH_THICKNESS_PX),
            Bar::Energy => (energy.fraction(), ROW_SPACING_PX, ENERGY_THICKNESS_PX),
        };
        let y = -row_px * layout.pixel_size;
        let thickness = thickness_px * layout.pixel_size;
        let fill_len = layout.full_length * fraction;
        match segment.part {
            Part::Fill => {
                transform.translation = Vec3::new(0.5 * fill_len, y, 0.0);
                transform.scale = Vec3::new(fill_len.max(1e-5), thickness, 1.0);
                visibility.set_if_neq(if fraction <= 0.001 {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                });
                let desired_color = fill_color(segment.bar, fraction);
                if materials
                    .get(&material_handle.0)
                    .is_some_and(|material| material.base_color != desired_color)
                    && let Some(mut material) = materials.get_mut(&material_handle.0)
                {
                    material.base_color = desired_color;
                }
            }
            Part::Track => {
                let track_len = layout.full_length - fill_len;
                transform.translation = Vec3::new(fill_len + 0.5 * track_len, y, 0.0);
                transform.scale = Vec3::new(track_len.max(1e-5), thickness, 1.0);
                visibility.set_if_neq(if fraction >= 0.999 {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                });
            }
        }
    }
}
