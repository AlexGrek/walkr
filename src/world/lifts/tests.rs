use std::time::Duration;

use bevy::{state::app::StatesPlugin, time::TimeUpdateStrategy};

use super::*;
use crate::{
    interaction::Interact,
    player::RADIUS,
    world::map::{Ground, LEVEL, Tile},
};

/// A lift over two levels and a capsule that stands for the player.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        TransformPlugin,
        AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
        bevy::scene::ScenePlugin,
        PhysicsPlugins::default(),
    ))
    .init_asset::<bevy::world_serialization::WorldAsset>()
    .add_message::<Interact>()
    .init_state::<LifeState>()
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 64.0,
    )));
    let mut map = HyperMap::default();
    for height in [0, LEVEL] {
        for x in -3..=3 {
            map.set(IVec2::new(x, 0), Tile::flat(Ground::Concrete, height));
        }
    }
    map.lifts.push(Lift {
        front: [0, 0],
        floors: vec![0, LEVEL],
    });
    app.insert_resource(map).add_plugins(LiftsPlugin);
    app.finish();
    app.update();
    app
}

fn player(app: &mut App, at: Vec3) -> Entity {
    app.world_mut()
        .spawn((
            Player,
            RigidBody::Dynamic,
            LockedAxes::ROTATION_LOCKED,
            Collider::capsule(RADIUS, 1.0),
            Transform::from_translation(at),
            Position(at),
        ))
        .id()
}

fn run(app: &mut App, ticks: usize) {
    for _ in 0..ticks {
        app.update();
    }
}

fn button(app: &mut App, up: isize) -> Entity {
    let mut buttons = app.world_mut().query::<(Entity, &Button)>();
    let found = buttons.iter(app.world()).find(|(_, b)| b.0 == up);
    found.expect("the cab has both buttons").0
}

#[test]
fn carries_the_player_up_and_opens_only_where_it_stands() {
    let mut app = app();
    let middle = Vec3::new(0.5, 0.0, 2.0) * TILE_SIZE;
    let player = player(&mut app, middle + Vec3::Y * 0.95);
    run(&mut app, 30);
    let up = button(&mut app, 1);
    app.world_mut().write_message(Interact(up));
    let gates = |app: &mut App| {
        let mut gates = app.world_mut().query::<(&Gate, &Children)>();
        let world = app.world();
        let mut open: Vec<_> = gates
            .iter(world)
            .map(|(gate, parts)| {
                let x = world.get::<Transform>(parts[0]).unwrap().translation.x;
                (gate.floor, x.abs() > LEAF_SIZE.x)
            })
            .collect();
        open.sort();
        open
    };
    assert_eq!(gates(&mut app), [(0, true), (1, false)]);
    run(&mut app, 90);
    assert_eq!(gates(&mut app), [(0, false), (1, false)]);
    run(&mut app, 200);
    assert_eq!(gates(&mut app), [(0, false), (1, true)]);
    let level = LEVEL as f32 * SUBHEIGHT_SIZE;
    let at = app.world().get::<Position>(player).unwrap().0;
    assert!((at.y - level - 0.9).abs() < 0.1, "{at}");
    assert!((at.xz() - middle.xz()).length() < 0.05, "{at}");

    // There is no floor above, and a post calls it back down.
    app.world_mut().write_message(Interact(up));
    run(&mut app, 30);
    assert_eq!(gates(&mut app), [(0, false), (1, true)]);
    app.world_mut().despawn(player);
    let mut posts = app.world_mut().query::<(Entity, &CallPost)>();
    let post = posts.iter(app.world()).find(|(_, post)| post.floor == 0);
    let post = post.unwrap().0;
    app.world_mut().write_message(Interact(post));
    run(&mut app, 300);
    assert_eq!(gates(&mut app), [(0, true), (1, false)]);
}

#[test]
fn waits_for_a_player_in_the_doorway() {
    let mut app = app();
    // Under the leaf of the cab on one side.
    let door = Vec3::new(0.5, 0.0, 1.0) * TILE_SIZE + Vec3::new(0.0, 0.95, 0.1);
    player(&mut app, door);
    run(&mut app, 10);
    let up = button(&mut app, 1);
    app.world_mut().write_message(Interact(up));
    run(&mut app, 300);
    let mut cabs = app.world_mut().query::<(&Cab, &Position)>();
    let (cab, at) = cabs.single(app.world()).unwrap();
    assert!(cab.doors > 0.3 && at.y.abs() < 0.01, "{} {at:?}", cab.doors);
}

#[test]
fn needs_power_to_start_a_trip() {
    use crate::world::power::{Fixture, Kind};
    let mut app = app();
    // A live pole with the main panel of the building on it.
    let fixture = |kind, area| Fixture {
        kind,
        at: IVec2::ZERO,
        height: 0,
        transform: Transform::default(),
        terminals: vec![Vec3::ZERO],
        area,
    };
    let power = PowerMap {
        fixtures: vec![
            fixture(Kind::TransformerPole, None),
            fixture(Kind::MainPanel, Some(5)),
        ],
        lift_areas: vec![Some(5)],
        ..default()
    };
    let mut grid = Grid::new(&power);
    grid.set_on(1, false);
    app.insert_resource(grid).insert_resource(power);
    let up = button(&mut app, 1);
    let height = |app: &mut App| {
        let mut cabs = app.world_mut().query_filtered::<&Position, With<Cab>>();
        cabs.single(app.world()).unwrap().y
    };
    app.world_mut().write_message(Interact(up));
    run(&mut app, 200);
    assert!(height(&mut app).abs() < 1e-3);
    let prompt = app.world().get::<Interactable>(up).unwrap().prompt.clone();
    assert_eq!(prompt, "Go up (no power)");

    app.world_mut().resource_mut::<Grid>().set_on(1, true);
    app.world_mut().write_message(Interact(up));
    run(&mut app, 100);
    // Without power it finishes the trip, but starts no other.
    app.world_mut().resource_mut::<Grid>().set_on(1, false);
    run(&mut app, 200);
    let level = LEVEL as f32 * SUBHEIGHT_SIZE;
    assert!((height(&mut app) - level).abs() < 1e-2);
}
