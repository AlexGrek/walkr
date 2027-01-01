//! The real player against real doors, without a window.

use std::time::Duration;

use bevy::time::TimeUpdateStrategy;

use super::*;
use crate::{
    input::PlayerInput,
    player::{HEIGHT as PLAYER_HEIGHT, PlayerPlugin},
    world::Mode,
};

/// Two tiles ahead of the player, who spawns at the origin looking along -Z.
const AHEAD: f32 = -2.0 * TILE_SIZE;

fn app(model: usize) -> App {
    let mut map = HyperMap::default();
    map.doors.push(Doorway {
        at: IVec2::new(-1, -2),
        height: 0,
        side: IVec2::NEG_Y,
        model,
    });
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
        DoorsPlugin,
    ))
    .init_asset::<StandardMaterial>()
    .init_asset::<Image>()
    .init_asset::<bevy::world_serialization::WorldAsset>()
    .init_resource::<PlayerInput>()
    .add_message::<Interact>()
    .insert_resource(WorldConfig {
        seed: 1,
        mode: Mode::Floating,
    })
    .insert_resource(map)
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 64.0,
    )));
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(100.0, 1.0, 100.0),
        Transform::from_xyz(0.0, -0.5, 0.0),
    ));
    app.finish();
    run(&mut app, 32);
    app
}

fn run(app: &mut App, ticks: usize) {
    for _ in 0..ticks {
        app.update();
    }
}

fn walk(app: &mut App, forwards: f32, ticks: usize) -> Vec3 {
    app.world_mut().resource_mut::<PlayerInput>().movement = Vec2::Y * forwards;
    run(app, ticks);
    app.world_mut().resource_mut::<PlayerInput>().movement = Vec2::ZERO;
    run(app, 16);
    let mut player = app.world_mut().query_filtered::<&Position, With<Player>>();
    player.single(app.world()).unwrap().0
}

fn put_player(app: &mut App, z: f32) {
    let mut player = app
        .world_mut()
        .query_filtered::<&mut Transform, With<Player>>();
    player.single_mut(app.world_mut()).unwrap().translation =
        Vec3::new(0.0, PLAYER_HEIGHT / 2.0 + 0.05, z);
    run(app, 16);
}

fn use_door(app: &mut App) {
    let mut doors = app.world_mut().query_filtered::<Entity, With<Door>>();
    let door = doors.single(app.world()).unwrap();
    app.world_mut().write_message(Interact(door));
}

fn progress(app: &mut App) -> f32 {
    let mut doors = app.world_mut().query::<&Door>();
    doors.single(app.world()).unwrap().progress
}

#[test]
fn a_closed_door_stops_the_player_and_an_open_one_does_not() {
    for (model, Model { file, .. }) in MODELS.iter().enumerate() {
        let mut app = app(model);
        let stopped = walk(&mut app, 1.0, 64);
        assert!(stopped.z > AHEAD + 0.4, "{file}: {stopped}");

        // Right in front of it, from either side.
        use_door(&mut app);
        run(&mut app, 64);
        assert_eq!(progress(&mut app), 1.0, "{file}");
        let through = walk(&mut app, 1.0, 64);
        assert!(through.z < AHEAD - 1.0, "{file}: {through}");

        use_door(&mut app);
        run(&mut app, 64);
        assert_eq!(progress(&mut app), 0.0, "{file}");
        let back = walk(&mut app, -1.0, 96);
        assert!(back.z < AHEAD, "{file}: {back}");
        use_door(&mut app);
        run(&mut app, 64);
        assert_eq!(progress(&mut app), 1.0, "{file}");
        let back = walk(&mut app, -1.0, 96);
        assert!(back.z > AHEAD + 1.0, "{file}: {back}");
    }
}

#[test]
fn a_door_waits_for_a_player_in_its_way() {
    for (model, Model { file, .. }) in MODELS.iter().enumerate() {
        let mut app = app(model);
        use_door(&mut app);
        run(&mut app, 64);
        put_player(&mut app, AHEAD + SUBTILE_SIZE / 2.0);
        use_door(&mut app);
        run(&mut app, 128);
        let waiting = progress(&mut app);
        assert!((0.05..1.0).contains(&waiting), "{file}: {waiting}");

        put_player(&mut app, 2.0);
        run(&mut app, 64);
        assert_eq!(progress(&mut app), 0.0, "{file}");
    }
}

#[test]
fn prompts_say_what_using_the_door_does() {
    let mut app = app(0);
    let prompt = |app: &mut App| {
        let mut prompts = app.world_mut().query::<&Interactable>();
        prompts.single(app.world()).unwrap().prompt.clone()
    };
    assert_eq!(prompt(&mut app), "Open door");
    use_door(&mut app);
    run(&mut app, 2);
    assert_eq!(prompt(&mut app), "Close door");
}
