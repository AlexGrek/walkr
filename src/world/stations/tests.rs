//! The real player riding real cabs, without a window.

use std::time::Duration;

use bevy::time::TimeUpdateStrategy;

use super::{
    cab::{Arrival, Cab, CallPost, Phase},
    *,
};
use crate::{
    input::PlayerInput,
    interaction::{Interact, Interactable},
    objective::{LevelExited, Objective, ObjectivePlugin},
    player::{HEIGHT as PLAYER_HEIGHT, Player, PlayerPlugin, SpawnPoint},
};

const SECOND: usize = 64;
/// The player arrives from above, at the square's -Z rim.
const ARRIVAL: Station = Station {
    kind: Kind::Elevator,
    front: IVec2::new(0, -3),
    out: IVec2::NEG_Y,
    height: 0,
    away: Vec3::new(0.0, 8.0, 0.0),
    shaft: (-20, 100),
    docked: false,
};
/// At the +Z rim, waiting along it.
const MONORAIL: Station = Station {
    kind: Kind::Monorail,
    front: IVec2::new(0, 3),
    out: IVec2::Y,
    height: 0,
    away: Vec3::new(10.0, 0.0, 0.0),
    shaft: (0, 0),
    docked: false,
};

#[derive(Resource, Default)]
struct Exits(usize);

fn count_exits(mut exits: MessageReader<LevelExited>, mut count: ResMut<Exits>) {
    count.0 += exits.read().count();
}

fn app() -> App {
    let dock = ARRIVAL.dock();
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
        StationsPlugin,
        ObjectivePlugin,
    ))
    .init_asset::<StandardMaterial>()
    .init_asset::<Image>()
    .init_asset::<bevy::world_serialization::WorldAsset>()
    .init_resource::<PlayerInput>()
    .init_resource::<crate::core::settings::Settings>()
    .init_resource::<crate::interaction::Focus>()
    .init_resource::<Exits>()
    .add_message::<Interact>()
    .add_systems(Update, count_exits)
    .insert_resource(Stations {
        list: vec![ARRIVAL, MONORAIL],
        server: None,
    })
    .insert_resource(SpawnPoint::standing(dock.translation, *dock.local_z()))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / SECOND as f64,
    )));
    // The square: tiles -3..=3 on both axes, its top at height 0.
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(7.0 * TILE_SIZE, 1.0, 7.0 * TILE_SIZE),
        Transform::from_xyz(0.5 * TILE_SIZE, -0.5, 0.5 * TILE_SIZE),
    ));
    app.finish();
    app
}

fn run(app: &mut App, ticks: usize) {
    for _ in 0..ticks {
        app.update();
    }
}

/// The cab of `station`, its entity and where it is.
fn cab(app: &mut App, station: Station) -> (Entity, Cab, Vec3) {
    let mut cabs = app.world_mut().query::<(Entity, &Cab, &Position)>();
    cabs.iter(app.world())
        .find(|(_, cab, _)| cab.station == station)
        .map(|(entity, cab, at)| (entity, *cab, at.0))
        .unwrap()
}

fn player(app: &mut App) -> Vec3 {
    let mut player = app.world_mut().query_filtered::<&Position, With<Player>>();
    player.single(app.world()).unwrap().0
}

fn put_player(app: &mut App, at: Vec3) {
    let mut player = app
        .world_mut()
        .query_filtered::<&mut Transform, With<Player>>();
    player.single_mut(app.world_mut()).unwrap().translation = at;
    run(app, 16);
}

fn prompt(app: &App, entity: Entity) -> Option<String> {
    let interactable = app.world().get::<Interactable>(entity);
    interactable.map(|interactable| interactable.prompt.clone())
}

/// Standing on the floor of the arrival cab at its dock.
fn aboard() -> Vec3 {
    ARRIVAL.dock().translation + Vec3::Y * (PLAYER_HEIGHT / 2.0 + 0.05)
}

#[test]
fn the_player_arrives_in_the_first_cab_and_walks_out() {
    let mut app = app();
    run(&mut app, 2);
    let (_, arriving, _) = cab(&mut app, ARRIVAL);
    assert_eq!(arriving.phase, Phase::Arriving);
    assert!(player(&mut app).y > 7.0, "{}", player(&mut app));

    run(&mut app, 5 * SECOND);
    let (_, docked, at) = cab(&mut app, ARRIVAL);
    assert_eq!((docked.phase, docked.doors), (Phase::Docked, 1.0));
    let dock = ARRIVAL.dock().translation;
    assert!(at.distance(dock) < 0.01, "{at}");
    let standing = player(&mut app);
    assert!((standing - aboard()).length() < 0.2, "{standing}");

    // Out of the doorway onto the square, which it faces.
    app.world_mut().resource_mut::<PlayerInput>().movement = Vec2::Y;
    run(&mut app, SECOND);
    let out = player(&mut app);
    assert!(
        out.z > 0.0 && (out.y - PLAYER_HEIGHT / 2.0).abs() < 0.1,
        "{out}"
    );
}

#[test]
fn a_called_cab_arrives() {
    let mut app = app();
    run(&mut app, 2);
    let (monorail, ..) = cab(&mut app, MONORAIL);
    let mut posts = app.world_mut().query::<(Entity, &CallPost)>();
    let post = posts
        .iter(app.world())
        .find(|(_, post)| post.0 == monorail)
        .unwrap()
        .0;
    assert_eq!(prompt(&app, post).as_deref(), Some("Call monorail"));

    app.world_mut().write_message(Interact(post));
    run(&mut app, 2);
    assert_eq!(cab(&mut app, MONORAIL).1.phase, Phase::Arriving);
    assert_eq!(prompt(&app, post), None);
    run(&mut app, 5 * SECOND);
    let (_, docked, at) = cab(&mut app, MONORAIL);
    assert_eq!((docked.phase, docked.doors), (Phase::Docked, 1.0));
    assert!(at.distance(MONORAIL.dock().translation) < 0.01, "{at}");

    // It carries the player along the rim, though nothing but the ride moves them sideways.
    let inside = MONORAIL.dock().translation + Vec3::Y * (PLAYER_HEIGHT / 2.0 + 0.05);
    put_player(&mut app, inside);
    app.world_mut().resource_mut::<Objective>().hacked = true;
    app.world_mut().write_message(Interact(monorail));
    run(&mut app, 6 * SECOND);
    assert_eq!(cab(&mut app, MONORAIL).1.phase, Phase::Away);
    let carried = player(&mut app) - MONORAIL.away;
    assert!((carried - inside).length() < 0.2, "{carried}");
}

#[test]
fn leaving_needs_the_server_hacked_and_the_player_aboard() {
    let mut app = app();
    run(&mut app, 6 * SECOND);
    let (cab_entity, ..) = cab(&mut app, ARRIVAL);
    let leave = |app: &mut App| {
        app.world_mut().write_message(Interact(cab_entity));
        run(app, 2);
    };
    assert_eq!(
        prompt(&app, cab_entity).as_deref(),
        Some("Hack the central server first")
    );
    leave(&mut app);
    assert_eq!(cab(&mut app, ARRIVAL).1.phase, Phase::Docked);

    app.world_mut().resource_mut::<Objective>().hacked = true;
    put_player(&mut app, Vec3::new(0.45, 0.95, 0.0));
    assert_eq!(
        prompt(&app, cab_entity).as_deref(),
        Some("Step inside to leave")
    );
    leave(&mut app);
    assert_eq!(cab(&mut app, ARRIVAL).1.phase, Phase::Docked);

    put_player(&mut app, aboard());
    assert_eq!(prompt(&app, cab_entity).as_deref(), Some("Leave"));
    leave(&mut app);
    assert_eq!(cab(&mut app, ARRIVAL).1.phase, Phase::Leaving);

    // The doors wait for a player who steps into the doorway.
    let doorway = ARRIVAL.dock().transform_point(Vec3::Z * 0.75);
    put_player(&mut app, doorway + Vec3::Y * (PLAYER_HEIGHT / 2.0 + 0.05));
    run(&mut app, SECOND);
    let (_, waiting, _) = cab(&mut app, ARRIVAL);
    assert_eq!(waiting.phase, Phase::Leaving);
    assert!(waiting.doors > 0.05, "{}", waiting.doors);

    put_player(&mut app, aboard());
    run(&mut app, SECOND);
    assert_eq!(cab(&mut app, ARRIVAL).1.phase, Phase::Departing);
    assert_eq!(app.world().resource::<Exits>().0, 0);
    run(&mut app, 5 * SECOND);
    assert_eq!(cab(&mut app, ARRIVAL).1.phase, Phase::Away);
    assert_eq!(app.world().resource::<Exits>().0, 1);
    let carried = player(&mut app) - ARRIVAL.away;
    assert!((carried - aboard()).length() < 0.2, "{carried}");
}

#[test]
fn respawning_docks_the_arrival_cab() {
    let mut app = app();
    run(&mut app, SECOND);
    app.world_mut()
        .resource_mut::<NextState<LifeState>>()
        .set(LifeState::Respawning);
    run(&mut app, 2 * SECOND);
    let mut arrival = app.world_mut().query_filtered::<&Cab, With<Arrival>>();
    let cab = arrival.single(app.world()).unwrap();
    assert_eq!((cab.phase, cab.doors), (Phase::Docked, 1.0));
    let standing = player(&mut app);
    assert!((standing - aboard()).length() < 0.2, "{standing}");
}
