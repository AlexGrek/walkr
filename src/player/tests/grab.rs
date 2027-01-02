//! Hangs the real player on the edges of real maps.

use super::*;
use crate::world::{
    collider,
    map::{Ground, HyperMap, SUBTILE_SIZE, TILE_SIZE, Tile},
};

const WALL_TOP: f32 = 3.0 * TILE_SIZE;
/// The side of the wall that faces the player.
const WALL_FACE: f32 = -2.0 * TILE_SIZE + SUBTILE_SIZE;

/// A floor of `tiles` on every side of the spawn point.
fn floor(tiles: i32) -> HyperMap {
    let mut map = HyperMap::default();
    for x in -tiles..=tiles {
        for y in -tiles..=tiles {
            map.set(IVec2::new(x, y), Tile::flat(Ground::Paving, 0));
        }
    }
    map
}

fn world(map: &HyperMap) -> App {
    let mut app = empty_app();
    app.world_mut()
        .spawn((RigidBody::Static, collider(map), Transform::default()));
    app.finish();
    run(&mut app, 32);
    app
}

/// The player stands in front of a wall, 2.7 m high and 5 tiles wide.
fn at_wall() -> App {
    let mut map = floor(10);
    for x in -2..=2 {
        let tile = Tile::flat(Ground::Paving, 0).walled(IVec2::NEG_Y);
        map.set(IVec2::new(x, -2), tile);
    }
    let mut app = world(&map);
    walk(&mut app, 1.0);
    run(&mut app, 32);
    app
}

/// Jumps and keeps pushing forward until the edge is caught.
fn hang() -> App {
    let mut app = at_wall();
    press_jump(&mut app);
    run(&mut app, 32);
    steer(&mut app, Vec2::ZERO);
    let feet = feet(&mut app).y;
    assert!((0.5..0.75).contains(&feet), "{feet}");
    app
}

fn steer(app: &mut App, movement: Vec2) {
    app.world_mut().resource_mut::<PlayerInput>().movement = movement;
}

fn feet(app: &mut App) -> Vec3 {
    position(app) - Vec3::Y * HEIGHT / 2.0
}

fn turn(app: &mut App, yaw: f32) {
    let mut angles = app.world_mut().query::<&mut LookAngles>();
    angles.single_mut(app.world_mut()).unwrap().yaw = yaw;
}

fn block(app: &mut App, size: Vec3, center: Vec3) {
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(size.x, size.y, size.z),
        Transform::from_translation(center),
    ));
    run(app, 2);
}

#[test]
fn agility_decides_which_edges_are_in_reach() {
    let highest = |agility| {
        // In steps of 0.1 m, from what anyone reaches up to what nobody does.
        (20..32).map(|i| i as f32 / 10.0).rfind(|&top| {
            let mut app = empty_app();
            app.insert_resource(Stats {
                agility,
                ..default()
            });
            app.world_mut().spawn((
                RigidBody::Static,
                collider(&floor(10)),
                Transform::default(),
            ));
            app.finish();
            run(&mut app, 32);
            block(
                &mut app,
                Vec3::new(4.0, top, 1.0),
                Vec3::new(0.0, top / 2.0, -1.5),
            );
            walk(&mut app, 1.0);
            run(&mut app, 32);
            press_jump(&mut app);
            run(&mut app, 48);
            let mut grab = app.world_mut().query::<&Grab>();
            grab.single(app.world()).unwrap().is_holding()
        })
    };
    // The jump and the reach: 0.62 + 1.94, 0.74 + 2.1 and 0.9 + 2.3 m.
    assert_eq!([1, 5, 10].map(highest), [Some(2.5), Some(2.8), Some(3.1)]);
}

#[test]
fn hangs_without_moving_or_spending_energy() {
    let mut app = hang();
    let caught = position(&mut app);
    assert!((caught.z - WALL_FACE - 0.42).abs() < 0.02, "{caught}");
    // Pushing on, even sprinting, changes nothing.
    app.world_mut().resource_mut::<PlayerInput>().sprint = true;
    walk(&mut app, 1.0);
    run(&mut app, 128);
    assert!(position(&mut app).distance(caught) < 0.01);
    let mut energy = app.world_mut().query::<&Energy>();
    assert_eq!(energy.single(app.world()).unwrap().fraction(), 1.0);
}

#[test]
fn only_a_push_forwards_grabs() {
    let mut app = at_wall();
    steer(&mut app, Vec2::ZERO);
    press_jump(&mut app);
    run(&mut app, 64);
    assert!(feet(&mut app).y < 0.03);
}

#[test]
fn jump_climbs_slowly_onto_the_wall() {
    let mut app = hang();
    press_jump(&mut app);
    run(&mut app, 63);
    // A second later, still on the way: 1.5 m/s.
    let rising = feet(&mut app).y;
    assert!((1.9..2.3).contains(&rising), "{rising}");
    run(&mut app, 64);
    let top = feet(&mut app);
    assert!((top.y - WALL_TOP).abs() < 0.03, "{top}");
    assert!((WALL_FACE - SUBTILE_SIZE..WALL_FACE).contains(&top.z));
    // Standing there like anywhere else.
    run(&mut app, 64);
    assert!(feet(&mut app).distance(top) < 0.01);
    assert_eq!(gravity(&mut app), 0.0);
}

#[test]
fn back_and_crouch_let_go() {
    for crouching in [false, true] {
        for climbing in [false, true] {
            let mut app = hang();
            if climbing {
                press_jump(&mut app);
                run(&mut app, 16);
            }
            if crouching {
                press_crouch(&mut app);
            } else {
                walk(&mut app, -1.0);
            }
            run(&mut app, 64);
            let height = body(&mut app).1;
            assert_eq!(height, if crouching { CROUCH_HEIGHT } else { HEIGHT });
            let feet = position(&mut app).y - height / 2.0;
            assert!(feet < 0.03, "{crouching} {climbing} {feet}");
        }
    }
}

#[test]
fn moves_along_the_edge_and_stops_at_its_end() {
    for side in [1.0, -1.0] {
        let mut app = hang();
        let start = position(&mut app);
        steer(&mut app, Vec2::X * side);
        run(&mut app, 64);
        let moved = (position(&mut app).x - start.x) * side;
        assert!((0.9..1.05).contains(&moved), "{moved}");

        run(&mut app, 64 * 4);
        let end = position(&mut app);
        // The wall runs from -1.8 m to 2.7 m; the outer hand, 0.2 m out, stays on it.
        let limit = if side > 0.0 { 2.7 } else { 1.8 };
        let hand = end.x * side + 0.2;
        assert!((limit - 0.15..limit).contains(&hand), "{hand}");
        assert!((end.y - start.y).abs() < 0.01 && (end.z - start.z).abs() < 0.01);
        run(&mut app, 64);
        assert!(position(&mut app).distance(end) < 0.01);
    }
}

#[test]
fn sides_follow_the_view() {
    let mut app = hang();
    // With the back to the wall, the player's right is the other way.
    turn(&mut app, std::f32::consts::PI - 0.5);
    steer(&mut app, Vec2::X);
    run(&mut app, 64);
    let moved = position(&mut app).x;
    assert!((-1.05..-0.9).contains(&moved), "{moved}");
}

#[test]
fn a_wall_that_goes_on_above_gives_no_hold() {
    let mut app = at_wall();
    block(
        &mut app,
        Vec3::new(5.0, 1.0, SUBTILE_SIZE),
        Vec3::new(0.0, WALL_TOP + 0.5, WALL_FACE - SUBTILE_SIZE / 2.0),
    );
    press_jump(&mut app);
    run(&mut app, 64);
    assert!(feet(&mut app).y < 0.03);
}

#[test]
fn a_pole_gives_no_hold() {
    let mut app = world(&floor(10));
    block(
        &mut app,
        Vec3::new(0.2, 2.5, 0.2),
        Vec3::new(0.0, 1.25, -1.0),
    );
    walk(&mut app, 1.0);
    run(&mut app, 16);
    press_jump(&mut app);
    run(&mut app, 64);
    assert!(feet(&mut app).y < 0.03);
}

#[test]
fn does_not_climb_under_a_low_ceiling() {
    let mut app = hang();
    block(
        &mut app,
        Vec3::new(10.0, 0.2, 10.0),
        Vec3::new(0.0, WALL_TOP + 1.5, 0.0),
    );
    let hanging = position(&mut app);
    press_jump(&mut app);
    run(&mut app, 128);
    assert!(position(&mut app).distance(hanging) < 0.01);
}

#[test]
fn low_edges_are_climbed_and_jumps_that_reach_are_not_stopped() {
    // A jump rises 0.74 m.
    for (height, caught) in [(0.65, false), (0.9, true), (1.3, true)] {
        let mut app = world(&floor(10));
        block(
            &mut app,
            Vec3::new(4.0, height, 2.0),
            Vec3::new(0.0, height / 2.0, -2.0),
        );
        walk(&mut app, 1.0);
        run(&mut app, 16);
        press_jump(&mut app);
        run(&mut app, 40);
        let holding = app
            .world_mut()
            .query::<&Grab>()
            .single(app.world())
            .unwrap()
            .is_holding();
        assert_eq!(holding, caught, "{height}");
        if caught {
            steer(&mut app, Vec2::ZERO);
            press_jump(&mut app);
            run(&mut app, 96);
            let top = feet(&mut app).y;
            assert!((top - height).abs() < 0.03, "{top} {height}");
        }
    }
}

/// Drops the player past the rim of a platform, looking at it, and pushes forward once the rim
/// is above the feet.
fn fall_past_a_rim(height: f32) -> App {
    let mut app = world(&floor(2));
    let rim = 3.0 * TILE_SIZE;
    let mut player = app
        .world_mut()
        .query_filtered::<&mut Transform, With<Player>>();
    player.single_mut(app.world_mut()).unwrap().translation =
        Vec3::new(0.0, height + HEIGHT / 2.0, rim + 0.5);
    while feet(&mut app).y > -0.5 {
        app.update();
    }
    walk(&mut app, 1.0);
    run(&mut app, 32);
    app
}

#[test]
fn catches_a_platform_in_a_fall_unharmed() {
    let mut app = fall_past_a_rim(3.0);
    let caught = feet(&mut app).y;
    assert!((-2.1..=-1.5).contains(&caught), "{caught}");
    assert_eq!(health(&mut app), Health::MAX);
    run(&mut app, 64);
    assert!((feet(&mut app).y - caught).abs() < 0.01);

    press_jump(&mut app);
    run(&mut app, 128);
    assert!(feet(&mut app).y.abs() < 0.03);
}

#[test]
fn falling_too_fast_to_land_safely_is_too_fast_to_grab() {
    let mut app = fall_past_a_rim(5.0);
    assert!(feet(&mut app).y < -4.0);
}

#[test]
fn respawning_lets_go() {
    let mut app = hang();
    app.world_mut()
        .resource_mut::<NextState<LifeState>>()
        .set(LifeState::Respawning);
    run(&mut app, 32);
    assert!(position(&mut app).distance(SPAWN_POINT) < 0.12);
    assert!(feet(&mut app).y < 0.03);
}
