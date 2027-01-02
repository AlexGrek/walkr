//! Pushes, carries and throws real crates.

use super::*;
use crate::{
    interaction::{Interact, Interactable},
    world::crates::{CRATES, Crate},
};

/// A crate on the floor ahead of the player, its near side this far from their middle.
fn crate_ahead(app: &mut App, file: &str, distance: f32) -> Entity {
    let it = Crate::of(file).expect("a crate");
    let at = Transform::from_xyz(0.0, 0.01, -distance - it.size / 2.0);
    let entity = app.world_mut().spawn((at, it.body())).id();
    run(app, 32);
    entity
}

fn place(app: &App, entity: Entity) -> Vec3 {
    app.world().get::<Position>(entity).unwrap().0
}

fn press_use(app: &mut App, entity: Entity) {
    app.world_mut().resource_mut::<PlayerInput>().interact = true;
    app.world_mut().write_message(Interact(entity));
    app.update();
    app.world_mut().resource_mut::<PlayerInput>().interact = false;
}

fn press_throw(app: &mut App) {
    app.world_mut().resource_mut::<PlayerInput>().throw = true;
    app.update();
    app.world_mut().resource_mut::<PlayerInput>().throw = false;
}

fn is_carrying(app: &mut App) -> bool {
    let mut carry = app.world_mut().query::<&Carry>();
    carry.single(app.world()).unwrap().is_holding()
}

fn turn(app: &mut App, yaw: f32) {
    let mut angles = app.world_mut().query::<&mut LookAngles>();
    angles.single_mut(app.world_mut()).unwrap().yaw = yaw;
}

/// How far the edges of a crate lean from upright.
fn tilt(app: &App, entity: Entity) -> f32 {
    let rotation = app.world().get::<Rotation>(entity).unwrap();
    (rotation.0 * Vec3::Y).angle_between(Vec3::Y)
}

#[test]
fn only_light_crates_give_way() {
    for (kind, mass) in CRATES {
        let mut app = app();
        let pushed = crate_ahead(&mut app, kind.file(), 1.0);
        let before = place(&app, pushed);
        walk(&mut app, 1.0);
        run(&mut app, 96);
        let way = before.distance(place(&app, pushed));
        println!("{kind:?}, {mass} kg: {way} m, {} rad", tilt(&app, pushed));
        if mass <= 20.0 {
            assert!(way > 2.0, "{kind:?}: {way}");
        } else {
            assert!(way < 0.02, "{kind:?}: {way}");
        }
    }
}

#[test]
fn carries_what_it_can_lift_at_a_speed_that_depends_on_the_weight() {
    for (kind, mass) in CRATES {
        let mut app = app();
        let entity = crate_ahead(&mut app, kind.file(), 1.0);
        press_use(&mut app, entity);
        run(&mut app, 64);
        assert_eq!(is_carrying(&mut app), mass <= 60.0, "{kind:?}");
        if mass > 60.0 {
            continue;
        }
        let bottom = place(&app, entity).y;
        assert!((0.05..0.65).contains(&bottom), "{kind:?}: {bottom}");

        // Sprinting and jumping do nothing now.
        app.world_mut().resource_mut::<PlayerInput>().sprint = true;
        turn(&mut app, 2.5);
        walk(&mut app, 1.0);
        press_jump(&mut app);
        let mut highest = 0.0_f32;
        for _ in 0..96 {
            app.update();
            highest = highest.max(position(&mut app).y);
        }
        assert!(highest < HEIGHT / 2.0 + 0.05, "{kind:?}: {highest}");
        let speed = horizontal_speed(&mut app);
        let wanted = 6.0 * (1.0 - mass / 80.0);
        assert!((speed - wanted).abs() < 0.1, "{kind:?}: {speed} {wanted}");
        // It has swung round to where the player looks, level and close.
        assert!(is_carrying(&mut app), "{kind:?}");
        let arm = place(&app, entity) - position(&mut app);
        let off = arm
            .xz()
            .angle_to(Vec2::from_angle(-2.5).rotate(Vec2::NEG_Y));
        assert!(off.abs() < 0.1, "{kind:?}: {off}");
        assert!(tilt(&app, entity) < 0.05);
    }
}

#[test]
fn puts_down_without_a_bump() {
    let mut app = app();
    let entity = crate_ahead(&mut app, "crate_wood_medium", 1.0);
    let prompt = |app: &App| {
        app.world()
            .get::<Interactable>(entity)
            .unwrap()
            .prompt
            .clone()
    };
    press_use(&mut app, entity);
    run(&mut app, 64);
    assert_eq!(prompt(&app), "Put down, [Left click] Throw");
    press_use(&mut app, entity);
    let mut fastest = 0.0_f32;
    for _ in 0..96 {
        app.update();
        let speed = app.world().get::<LinearVelocity>(entity).unwrap().length();
        fastest = fastest.max(speed);
    }
    assert!(!is_carrying(&mut app));
    assert!(fastest < 1.6, "{fastest}");
    assert!(place(&app, entity).y.abs() < 0.03);
    assert_eq!(prompt(&app), "Pick up crate, 45 kg");
}

#[test]
fn strength_decides_how_far_a_throw_goes() {
    let thrown = |file: &str, strength| {
        let mut app = empty_app();
        app.insert_resource(Stats {
            strength,
            ..default()
        });
        app.world_mut().spawn((
            RigidBody::Static,
            Collider::cuboid(100.0, 1.0, 100.0),
            Transform::from_xyz(0.0, -0.5, 0.0),
        ));
        app.finish();
        run(&mut app, 64);
        let entity = crate_ahead(&mut app, file, 1.0);
        press_use(&mut app, entity);
        run(&mut app, 64);
        let from = place(&app, entity);
        press_throw(&mut app);
        assert!(!is_carrying(&mut app));
        run(&mut app, 128);
        from.distance(place(&app, entity))
    };
    let [weak, average, strong] = [1, 5, 10].map(|it| thrown("crate_wood_small", it));
    println!("{weak} {average} {strong}");
    assert!(weak < 1.0 && average > weak + 1.0 && strong > average + 1.0);
    let heavy = thrown("crate_wood_medium", 5);
    assert!(heavy < average / 2.0, "{heavy}");
}

#[test]
fn a_wall_stops_a_carried_crate_and_the_player_behind_it() {
    let mut app = app();
    let entity = crate_ahead(&mut app, "crate_plastic_large", 1.0);
    press_use(&mut app, entity);
    run(&mut app, 64);
    // Its near side 3 m ahead.
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(10.0, 4.0, 1.0),
        Transform::from_xyz(0.0, 2.0, -3.5),
    ));
    walk(&mut app, 1.0);
    run(&mut app, 192);
    let (player, held) = (position(&mut app), place(&app, entity));
    assert!(held.z > -3.0 + 1.35 / 2.0 - 0.05, "{held}");
    assert!(player.z > held.z + 1.35 / 2.0 + 0.35, "{player} {held}");
    assert!((player.y - HEIGHT / 2.0).abs() < 0.05, "{player}");
}

#[test]
fn nobody_flies_on_the_crate_they_carry() {
    let mut app = app();
    let entity = crate_ahead(&mut app, "crate_cardboard_large", 1.0);
    let mut players = app
        .world_mut()
        .query_filtered::<&mut Position, With<Player>>();
    players.single_mut(app.world_mut()).unwrap().0 = place(&app, entity) + Vec3::Y * 2.3;
    run(&mut app, 32);
    let standing = position(&mut app).y;
    press_use(&mut app, entity);
    for _ in 0..128 {
        app.update();
        let y = position(&mut app).y;
        assert!(y < standing + 0.1, "{y}");
    }
    assert!(!is_carrying(&mut app));
}

#[test]
fn dying_drops_the_crate() {
    let mut app = app();
    let entity = crate_ahead(&mut app, "crate_cardboard_medium", 1.0);
    press_use(&mut app, entity);
    run(&mut app, 64);
    let mut health = app.world_mut().query::<&mut Health>();
    health.single_mut(app.world_mut()).unwrap().damage(1000.0);
    run(&mut app, 64);
    assert!(!is_carrying(&mut app));
    assert!(place(&app, entity).y.abs() < 0.05);
}
