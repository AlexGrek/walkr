//! The player's health bar: a 4-pixel-wide, semi-transparent 3D strip tilted into the top-left
//! corner on an overlay camera, lagging behind look rotations on an underdamped spring.

use bevy::{
    camera::visibility::RenderLayers,
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
    window::PrimaryWindow,
};

use crate::player::{Health, LifeState, LookAngles, Player, PlayerCamera};

const HUD_LAYER: usize = 1;
/// Distance from the overlay camera to the bar's left edge, in metres.
const DEPTH: f32 = 0.5;
const LINE_WIDTH_PX: f32 = 4.0;
const MARGIN_X_PX: f32 = 36.0;
const MARGIN_Y_PX: f32 = 32.0;
const BAR_WIDTH_FRACTION: f32 = 0.22;
/// Recedes into depth toward the right so perspective tapers the bar inward from the corner.
const TILT_YAW: f32 = 7.0_f32.to_radians();
const TILT_PITCH: f32 = 0.0;
const DEFAULT_FOV: f32 = 75.0_f32.to_radians();

/// Natural frequency (rad/s) and damping ratio (< 1 for slight rubber-band overshoot).
const SPRING_OMEGA: f32 = 18.0;
const SPRING_ZETA: f32 = 0.48;
/// Keeps fast flicks inside the corner of the view instead of wrapping behind the camera.
const MAX_LAG: f32 = 14.0_f32.to_radians();
const MAX_DT: f32 = 0.1;
const SUBSTEP: f32 = 1.0 / 120.0;

const TRACK_COLOR: Color = Color::srgba(0.15, 0.45, 0.55, 0.25);

pub struct HealthBarPlugin;

impl Plugin for HealthBarPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_health_bar)
            .add_systems(OnEnter(LifeState::Respawning), reset_rubber_band)
            .add_systems(OnEnter(LifeState::Alive), reset_rubber_band)
            .add_systems(
                RunFixedMainLoop,
                (
                    sync_hud_camera,
                    update_rubber_band,
                    place_bar_anchor,
                    update_bar_segments,
                )
                    .chain()
                    .in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
            );
    }
}

#[derive(Component)]
struct HudCamera;

/// Stays at the origin like [`HudCamera`], so camera translations never move the bar.
#[derive(Component)]
struct HudPivot;

#[derive(Component, Default)]
struct RubberBand {
    orientation: Quat,
    angular_velocity: Vec3,
    initialized: bool,
}

#[derive(Component)]
struct BarAnchor;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Segment {
    Fill,
    Track,
}

struct BarLayout {
    left: f32,
    top: f32,
    thickness: f32,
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
            thickness: LINE_WIDTH_PX * pixel_size,
            full_length: BAR_WIDTH_FRACTION * frustum_width,
        }
    }
}

fn anchor_rotation() -> Quat {
    Quat::from_euler(EulerRot::YXZ, TILT_YAW, TILT_PITCH, 0.0)
}

/// Two-stop sRGBA ramp from neon red through amber to neon cyan, avoiding a grey RGB midpoint.
fn fill_color(fraction: f32) -> Color {
    const LOW: Vec4 = Vec4::new(1.0, 0.15, 0.25, 0.80);
    const MID: Vec4 = Vec4::new(1.0, 0.72, 0.15, 0.75);
    const HIGH: Vec4 = Vec4::new(0.15, 0.95, 1.0, 0.72);

    let t = fraction.clamp(0.0, 1.0);
    let rgba = if t < 0.5 {
        LOW.lerp(MID, t * 2.0)
    } else {
        MID.lerp(HIGH, (t - 0.5) * 2.0)
    };
    Color::srgba(rgba.x, rgba.y, rgba.z, rgba.w)
}

fn spawn_health_bar(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Renders after the world camera without clearing colour, so walls cannot clip the bar,
    // while menus and the death screen still draw on top through Bevy's highest-order UI pick.
    commands.spawn((
        Name::new("Health bar camera"),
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

    let quad = meshes.add(Rectangle::new(1.0, 1.0));
    let fill_material = materials.add(StandardMaterial {
        base_color: fill_color(1.0),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    let track_material = materials.add(StandardMaterial {
        base_color: TRACK_COLOR,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });

    commands.spawn((
        Name::new("Health bar pivot"),
        HudPivot,
        RubberBand::default(),
        Transform::IDENTITY,
        Visibility::default(),
        children![(
            Name::new("Health bar anchor"),
            BarAnchor,
            Transform::from_xyz(0.0, 0.0, -DEPTH).with_rotation(anchor_rotation()),
            Visibility::default(),
            children![
                (
                    Name::new("Health bar fill"),
                    Segment::Fill,
                    Mesh3d(quad.clone()),
                    MeshMaterial3d(fill_material),
                    Transform::default(),
                    Visibility::default(),
                    RenderLayers::layer(HUD_LAYER),
                    NotShadowCaster,
                    NotShadowReceiver,
                ),
                (
                    Name::new("Health bar track"),
                    Segment::Track,
                    Mesh3d(quad),
                    MeshMaterial3d(track_material),
                    Transform::default(),
                    Visibility::Hidden,
                    RenderLayers::layer(HUD_LAYER),
                    NotShadowCaster,
                    NotShadowReceiver,
                ),
            ],
        )],
    ));
}

fn reset_rubber_band(mut bands: Query<&mut RubberBand>) {
    for mut band in &mut bands {
        band.initialized = false;
        band.angular_velocity = Vec3::ZERO;
    }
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

/// Shortest-arc axis and angle (in `[0, PI]`) rotating `from` onto `to`.
fn shortest_rotation(from: Quat, to: Quat) -> (Vec3, f32) {
    let mut delta = (to * from.inverse()).normalize();
    if delta.w < 0.0 {
        delta = -delta;
    }
    let (axis, angle) = delta.to_axis_angle();
    if angle > 1e-6 && axis.is_finite() {
        (axis, angle)
    } else {
        (Vec3::Y, 0.0)
    }
}

fn update_rubber_band(
    time: Res<Time>,
    angles: Single<&LookAngles, With<Player>>,
    pivot: Single<(&mut RubberBand, &mut Transform), With<HudPivot>>,
) {
    let target = angles.rotation();
    let (mut band, mut transform) = pivot.into_inner();
    if !band.initialized {
        band.orientation = target;
        band.angular_velocity = Vec3::ZERO;
        band.initialized = true;
    }

    let (axis, angle) = shortest_rotation(band.orientation, target);
    if angle > MAX_LAG {
        band.orientation =
            (Quat::from_axis_angle(axis, angle - MAX_LAG) * band.orientation).normalize();
        let outward = band.angular_velocity.dot(axis);
        if outward < 0.0 {
            band.angular_velocity -= axis * outward;
        }
    }

    let dt = time.delta_secs().min(MAX_DT);
    if dt > 0.0 {
        let steps = (dt / SUBSTEP).ceil() as u32;
        let h = dt / steps as f32;
        let stiffness = SPRING_OMEGA * SPRING_OMEGA;
        let damping = 2.0 * SPRING_ZETA * SPRING_OMEGA;
        for _ in 0..steps {
            let (axis, angle) = shortest_rotation(band.orientation, target);
            let error = axis * angle;
            let accel = stiffness * error - damping * band.angular_velocity;
            band.angular_velocity += accel * h;
            band.orientation =
                (Quat::from_scaled_axis(band.angular_velocity * h) * band.orientation).normalize();
        }
    }

    transform.rotation = (target.inverse() * band.orientation).normalize();
}

fn place_bar_anchor(
    window: Single<&Window, With<PrimaryWindow>>,
    projection: Single<&Projection, With<PlayerCamera>>,
    mut anchor: Single<&mut Transform, With<BarAnchor>>,
) {
    let layout = BarLayout::compute(&window, &projection);
    anchor.translation = Vec3::new(layout.left, layout.top, -DEPTH);
    anchor.rotation = anchor_rotation();
}

fn update_bar_segments(
    window: Single<&Window, With<PrimaryWindow>>,
    projection: Single<&Projection, With<PlayerCamera>>,
    health: Single<&Health, With<Player>>,
    mut segments: Query<(
        &Segment,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let layout = BarLayout::compute(&window, &projection);
    let fraction = health.fraction().clamp(0.0, 1.0);
    let fill_len = layout.full_length * fraction;
    let track_len = layout.full_length * (1.0 - fraction);
    let desired_color = fill_color(fraction);

    // Placed edge-to-edge so semi-transparent quads never overlap or double-blend.
    for (segment, mut transform, mut visibility, material_handle) in &mut segments {
        match segment {
            Segment::Fill => {
                transform.translation = Vec3::new(0.5 * fill_len, 0.0, 0.0);
                transform.scale = Vec3::new(fill_len.max(1e-5), layout.thickness, 1.0);
                visibility.set_if_neq(if fraction <= 0.001 {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                });
                if materials
                    .get(&material_handle.0)
                    .is_some_and(|material| material.base_color != desired_color)
                    && let Some(mut material) = materials.get_mut(&material_handle.0)
                {
                    material.base_color = desired_color;
                }
            }
            Segment::Track => {
                transform.translation = Vec3::new(fill_len + 0.5 * track_len, 0.0, 0.0);
                transform.scale = Vec3::new(track_len.max(1e-5), layout.thickness, 1.0);
                visibility.set_if_neq(if fraction >= 0.999 {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::{state::app::StatesPlugin, time::TimeUpdateStrategy};

    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            TransformPlugin,
            AssetPlugin::default(),
        ))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_state::<LifeState>()
        .add_plugins(HealthBarPlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 64.0,
        )));

        app.world_mut().spawn((
            Window {
                resolution: UVec2::new(1280, 720).into(),
                ..default()
            },
            PrimaryWindow,
        ));
        app.world_mut().spawn((
            Player,
            LookAngles::default(),
            Health::default(),
            Transform::default(),
        ));
        app.world_mut().spawn((
            PlayerCamera,
            Camera::default(),
            Projection::Perspective(PerspectiveProjection {
                fov: 75.0_f32.to_radians(),
                ..default()
            }),
            Transform::default(),
        ));
        app.update();
        app
    }

    fn pivot_transform(app: &mut App) -> Transform {
        *app.world_mut()
            .query_filtered::<&Transform, With<HudPivot>>()
            .single(app.world())
            .unwrap()
    }

    fn segment_state(
        app: &mut App,
        target: Segment,
    ) -> (Transform, Visibility, Handle<StandardMaterial>) {
        app.world_mut()
            .query::<(
                &Segment,
                &Transform,
                &Visibility,
                &MeshMaterial3d<StandardMaterial>,
            )>()
            .iter(app.world())
            .find(|(segment, ..)| **segment == target)
            .map(|(_, tf, vis, mat)| (*tf, *vis, mat.0.clone()))
            .unwrap()
    }

    #[test]
    fn places_four_pixel_tilted_bar_in_top_left() {
        let mut app = app();
        let anchor = *app
            .world_mut()
            .query_filtered::<&Transform, With<BarAnchor>>()
            .single(app.world())
            .unwrap();
        assert!(anchor.translation.x < 0.0);
        assert!(anchor.translation.y > 0.0);
        assert_eq!(anchor.translation.z, -DEPTH);
        assert_ne!(anchor.rotation, Quat::IDENTITY);

        let (fill, _, _) = segment_state(&mut app, Segment::Fill);
        let expected_thickness = 4.0 * 2.0 * DEPTH * 37.5_f32.to_radians().tan() / 720.0;
        assert!((fill.scale.y - expected_thickness).abs() < 1e-5);
    }

    #[test]
    fn camera_translation_does_not_move_bar() {
        let mut app = app();
        let offset = Vec3::new(50.0, 10.0, -30.0);
        app.world_mut()
            .query_filtered::<&mut Transform, With<Player>>()
            .single_mut(app.world_mut())
            .unwrap()
            .translation = offset;
        app.world_mut()
            .query_filtered::<&mut Transform, With<PlayerCamera>>()
            .single_mut(app.world_mut())
            .unwrap()
            .translation = offset;
        app.update();

        let pivot = pivot_transform(&mut app);
        assert_eq!(pivot.translation, Vec3::ZERO);
        assert_eq!(pivot.rotation, Quat::IDENTITY);
    }

    #[test]
    fn camera_rotation_lags_and_rubber_bands_back() {
        let mut app = app();
        app.world_mut()
            .query_filtered::<&mut LookAngles, With<Player>>()
            .single_mut(app.world_mut())
            .unwrap()
            .yaw = 0.3;
        app.update();

        let (initial_yaw, pitch, roll) = pivot_transform(&mut app).rotation.to_euler(EulerRot::YXZ);
        assert!(initial_yaw < -0.1, "expected lag < 0, got {initial_yaw}");
        assert!(pitch.abs() < 1e-5 && roll.abs() < 1e-5);

        let mut max_yaw = initial_yaw;
        for _ in 0..120 {
            app.update();
            let (yaw, _, _) = pivot_transform(&mut app).rotation.to_euler(EulerRot::YXZ);
            max_yaw = max_yaw.max(yaw);
        }
        assert!(
            max_yaw > 0.01,
            "expected rubber-band overshoot, got {max_yaw}"
        );
        assert!(
            pivot_transform(&mut app)
                .rotation
                .angle_between(Quat::IDENTITY)
                < 1e-3
        );
    }

    #[test]
    fn damage_splits_fill_and_ghost_track_and_shifts_color() {
        let mut app = app();
        let (full_fill, full_vis, fill_handle) = segment_state(&mut app, Segment::Fill);
        let full_length = full_fill.scale.x;
        assert_ne!(full_vis, Visibility::Hidden);
        let (_, full_track_vis, _) = segment_state(&mut app, Segment::Track);
        assert_eq!(full_track_vis, Visibility::Hidden);
        let full_red = app
            .world()
            .resource::<Assets<StandardMaterial>>()
            .get(&fill_handle)
            .unwrap()
            .base_color
            .to_srgba()
            .red;

        app.world_mut()
            .query_filtered::<&mut Health, With<Player>>()
            .single_mut(app.world_mut())
            .unwrap()
            .current = 40.0;
        app.update();

        let (fill_tf, fill_vis, _) = segment_state(&mut app, Segment::Fill);
        let (track_tf, track_vis, _) = segment_state(&mut app, Segment::Track);
        assert_ne!(fill_vis, Visibility::Hidden);
        assert_ne!(track_vis, Visibility::Hidden);
        assert!((fill_tf.scale.x + track_tf.scale.x - full_length).abs() < 1e-5);

        let fill_right = fill_tf.translation.x + 0.5 * fill_tf.scale.x;
        let track_left = track_tf.translation.x - 0.5 * track_tf.scale.x;
        assert!((fill_right - track_left).abs() < 1e-5);

        let damaged_red = app
            .world()
            .resource::<Assets<StandardMaterial>>()
            .get(&fill_handle)
            .unwrap()
            .base_color
            .to_srgba()
            .red;
        assert!(damaged_red > full_red);
    }

    #[test]
    fn respawning_snaps_bar_without_whip() {
        let mut app = app();
        app.world_mut()
            .query_filtered::<&mut LookAngles, With<Player>>()
            .single_mut(app.world_mut())
            .unwrap()
            .yaw = 1.0;
        app.update();
        assert!(
            pivot_transform(&mut app)
                .rotation
                .angle_between(Quat::IDENTITY)
                > 0.1
        );

        app.world_mut()
            .resource_mut::<NextState<LifeState>>()
            .set(LifeState::Respawning);
        app.world_mut()
            .query_filtered::<&mut LookAngles, With<Player>>()
            .single_mut(app.world_mut())
            .unwrap()
            .yaw = 0.0;
        app.update();
        assert_eq!(pivot_transform(&mut app).rotation, Quat::IDENTITY);
    }
}
