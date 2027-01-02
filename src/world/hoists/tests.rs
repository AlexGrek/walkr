use std::time::Duration;

use bevy::{state::app::StatesPlugin, time::TimeUpdateStrategy};

use super::*;
use crate::{
    input::PlayerInput,
    player::{PlayerPlugin, SpawnPoint},
    world::{
        MapCollider, collider,
        crates::Crate,
        map::{Ground, Tile},
    },
};

/// A hoist at the edge of an upper floor that lies towards -y, and the real player on its deck.
fn app(player: Vec3) -> App {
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
    .init_resource::<PlayerInput>()
    .insert_resource(SpawnPoint::standing(player, Vec3::NEG_Z))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 64.0,
    )));
    let mut map = HyperMap::default();
    for x in -6..8 {
        for y in -6..8 {
            map.set(IVec2::new(x, y), Tile::flat(Ground::Concrete, 0));
            if y < 0 {
                map.set(IVec2::new(x, y), Tile::flat(Ground::Concrete, LEVEL));
            }
        }
    }
    for at in [(0, 0), (1, 0), (0, 1), (1, 1)].map(IVec2::from) {
        map.remove(at, 0);
        map.set(at, Tile::flat(Ground::Roof, -1));
    }
    map.hoists.push(Hoist {
        at: [0, 0],
        height: 0,
        turn: 0,
    });
    app.world_mut().spawn((
        MapCollider,
        RigidBody::Static,
        collider(&map),
        Transform::default(),
    ));
    app.insert_resource(map)
        .add_plugins((PlayerPlugin, HoistsPlugin));
    app.finish();
    run(&mut app, 32);
    app
}

const DECK: Vec3 = Vec3::new(TILE_SIZE, 0.0, TILE_SIZE);

fn run(app: &mut App, ticks: usize) {
    for _ in 0..ticks {
        app.update();
    }
}

fn platform(app: &mut App) -> (Entity, f32) {
    let mut platforms = app
        .world_mut()
        .query_filtered::<(Entity, &Position), With<Platform>>();
    let (entity, at) = platforms.single(app.world()).unwrap();
    (entity, at.y)
}

fn feet(app: &mut App) -> Vec3 {
    let mut players = app.world_mut().query_filtered::<&Position, With<Player>>();
    players.single(app.world()).unwrap().0 - Vec3::Y * crate::player::HEIGHT / 2.0
}

#[test]
fn carries_the_player_and_a_crate_who_then_walk_off_and_back() {
    let mut app = app(DECK + Vec3::X * 0.3);
    let it = Crate::of("crate_wood_small").unwrap();
    let at = DECK - Vec3::X * 0.4;
    let cargo = app
        .world_mut()
        .spawn((Transform::from_translation(at), it.body()))
        .id();
    // Long enough for the crate to fall asleep.
    run(&mut app, 200);
    let (hoist, low) = platform(&mut app);
    assert!(low.abs() < 1e-3);
    app.world_mut().write_message(Interact(hoist));
    for _ in 0..250 {
        app.update();
        let (_, deck) = platform(&mut app);
        let gap = feet(&mut app).y - deck;
        assert!((-0.02..0.05).contains(&gap), "{gap} at {deck}");
        let cargo = app.world().get::<Position>(cargo).unwrap().y - deck;
        assert!((-0.02..0.05).contains(&cargo), "{cargo} at {deck}");
    }
    let (_, top) = platform(&mut app);
    assert!((top - RISE).abs() < 1e-3, "{top}");
    let prompt = app.world().get::<Interactable>(hoist).unwrap();
    assert_eq!(prompt.prompt, "Go down");

    // Level with the upper floor, without a step.
    app.world_mut().resource_mut::<PlayerInput>().movement = Vec2::Y;
    run(&mut app, 32);
    app.world_mut().resource_mut::<PlayerInput>().movement = Vec2::ZERO;
    run(&mut app, 32);
    let off = feet(&mut app);
    assert!(off.z < 0.0 && (off.y - RISE).abs() < 0.05, "{off}");

    app.world_mut().write_message(Interact(hoist));
    run(&mut app, 250);
    assert!(platform(&mut app).1.abs() < 1e-3);
    let cargo = app.world().get::<Position>(cargo).unwrap();
    assert!(cargo.y.abs() < 0.03, "{cargo:?}");
}

#[test]
fn stops_above_the_player() {
    // Beside the hoist, then under it.
    let mut app = app(DECK + Vec3::Z * 2.0);
    let (hoist, _) = platform(&mut app);
    app.world_mut().write_message(Interact(hoist));
    run(&mut app, 250);
    app.world_mut().resource_mut::<PlayerInput>().movement = Vec2::Y;
    run(&mut app, 18);
    app.world_mut().resource_mut::<PlayerInput>().movement = Vec2::ZERO;
    run(&mut app, 16);
    let under = feet(&mut app);
    assert!((0.0..2.0 * TILE_SIZE).contains(&under.z), "{under}");

    let mut posts = app.world_mut().query::<(Entity, &CallPost)>();
    let lower = posts.iter(app.world()).find(|(_, post)| !post.up);
    let lower = lower.unwrap().0;
    let prompt = app.world().get::<Interactable>(lower).unwrap();
    assert_eq!(prompt.prompt, "Call hoist");
    app.world_mut().write_message(Interact(lower));
    run(&mut app, 300);
    let (_, deck) = platform(&mut app);
    assert!(deck > crate::player::HEIGHT + VOXEL, "{deck}");
    assert!((feet(&mut app) - under).length() < 0.02);

    // It comes down once the way is free.
    app.world_mut().resource_mut::<PlayerInput>().movement = Vec2::NEG_Y;
    run(&mut app, 32);
    app.world_mut().resource_mut::<PlayerInput>().movement = Vec2::ZERO;
    run(&mut app, 200);
    assert!(platform(&mut app).1.abs() < 1e-3);
}
