//! Runs the real player against real physics, without a window.

mod carry;
mod city;
mod grab;
mod walls;

use std::time::Duration;

use avian3d::prelude::*;
use bevy::{prelude::*, time::TimeUpdateStrategy};

use super::{
    Carry, Crouch, Energy, Grab, HEIGHT, Health, LifeState, LookAngles, Player, PlayerCamera,
    PlayerPlugin, SPAWN_POINT, Slide, Stats,
};
use crate::{
    core::settings::{Difficulty, Settings},
    input::PlayerInput,
    world::DeathHeight,
};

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
        bevy::state::app::StatesPlugin,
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
    assert!(rising > ground + 0.5, "{rising}");

    // A second press in the air must not add height: the apex is v²/2g, about 0.74 m.
    press_jump(&mut app);
    let mut apex = rising;
    for _ in 0..64 {
        app.update();
        apex = apex.max(position(&mut app).y);
    }
    assert!((0.65..0.8).contains(&(apex - ground)), "{}", apex - ground);
    assert!((position(&mut app).y - ground).abs() < 0.03);
}

fn press_crouch(app: &mut App) {
    app.world_mut().resource_mut::<PlayerInput>().crouch = true;
    app.update();
    app.world_mut().resource_mut::<PlayerInput>().crouch = false;
}

#[test]
fn crouches_walks_slower_and_stands_up() {
    let mut app = app();
    press_crouch(&mut app);
    run(&mut app, 32);
    let crouched = position(&mut app);
    // The feet stay on the floor.
    assert!((crouched.y - 0.6 * HEIGHT / 2.0).abs() < 0.03, "{crouched}");

    walk(&mut app, 1.0);
    run(&mut app, 64);
    let walked = crouched.distance(position(&mut app));
    // A third of 6 m/s, for a second.
    assert!((1.7..2.1).contains(&walked), "{walked}");

    walk(&mut app, 0.0);
    press_crouch(&mut app);
    run(&mut app, 32);
    let standing = position(&mut app).y;
    assert!((standing - HEIGHT / 2.0).abs() < 0.03, "{standing}");
}

fn horizontal_speed(app: &mut App) -> f32 {
    let mut query = app
        .world_mut()
        .query_filtered::<&LinearVelocity, With<Player>>();
    query.single(app.world()).unwrap().xz().length()
}

#[test]
fn inertia_grows_from_crouching_to_sprinting() {
    /// Top speed, and metres covered after letting go of the controls.
    fn glide(crouch: bool, sprint: bool) -> (f32, f32) {
        let mut app = app();
        if crouch {
            press_crouch(&mut app);
        }
        app.world_mut().resource_mut::<PlayerInput>().sprint = sprint;
        walk(&mut app, 1.0);
        run(&mut app, 64);
        let speed = horizontal_speed(&mut app);
        let released = position(&mut app);
        app.world_mut().resource_mut::<PlayerInput>().sprint = false;
        walk(&mut app, 0.0);
        run(&mut app, 64);
        assert!(horizontal_speed(&mut app) < 0.01);
        (speed, released.distance(position(&mut app)))
    }

    let (speed, distance) = glide(true, false);
    assert!(
        (speed - 2.0).abs() < 0.1 && distance < 0.1,
        "{speed} {distance}"
    );
    let (speed, distance) = glide(false, false);
    assert!((speed - 6.0).abs() < 0.1, "{speed}");
    assert!((0.2..0.4).contains(&distance), "{distance}");
    let (speed, distance) = glide(false, true);
    assert!((speed - 10.0).abs() < 0.1, "{speed}");
    assert!((1.0..1.6).contains(&distance), "{distance}");
}

#[test]
fn sprints_only_forwards() {
    let mut app = app();
    app.world_mut().resource_mut::<PlayerInput>().sprint = true;
    walk(&mut app, -1.0);
    run(&mut app, 64);
    assert!(horizontal_speed(&mut app) < 6.1);
}

#[test]
fn sprinting_spends_energy_at_a_fixed_rate() {
    let mut app = app();
    let mut energy = app.world_mut().query_filtered::<&Energy, With<Player>>();
    let fraction = |app: &App, energy: &mut QueryState<&Energy, With<Player>>| {
        energy.single(app.world()).unwrap().fraction()
    };
    assert_eq!(fraction(&app, &mut energy), 1.0);

    app.world_mut().resource_mut::<PlayerInput>().sprint = true;
    walk(&mut app, -1.0);
    run(&mut app, 16);
    assert_eq!(fraction(&app, &mut energy), 1.0);

    walk(&mut app, 1.0);
    run(&mut app, 64);
    let after_sprint = fraction(&app, &mut energy);
    assert!((after_sprint - 0.9).abs() < 1e-5);

    app.world_mut().resource_mut::<PlayerInput>().sprint = false;
    run(&mut app, 16);
    assert_eq!(fraction(&app, &mut energy), after_sprint);
}

#[test]
fn sprinting_stands_up_and_crouching_ends_it() {
    let mut app = app();
    press_crouch(&mut app);
    run(&mut app, 32);
    app.world_mut().resource_mut::<PlayerInput>().sprint = true;
    walk(&mut app, 1.0);
    run(&mut app, 64);
    assert!((position(&mut app).y - HEIGHT / 2.0).abs() < 0.03);
    assert!(horizontal_speed(&mut app) > 9.9);

    // Still holding sprint. The slide comes first.
    press_crouch(&mut app);
    run(&mut app, 96);
    assert!((position(&mut app).y - 0.6 * HEIGHT / 2.0).abs() < 0.03);
    assert!(horizontal_speed(&mut app) < 2.1);
}

fn body(app: &mut App) -> (bool, f32) {
    let mut query = app.world_mut().query::<(&Slide, &Crouch)>();
    let (slide, crouch) = query.single(app.world()).unwrap();
    (slide.active, crouch.height())
}

/// Sprints forward for `ticks`, then crouches.
fn sprint_and_crouch(app: &mut App, ticks: usize) {
    app.world_mut().resource_mut::<PlayerInput>().sprint = true;
    walk(app, 1.0);
    run(app, ticks);
    // A stick's sprint ends with the crouch press.
    app.world_mut().resource_mut::<PlayerInput>().sprint = false;
    press_crouch(app);
}

const SLIDE_HEIGHT: f32 = 0.45 * HEIGHT;
const CROUCH_HEIGHT: f32 = 0.6 * HEIGHT;

#[test]
fn slides_from_full_sprint_into_a_crouch() {
    let mut app = app();
    sprint_and_crouch(&mut app, 64);
    let start = position(&mut app);
    assert!(body(&mut app).0);
    // Steering does nothing.
    app.world_mut().resource_mut::<PlayerInput>().movement = Vec2::X;
    run(&mut app, 40);
    assert_eq!(body(&mut app), (true, SLIDE_HEIGHT));
    let low = position(&mut app);
    assert!((low.y - SLIDE_HEIGHT / 2.0).abs() < 0.03, "{low}");
    assert!((low.x - start.x).abs() < 0.01, "{low}");

    walk(&mut app, 0.0);
    run(&mut app, 60);
    assert_eq!(body(&mut app), (false, CROUCH_HEIGHT));
    let slid = start.z - position(&mut app).z;
    assert!((5.0..7.0).contains(&slid), "{slid}");
    assert!(horizontal_speed(&mut app) < 0.01);
}

#[test]
fn crouching_early_in_a_sprint_does_not_slide() {
    let mut app = app();
    sprint_and_crouch(&mut app, 9);
    let speed = horizontal_speed(&mut app);
    assert!((6.0..7.5).contains(&speed), "{speed}");
    for _ in 0..64 {
        assert!(!body(&mut app).0);
        app.update();
    }
    assert_eq!(body(&mut app).1, CROUCH_HEIGHT);
}

#[test]
fn slides_before_full_sprint_speed() {
    let mut app = app();
    sprint_and_crouch(&mut app, 11);
    let speed = horizontal_speed(&mut app);
    assert!((7.5..9.0).contains(&speed), "{speed}");
    assert!(body(&mut app).0);
}

#[test]
fn jumping_stands_up_from_a_crouch_and_a_slide() {
    for sliding in [false, true] {
        let mut app = app();
        if sliding {
            sprint_and_crouch(&mut app, 64);
        } else {
            press_crouch(&mut app);
        }
        run(&mut app, 24);
        assert_eq!(body(&mut app).0, sliding);
        let feet = |app: &mut App| position(app).y - body(app).1 / 2.0;
        let ground = feet(&mut app);

        press_jump(&mut app);
        let mut apex = ground;
        for _ in 0..32 {
            app.update();
            apex = apex.max(feet(&mut app));
        }
        assert_eq!(body(&mut app), (false, HEIGHT));
        // As high as a standing jump.
        assert!((0.65..0.8).contains(&(apex - ground)), "{}", apex - ground);
        run(&mut app, 32);
        assert!((feet(&mut app) - ground).abs() < 0.03);
    }
}

#[test]
fn crouching_again_stands_up_from_a_slide() {
    let mut app = app();
    sprint_and_crouch(&mut app, 64);
    run(&mut app, 20);
    press_crouch(&mut app);
    run(&mut app, 32);
    assert_eq!(body(&mut app), (false, HEIGHT));
}

#[test]
fn stays_low_after_sliding_under_a_low_ceiling() {
    let mut app = app();
    sprint_and_crouch(&mut app, 64);
    run(&mut app, 30);
    let center = position(&mut app);
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(10.0, 0.5, 20.0),
        Transform::from_xyz(0.0, 0.9 + 0.25, center.z),
    ));
    run(&mut app, 96);
    let (sliding, height) = body(&mut app);
    assert!(!sliding && height < 0.9, "{height}");
    // Crawls out and rises to the crouch.
    run(&mut app, 64 * 8);
    assert_eq!(body(&mut app), (false, CROUCH_HEIGHT));
}

#[test]
fn slide_keeps_its_speed_over_a_ledge() {
    let ledge = [(0.0, 3.0), (16.0, 3.0), (16.0, 0.0), (30.0, 0.0)];
    let mut app = course(&ledge, 2.0);
    app.world_mut().resource_mut::<PlayerInput>().sprint = true;
    walk(&mut app, 1.0);
    while -position(&mut app).z < 14.0 {
        app.update();
    }
    press_crouch(&mut app);
    while -position(&mut app).z < 17.0 {
        app.update();
    }
    let speed = horizontal_speed(&mut app);
    run(&mut app, 10);
    assert!(body(&mut app).0);
    assert!((horizontal_speed(&mut app) - speed).abs() < 0.01 && speed > 7.0);
}

#[test]
fn low_ceiling_blocks_standing_up() {
    fn crouch(app: &mut App) -> (bool, f32) {
        let mut query = app.world_mut().query::<&Crouch>();
        let crouch = query.single(app.world()).unwrap();
        (crouch.active, crouch.height())
    }

    let mut app = app();
    press_crouch(&mut app);
    run(&mut app, 32);
    let ceiling = 1.4;
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(10.0, 0.5, 10.0),
        Transform::from_xyz(0.0, ceiling + 0.25, 0.0),
    ));
    run(&mut app, 2);

    press_crouch(&mut app);
    let mut tallest = 0.0_f32;
    for _ in 0..40 {
        app.update();
        tallest = tallest.max(crouch(&mut app).1);
    }
    // The attempt shows, but stops at the ceiling.
    assert!((1.2..=ceiling).contains(&tallest), "{tallest}");
    let (active, height) = crouch(&mut app);
    assert!(active && height == 0.6 * HEIGHT, "{active} {height}");
    assert!((position(&mut app).y - height / 2.0).abs() < 0.03);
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
fn sprints_over_stairs_and_kerbs() {
    for profile in [&RAMP, &KERB] {
        for (start, forward, end) in [(2.0, 1.0, 14.0), (14.0, -1.0, 2.0)] {
            let mut app = course(profile, start);
            // Looking back instead of walking back: sprinting only works forwards.
            if forward < 0.0 {
                let mut angles = app.world_mut().query::<&mut LookAngles>();
                angles.single_mut(app.world_mut()).unwrap().yaw = std::f32::consts::PI;
            }
            app.world_mut().resource_mut::<PlayerInput>().sprint = true;
            walk(&mut app, 1.0);
            run(&mut app, 16);
            let (mut slowest, mut highest) = (f32::MAX, 0.0_f32);
            while (-position(&mut app).z - end) * forward < 0.0 {
                app.update();
                slowest = slowest.min(horizontal_speed(&mut app));
                highest = highest.max(clearance(&mut app, profile));
            }
            assert!(slowest > 6.0, "{slowest}");
            assert!(highest < 0.15, "{highest}");
        }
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
        let mut velocity = app
            .world_mut()
            .query_filtered::<&LinearVelocity, With<Player>>();
        let rise = velocity.single(app.world()).unwrap().y;
        // The full 3.8 m/s less a tick of gravity; the slope alone gives 3 m/s up or down.
        assert!((3.5..3.81).contains(&rise), "{rise}");
        if forward > 0.0 {
            // Going uphill, the stairs catch up with the player after about 0.16 s.
            continue;
        }
        let mut apex = ground;
        for _ in 0..20 {
            app.update();
            apex = apex.max(position(&mut app).y);
        }
        // Still rising: 3.8 m/s for 20 ticks under gravity is about 0.71 m.
        assert!((0.65..0.78).contains(&(apex - ground)), "{}", apex - ground);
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
        Transform::from_xyz(0.0, 2.4 + 0.225, 0.0),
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
    // 0.6 m of headroom: bounced straight back instead of hanging under the slab.
    assert!((0.55..0.63).contains(&(apex - ground.y)), "{apex}");
    assert!((25..45).contains(&ticks_in_air), "{ticks_in_air}");
    run(&mut app, 32);
    assert!(position(&mut app).distance(ground) < 0.03);
}

fn life(app: &App) -> LifeState {
    *app.world().resource::<State<LifeState>>().get()
}

fn health(app: &mut App) -> f32 {
    let mut query = app.world_mut().query_filtered::<&Health, With<Player>>();
    query.single(app.world()).unwrap().current
}

fn gravity(app: &mut App) -> f32 {
    let mut query = app
        .world_mut()
        .query_filtered::<&GravityScale, With<Player>>();
    query.single(app.world()).unwrap().0
}

/// Drops the player from `height` metres of foot clearance onto the floor and waits for landing.
fn drop_from(height: f32) -> App {
    drop_in(app(), height)
}

fn drop_in(mut app: App, height: f32) -> App {
    let mut player = app
        .world_mut()
        .query_filtered::<&mut Transform, With<Player>>();
    player.single_mut(app.world_mut()).unwrap().translation =
        Vec3::new(0.0, height + HEIGHT / 2.0, 0.0);
    run(&mut app, 2);
    assert_eq!(gravity(&mut app), 1.0);
    let mut ticks = 0;
    while gravity(&mut app) != 0.0 {
        app.update();
        ticks += 1;
        assert!(ticks < 200, "never landed from {height} m");
    }
    // Let a pending state transition apply on the next frame.
    app.update();
    app
}

#[test]
fn one_level_fall_is_safe() {
    let mut app = drop_from(3.6);
    assert_eq!(life(&app), LifeState::Alive);
    assert_eq!(health(&mut app), Health::MAX);
}

#[test]
fn jumping_down_a_level_from_a_raised_square_is_safe() {
    // A level, half a layer and the rise of a jump.
    let mut app = drop_from(3.6 + 0.45 + 0.74);
    assert_eq!(health(&mut app), Health::MAX);
}

#[test]
fn two_level_fall_hurts_and_regenerates_after_delay() {
    let mut app = drop_from(7.2);
    assert_eq!(life(&app), LifeState::Alive);
    let hurt = health(&mut app);
    assert!((30.0..80.0).contains(&hurt), "{hurt}");
    let fraction = app
        .world_mut()
        .query_filtered::<&Health, With<Player>>()
        .single(app.world())
        .unwrap()
        .fraction();
    assert!((fraction - hurt / Health::MAX).abs() < 1e-5, "{fraction}");

    // No regeneration during the first 3.5 s after impact.
    run(&mut app, 64 * 7 / 2);
    assert_eq!(health(&mut app), hurt);

    // Taking further damage resets the 4 s regeneration delay.
    app.world_mut()
        .query_filtered::<&mut Health, With<Player>>()
        .single_mut(app.world_mut())
        .unwrap()
        .damage(10.0);
    let hurt_again = health(&mut app);
    assert!((hurt_again - (hurt - 10.0)).abs() < 1e-5, "{hurt_again}");

    run(&mut app, 64 * 7 / 2);
    assert_eq!(health(&mut app), hurt_again);

    // Past the 4 s delay, health climbs at 20 HP/s and caps at MAX.
    run(&mut app, 64);
    let recovering = health(&mut app);
    assert!(
        recovering > hurt_again && recovering < Health::MAX,
        "{recovering}"
    );

    run(&mut app, 64 * 4);
    assert_eq!(health(&mut app), Health::MAX);
}

#[test]
fn falls_hurt_more_on_senior_than_on_junior() {
    let [junior, senior] = [Difficulty::Junior, Difficulty::Senior].map(|difficulty| {
        let mut app = app();
        app.world_mut().resource_mut::<Settings>().difficulty = difficulty;
        health(&mut drop_in(app, 7.2))
    });
    assert!(senior < junior, "junior {junior}, senior {senior}");
}

#[test]
fn damaging_fall_dizzies_and_slows_and_recovers_over_two_seconds() {
    let mut app = drop_from(7.2);
    let state = |app: &mut App| {
        let h = app
            .world_mut()
            .query_filtered::<&Health, With<Player>>()
            .single(app.world())
            .unwrap();
        (h.dizziness(), h.speed_factor())
    };
    let (dizzy, factor) = state(&mut app);
    assert!(dizzy > 0.5 && factor < 0.9, "{dizzy} {factor}");
    run(&mut app, 64);
    let (half, mid) = state(&mut app);
    assert!(
        half < dizzy * 0.6 && mid > factor && mid < 1.0,
        "{half} {mid}"
    );
    run(&mut app, 70);
    assert_eq!(state(&mut app), (0.0, 1.0));
}

#[test]
fn safe_fall_is_not_dizzy() {
    let mut app = drop_from(3.6);
    let h = app
        .world_mut()
        .query_filtered::<&Health, With<Player>>()
        .single(app.world())
        .unwrap();
    assert_eq!((h.dizziness(), h.speed_factor()), (0.0, 1.0));
}

#[test]
fn three_level_fall_kills_and_respawn_restores_health() {
    let mut app = drop_from(10.8);
    assert_eq!(life(&app), LifeState::Dead);
    assert_eq!(health(&mut app), 0.0);

    // Dead players stay dead at 0 HP even past the regeneration delay.
    run(&mut app, 64 * 6);
    assert_eq!(life(&app), LifeState::Dead);
    assert_eq!(health(&mut app), 0.0);

    app.world_mut()
        .resource_mut::<NextState<LifeState>>()
        .set(LifeState::Respawning);
    run(&mut app, 2);
    assert_eq!(life(&app), LifeState::Alive);
    assert_eq!(health(&mut app), Health::MAX);
    let respawned = position(&mut app);
    assert!(respawned.distance(SPAWN_POINT) < 0.05, "{respawned}");
}

#[test]
fn dies_from_falling_and_respawns() {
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
    press_crouch(&mut app);

    let mut frames = 0;
    while life(&app) != LifeState::Dead {
        app.update();
        frames += 1;
        assert!(frames < 1000, "never died");
    }
    assert_eq!(health(&mut app), 0.0);
    // The dead stay where they fell until someone respawns them.
    run(&mut app, 10);
    assert!(position(&mut app).distance(SPAWN_POINT) > 100.0);
    app.world_mut()
        .resource_mut::<NextState<LifeState>>()
        .set(LifeState::Respawning);
    while position(&mut app).x > fall_x - 50.0 {
        app.update();
        frames += 1;
        assert!(frames < 1000, "never respawned");
    }
    let drawn = position(&mut app);
    assert!(drawn.distance(SPAWN_POINT) < 0.01, "{drawn}");
    let (velocity, gravity, angles, crouch) = app
        .world_mut()
        .query_filtered::<(&LinearVelocity, &GravityScale, &LookAngles, &Crouch), With<Player>>()
        .single(app.world())
        .unwrap();
    assert!(!crouch.active && crouch.height() == HEIGHT, "{crouch:?}");
    // At most one tick of gravity and of steering in the air.
    assert!(velocity.length() < 0.3, "{velocity:?}");
    assert_eq!((gravity.0, angles.yaw, angles.pitch), (1.0, 0.0, 0.0));
    let camera = app
        .world_mut()
        .query_filtered::<&Transform, With<PlayerCamera>>()
        .single(app.world())
        .unwrap();
    assert_eq!(camera.rotation, Quat::IDENTITY);

    run(&mut app, 1);
    assert_eq!(life(&app), LifeState::Alive);
    assert_eq!(health(&mut app), Health::MAX);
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
