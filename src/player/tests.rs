//! Runs the real player against real physics, without a window.

use std::time::Duration;

use avian3d::prelude::*;
use bevy::{prelude::*, time::TimeUpdateStrategy};

use super::{HEIGHT, LookAngles, Player, PlayerPlugin};
use crate::input::PlayerInput;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
        bevy::scene::ScenePlugin,
        PhysicsPlugins::default(),
        PlayerPlugin,
    ))
    .init_resource::<PlayerInput>()
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 64.0,
    )));
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(100.0, 1.0, 100.0),
        Transform::from_xyz(0.0, -0.5, 0.0),
    ));
    app.finish();
    run(&mut app, 64);
    app
}

fn run(app: &mut App, ticks: usize) {
    for _ in 0..ticks {
        app.update();
    }
}

fn position(app: &mut App) -> Vec3 {
    let mut query = app.world_mut().query_filtered::<&Transform, With<Player>>();
    query.single(app.world()).unwrap().translation
}

fn press_jump(app: &mut App) {
    app.world_mut().resource_mut::<PlayerInput>().jump = true;
    app.update();
    app.world_mut().resource_mut::<PlayerInput>().jump = false;
}

#[test]
fn stands_on_floor() {
    let mut app = app();
    assert!((position(&mut app).y - HEIGHT / 2.0).abs() < 0.03);
}

#[test]
fn walks_where_it_looks_and_stops() {
    let mut app = app();
    let mut angles = app.world_mut().query::<&mut LookAngles>();
    // A quarter turn left from -Z faces -X.
    angles.single_mut(app.world_mut()).unwrap().yaw = std::f32::consts::FRAC_PI_2;
    app.world_mut().resource_mut::<PlayerInput>().movement = Vec2::Y;
    run(&mut app, 64);
    let walked = position(&mut app);
    assert!((-6.1..-5.0).contains(&walked.x), "{walked}");
    assert!(walked.z.abs() < 0.05, "{walked}");

    app.world_mut().resource_mut::<PlayerInput>().movement = Vec2::ZERO;
    run(&mut app, 16);
    let stopped = position(&mut app);
    run(&mut app, 16);
    assert!(position(&mut app).distance(stopped) < 0.01);
}

#[test]
fn jumps_once_and_lands() {
    let mut app = app();
    let ground = position(&mut app).y;
    press_jump(&mut app);
    run(&mut app, 15);
    let rising = position(&mut app).y;
    assert!(rising > ground + 0.8, "{rising}");

    // A second press in the air must not add height: the apex is v²/2g, about 1.54 m.
    press_jump(&mut app);
    let mut apex = rising;
    for _ in 0..64 {
        app.update();
        apex = apex.max(position(&mut app).y);
    }
    assert!((1.3..1.7).contains(&(apex - ground)), "{}", apex - ground);
    assert!((position(&mut app).y - ground).abs() < 0.03);
}
