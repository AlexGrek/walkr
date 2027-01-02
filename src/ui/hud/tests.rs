use std::{f32::consts::TAU, time::Duration};

use bevy::{prelude::*, state::app::StatesPlugin, time::TimeUpdateStrategy, window::PrimaryWindow};

use crate::{
    enemies::Mood,
    player::{Energy, Health, LifeState, LookAngles, Player, PlayerCamera},
    ui::pause::PauseState,
    world::map::TILE_SIZE,
};

use super::{
    HudPlugin,
    lag::HudPivot,
    panel::{Bar, DEPTH, HudPanel, Part, Segment, fill_color},
    threat::ThreatArrow,
};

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
    .init_state::<PauseState>()
    .add_plugins(HudPlugin)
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
        Energy::default(),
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

fn threat_arrow(app: &mut App) -> (Visibility, UiTransform) {
    let (visibility, transform) = app
        .world_mut()
        .query_filtered::<(&Visibility, &UiTransform), With<ThreatArrow>>()
        .single(app.world())
        .unwrap();
    (*visibility, *transform)
}

#[test]
fn threat_arrow_gets_more_opaque_with_distance() {
    let mut app = app();
    let enemy = app
        .world_mut()
        .spawn((Mood::Excited, Transform::default()))
        .id();
    let mut arrow = app
        .world_mut()
        .query_filtered::<&Children, With<ThreatArrow>>();
    let range = 5.0 * TILE_SIZE;
    for (distance, expected_alpha) in [(0.0, 0.30), (range / 2.0, 0.49), (range, 0.68)] {
        app.world_mut()
            .get_mut::<Transform>(enemy)
            .unwrap()
            .translation
            .z = distance;
        app.update();
        let arms = arrow.single(app.world()).unwrap();
        assert_eq!(arms.len(), 2);
        for arm in arms.iter() {
            let alpha = app.world().get::<BackgroundColor>(arm).unwrap().0.alpha();
            assert!((alpha - expected_alpha).abs() < 1e-5);
        }
    }
}

#[test]
fn arrow_points_to_nearest_red_enemy_within_five_tiles() {
    let mut app = app();
    let range = 5.0 * TILE_SIZE;
    app.world_mut()
        .spawn((Mood::Alert, Transform::from_xyz(0.0, 0.0, 1.0)));
    app.world_mut()
        .spawn((Mood::Excited, Transform::from_xyz(0.0, 0.0, -range - 0.01)));
    app.update();
    assert_eq!(threat_arrow(&mut app).0, Visibility::Hidden);

    app.world_mut()
        .spawn((Mood::Excited, Transform::from_xyz(-range, 0.0, 0.0)));
    app.update();
    let (visibility, left) = threat_arrow(&mut app);
    assert_eq!(visibility, Visibility::Inherited);
    assert!((left.rotation * Vec2::NEG_Y).abs_diff_eq(Vec2::NEG_X, 1e-5));

    app.world_mut()
        .spawn((Mood::Excited, Transform::from_xyz(0.0, 0.0, 2.0)));
    app.update();
    let (_, behind) = threat_arrow(&mut app);
    assert!((behind.rotation * Vec2::NEG_Y).abs_diff_eq(Vec2::Y, 1e-5));

    app.world_mut()
        .query_filtered::<&mut LookAngles, With<Player>>()
        .single_mut(app.world_mut())
        .unwrap()
        .yaw = std::f32::consts::PI;
    app.update();
    let (_, ahead) = threat_arrow(&mut app);
    assert!((ahead.rotation * Vec2::NEG_Y).abs_diff_eq(Vec2::NEG_Y, 1e-5));

    app.world_mut()
        .resource_mut::<NextState<PauseState>>()
        .set(PauseState::Paused);
    app.update();
    assert_eq!(threat_arrow(&mut app).0, Visibility::Hidden);
}

fn segment_state(
    app: &mut App,
    bar: Bar,
    part: Part,
) -> (Transform, Visibility, Handle<StandardMaterial>) {
    app.world_mut()
        .query::<(
            &Segment,
            &Transform,
            &Visibility,
            &MeshMaterial3d<StandardMaterial>,
        )>()
        .iter(app.world())
        .find(|(segment, ..)| segment.bar == bar && segment.part == part)
        .map(|(_, tf, vis, mat)| (*tf, *vis, mat.0.clone()))
        .unwrap()
}

#[test]
fn places_both_strips_on_the_same_tilted_panel() {
    let mut app = app();
    let (panel, transform) = app
        .world_mut()
        .query_filtered::<(Entity, &Transform), With<HudPanel>>()
        .single(app.world())
        .unwrap();
    assert!(transform.translation.x < 0.0);
    assert!(transform.translation.y > 0.0);
    assert_eq!(transform.translation.z, -DEPTH);
    assert_ne!(transform.rotation, Quat::IDENTITY);

    let mut query = app.world_mut().query_filtered::<&ChildOf, With<Segment>>();
    assert_eq!(query.iter(app.world()).count(), 4);
    for parent in query.iter(app.world()) {
        assert_eq!(parent.parent(), panel);
    }

    let (health, _, _) = segment_state(&mut app, Bar::Health, Part::Fill);
    let (energy, _, _) = segment_state(&mut app, Bar::Energy, Part::Fill);
    let pixel_size = 2.0 * DEPTH * 37.5_f32.to_radians().tan() / 720.0;
    assert!((health.scale.y - 4.0 * pixel_size).abs() < 1e-5);
    assert!((energy.scale.y - 1.5 * pixel_size).abs() < 1e-5);
    assert_eq!(energy.scale.x, health.scale.x);
    assert_eq!(energy.translation.x, health.translation.x);
    assert_eq!(energy.translation.z, health.translation.z);
    assert!(energy.translation.y + energy.scale.y / 2.0 < -health.scale.y / 2.0);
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
fn fast_camera_turn_lags_and_settles_without_overshoot() {
    let mut app = app();
    app.world_mut()
        .query_filtered::<&mut LookAngles, With<Player>>()
        .single_mut(app.world_mut())
        .unwrap()
        .yaw = 0.3;
    app.update();

    let (initial_yaw, pitch, roll) = pivot_transform(&mut app).rotation.to_euler(EulerRot::YXZ);
    assert!(
        initial_yaw.to_degrees() < -2.0,
        "expected visible lag, got {initial_yaw} rad"
    );
    assert!(pitch.abs() < 1e-5 && roll.abs() < 1e-5);

    let mut previous_yaw = initial_yaw;
    for _ in 0..32 {
        app.update();
        let (yaw, _, _) = pivot_transform(&mut app).rotation.to_euler(EulerRot::YXZ);
        assert!(
            yaw >= previous_yaw && yaw <= 0.0,
            "lag moved from {previous_yaw} to {yaw} rad"
        );
        previous_yaw = yaw;
    }
    assert!(previous_yaw.abs().to_degrees() < 0.01);
}

#[test]
fn slow_and_moderate_camera_turns_keep_panel_nearly_still() {
    for speed in [45.0_f32, 180.0] {
        let mut app = app();
        for frame in 1..=140 {
            app.world_mut()
                .query_filtered::<&mut LookAngles, With<Player>>()
                .single_mut(app.world_mut())
                .unwrap()
                .yaw = (speed.to_radians() * frame as f32 / 64.0) % TAU;
            app.update();
            let (yaw, _, _) = pivot_transform(&mut app).rotation.to_euler(EulerRot::YXZ);
            assert!(
                yaw.abs().to_degrees() < 0.25,
                "panel moved {yaw} rad at {speed}°/s"
            );
        }
    }
}

#[test]
fn damage_splits_fill_and_ghost_track_and_shifts_color() {
    let mut app = app();
    let (full_fill, full_vis, fill_handle) = segment_state(&mut app, Bar::Health, Part::Fill);
    let full_length = full_fill.scale.x;
    assert_ne!(full_vis, Visibility::Hidden);
    let (_, full_track_vis, _) = segment_state(&mut app, Bar::Health, Part::Track);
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

    let (fill_tf, fill_vis, _) = segment_state(&mut app, Bar::Health, Part::Fill);
    let (track_tf, track_vis, _) = segment_state(&mut app, Bar::Health, Part::Track);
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

    let (energy, energy_vis, energy_material) = segment_state(&mut app, Bar::Energy, Part::Fill);
    let (_, energy_track_vis, _) = segment_state(&mut app, Bar::Energy, Part::Track);
    assert_eq!(energy.scale.x, full_length);
    assert_eq!(energy_vis, Visibility::Inherited);
    assert_eq!(energy_track_vis, Visibility::Hidden);
    assert_eq!(
        app.world()
            .resource::<Assets<StandardMaterial>>()
            .get(&energy_material)
            .unwrap()
            .base_color,
        fill_color(Bar::Energy, 1.0)
    );

    app.world_mut()
        .query_filtered::<&mut Energy, With<Player>>()
        .single_mut(app.world_mut())
        .unwrap()
        .current = 25.0;
    app.update();

    let (fill, fill_vis, material) = segment_state(&mut app, Bar::Energy, Part::Fill);
    let (track, track_vis, _) = segment_state(&mut app, Bar::Energy, Part::Track);
    assert_eq!(fill_vis, Visibility::Inherited);
    assert_eq!(track_vis, Visibility::Inherited);
    assert!((fill.scale.x - 0.25 * full_length).abs() < 1e-5);
    assert!((track.scale.x - 0.75 * full_length).abs() < 1e-5);
    assert_eq!(
        app.world()
            .resource::<Assets<StandardMaterial>>()
            .get(&material)
            .unwrap()
            .base_color,
        fill_color(Bar::Energy, 0.25)
    );
}

#[test]
fn energy_fill_shifts_from_white_through_yellow_to_orange() {
    let full = fill_color(Bar::Energy, 1.0).to_srgba();
    let low = fill_color(Bar::Energy, 0.25).to_srgba();
    let nearly_empty = fill_color(Bar::Energy, 0.01).to_srgba();
    assert_eq!((full.red, full.green, full.blue), (1.0, 1.0, 1.0));
    assert!(low.red > 0.9 && low.green > 0.8 && low.blue < 0.2);
    assert!(nearly_empty.red > 0.9 && (0.25..0.5).contains(&nearly_empty.green));
    assert!(nearly_empty.blue < 0.1);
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
            .to_degrees()
            > 2.0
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
