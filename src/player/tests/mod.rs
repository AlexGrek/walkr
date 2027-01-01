//! Runs the real player against real physics, without a window.

mod city;

use std::time::Duration;

use avian3d::prelude::*;
use bevy::{prelude::*, time::TimeUpdateStrategy};

use super::{HEIGHT, LookAngles, Player, PlayerCamera, PlayerPlugin, SPAWN_POINT};
use crate::{input::PlayerInput, world::DeathHeight};

fn app() -> App {
    let mut app = empty_app();
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(100.0, 1.0, 100.0),
        Transform::from_xyz(0.0, -0.5, 0.0),
    ));
    app.finish();
    run(&mut app, 64);
    app
}

fn empty_app() -> App {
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

/// Height of the test courses, clear of the floor of [`app`].
const COURSE_HEIGHT: f32 = 10.0;
/// Flat, a 1.35 m rise at the slope of stairs, flat. Points are (distance, height).
const RAMP: [(f32, f32); 4] = [(0.0, 0.0), (6.0, 0.0), (8.7, 1.35), (16.0, 1.35)];
const KERB: [(f32, f32); 4] = [(0.0, 0.0), (6.0, 0.0), (6.0, 0.09), (16.0, 0.09)];

/// Builds a course along -Z and puts the player on it, `start` metres from its beginning.
fn course(profile: &[(f32, f32)], start: f32) -> App {
    let mut app = app();
    let vertices = profile
        .iter()
        .flat_map(|&(along, height)| [-5.0, 5.0].map(|x| Vec3::new(x, height, -along)))
        .collect();
    let triangles = (0..profile.len() as u32 - 1)
        .map(|segment| segment * 2)
        .flat_map(|i| [[i, i + 1, i + 2], [i + 1, i + 3, i + 2]])
        .collect();
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::trimesh_with_config(vertices, triangles, TrimeshFlags::FIX_INTERNAL_EDGES),
        Transform::from_xyz(0.0, COURSE_HEIGHT, 0.0),
    ));
    let feet = COURSE_HEIGHT + surface(profile, start) + 0.1;
    let mut player = app
        .world_mut()
        .query_filtered::<&mut Transform, With<Player>>();
    player.single_mut(app.world_mut()).unwrap().translation =
        Vec3::new(0.0, feet + HEIGHT / 2.0, -start);
    run(&mut app, 64);
    app
}

fn surface(profile: &[(f32, f32)], along: f32) -> f32 {
    let end = profile.iter().position(|point| point.0 > along).unwrap();
    let (from, to) = (profile[end - 1], profile[end]);
    from.1 + (to.1 - from.1) * (along - from.0) / (to.0 - from.0)
}

fn walk(app: &mut App, forward: f32) {
    app.world_mut().resource_mut::<PlayerInput>().movement = Vec2::new(0.0, forward);
}

/// Height of the feet over the surface right below the capsule centre.
fn clearance(app: &mut App, profile: &[(f32, f32)]) -> f32 {
    let position = position(app);
    position.y - HEIGHT / 2.0 - COURSE_HEIGHT - surface(profile, -position.z)
}

/// Walks a course at full speed until `end`, returning the slowest and fastest horizontal speed
/// in m/s and the highest clearance of the feet.
fn cross(app: &mut App, profile: &[(f32, f32)], forward: f32, end: f32) -> (f32, f32, f32) {
    walk(app, forward);
    run(app, 16);
    let (mut slowest, mut fastest, mut highest) = (f32::MAX, 0.0_f32, 0.0_f32);
    let mut last = position(app);
    for _ in 0..150 {
        app.update();
        let now = position(app);
        let speed = (now.z - last.z).abs() * 64.0;
        slowest = slowest.min(speed);
        fastest = fastest.max(speed);
        highest = highest.max(clearance(app, profile));
        last = now;
        if (-now.z - end) * forward >= 0.0 {
            return (slowest, fastest, highest);
        }
    }
    panic!("stuck at {last}");
}

#[test]
fn glides_over_stairs_both_ways() {
    for (start, forward, end) in [(2.0, 1.0, 14.0), (14.0, -1.0, 2.0)] {
        let mut app = course(&RAMP, start);
        let (slowest, fastest, highest) = cross(&mut app, &RAMP, forward, end);
        // Entering the slope costs some speed for a tick.
        assert!(slowest > 5.0 && fastest < 6.5, "{slowest}..{fastest}");
        // A capsule resting on this slope already has its lowest point 0.047 m above it.
        assert!(highest < 0.08, "{highest}");
    }
}

#[test]
fn crosses_kerbs_both_ways() {
    for (start, forward, end) in [(2.0, 1.0, 14.0), (14.0, -1.0, 2.0)] {
        let mut app = course(&KERB, start);
        let (slowest, _, highest) = cross(&mut app, &KERB, forward, end);
        assert!(slowest > 5.0, "{slowest}");
        // Measured from the lower side, the kerb itself counts as clearance.
        assert!(highest < 0.09 + 0.04, "{highest}");
    }
}

#[test]
fn stands_still_on_stairs() {
    let mut app = course(&RAMP, 7.5);
    let start = position(&mut app);
    run(&mut app, 128);
    assert!(position(&mut app).distance(start) < 0.01);
    assert!(clearance(&mut app, &RAMP) < 0.06);
}

#[test]
fn jumps_while_walking_on_stairs() {
    for (start, forward) in [(5.0, 1.0), (8.0, -1.0)] {
        let mut app = course(&RAMP, start);
        walk(&mut app, forward);
        run(&mut app, 16);
        let ground = position(&mut app).y;
        press_jump(&mut app);
        let mut apex = ground;
        for _ in 0..40 {
            app.update();
            apex = apex.max(position(&mut app).y);
        }
        assert!((1.3..1.7).contains(&(apex - ground)), "{}", apex - ground);
    }
}

#[test]
fn walking_off_a_ledge_is_a_plain_fall() {
    let ledge = [(0.0, 3.0), (6.0, 3.0), (6.0, 0.0), (16.0, 0.0)];
    let mut app = course(&ledge, 4.0);
    walk(&mut app, 1.0);
    while -position(&mut app).z < 7.0 {
        app.update();
    }
    // One metre past the edge, at 6 m/s, gravity has pulled for less than 1/6 s.
    let mut velocity = app
        .world_mut()
        .query_filtered::<&LinearVelocity, With<Player>>();
    let fall = velocity.single(app.world()).unwrap().y;
    assert!((-1.7..-1.0).contains(&fall), "{fall}");
}

#[test]
fn lands_safely_after_hitting_a_ceiling() {
    let mut app = app();
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(10.0, 0.45, 10.0),
        Transform::from_xyz(0.0, 2.7 + 0.225, 0.0),
    ));
    run(&mut app, 2);
    let ground = position(&mut app);
    press_jump(&mut app);
    let mut ticks_in_air = 1;
    let mut apex = ground.y;
    loop {
        app.update();
        ticks_in_air += 1;
        let now = position(&mut app).y;
        apex = apex.max(now);
        if now < ground.y + 0.03 {
            break;
        }
        assert!(ticks_in_air < 64, "stuck at {now}");
    }
    // 0.9 m of headroom: bounced straight back instead of hanging under the slab.
    assert!((0.85..0.93).contains(&(apex - ground.y)), "{apex}");
    assert!((30..50).contains(&ticks_in_air), "{ticks_in_air}");
    run(&mut app, 32);
    assert!(position(&mut app).distance(ground) < 0.03);
}

#[test]
fn falling_to_death_respawns() {
    let mut app = app();
    app.insert_resource(DeathHeight(-20.0));
    // Several frames per tick, so that interpolation between ticks would show.
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(5)));
    let fall_x = 200.0;
    let mut player = app
        .world_mut()
        .query_filtered::<(&mut Transform, &mut LookAngles), With<Player>>();
    let (mut transform, mut angles) = player.single_mut(app.world_mut()).unwrap();
    transform.translation = Vec3::new(fall_x, -3.0, 0.0);
    *angles = LookAngles {
        yaw: 1.0,
        pitch: 0.5,
    };
    walk(&mut app, 1.0);

    let mut frames = 0;
    while position(&mut app).x > fall_x - 50.0 {
        app.update();
        frames += 1;
        assert!(frames < 1000, "never died");
    }
    let drawn = position(&mut app);
    assert!(drawn.distance(SPAWN_POINT) < 0.01, "{drawn}");
    let (velocity, gravity, angles) = app
        .world_mut()
        .query_filtered::<(&LinearVelocity, &GravityScale, &LookAngles), With<Player>>()
        .single(app.world())
        .unwrap();
    // At most one tick of gravity and of steering in the air.
    assert!(velocity.length() < 0.3, "{velocity:?}");
    assert_eq!((gravity.0, angles.yaw, angles.pitch), (1.0, 0.0, 0.0));
    let camera = app
        .world_mut()
        .query_filtered::<&Transform, With<PlayerCamera>>()
        .single(app.world())
        .unwrap();
    assert_eq!(camera.rotation, Quat::IDENTITY);

    walk(&mut app, 0.0);
    run(&mut app, 200);
    let standing = position(&mut app);
    assert!((standing.y - HEIGHT / 2.0).abs() < 0.03, "{standing}");
    walk(&mut app, 1.0);
    run(&mut app, 200);
    let walked = position(&mut app);
    assert!(walked.z < -5.0, "{walked}");
    assert!((walked.y - HEIGHT / 2.0).abs() < 0.03, "{walked}");
}
