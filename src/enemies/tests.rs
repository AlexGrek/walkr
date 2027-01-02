//! Runs enemies against the real player and real physics, without a window.

use std::{thread, time::Duration};

use bevy::{ecs::system::RunSystemOnce, platform::collections::HashMap, time::TimeUpdateStrategy};

use super::sight::{VIEW_RANGE, can_see, exposure};
use super::*;
use crate::{
    core::settings::Difficulty,
    input::PlayerInput,
    player::{PlayerPlugin, RADIUS as PLAYER_RADIUS, SpawnPoint},
    world::{
        Mode, WorldConfig, WorldPlugin, block, collider,
        doors::{DoorsPlugin, MODELS},
        map::{Doorway, Ground, LEVEL, Tile},
    },
};

const FLOOR: Tile = Tile::flat(Ground::Paving, 0);
const SECOND: usize = 64;
/// A patrol towards the player, who stands at the origin.
const PATROL: [i32; 2] = [-10, -5];

fn app() -> App {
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
        EnemiesPlugin,
    ))
    .init_asset::<StandardMaterial>()
    .init_asset::<Image>()
    .init_resource::<PlayerInput>()
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / SECOND as f64,
    )));
    app
}

/// A floor too close to the spawn point for random patrols, with one enemy facing away.
fn arena(walls: &[(IVec2, IVec2)]) -> App {
    arena_with_doors(walls, Vec::new())
}

fn arena_with_doors(walls: &[(IVec2, IVec2)], doors: Vec<Doorway>) -> App {
    let mut map = HyperMap::default();
    map.doors = doors;
    for x in -5..=5 {
        for y in -11..=5 {
            let at = IVec2::new(x, y);
            let sides = walls.iter().filter(|wall| wall.0 == at);
            map.set(at, sides.fold(FLOOR, |tile, wall| tile.walled(wall.1)));
        }
    }
    let [from, to] = PATROL;
    let patrol: Vec<_> = (from..=to)
        .map(|y| IVec2::new(0, y))
        .map(|at| (at, map.column(at)[0]))
        .collect();

    let mut app = app();
    app.add_plugins(DoorsPlugin)
        .init_asset::<bevy::world_serialization::WorldAsset>()
        .add_message::<crate::interaction::Interact>();
    app.world_mut().spawn((
        MapCollider,
        RigidBody::Static,
        collider(&map),
        Transform::default(),
    ));
    app.insert_resource(map).insert_resource(WorldConfig {
        seed: 1,
        mode: Mode::Floating,
    });
    app.world_mut().spawn((
        Transform::from_translation(hover_point(patrol[0])),
        Enemy::new(patrol),
        PointLight::default(),
    ));
    app.finish();
    // Spawns the player.
    app.update();
    app
}

fn run(app: &mut App, ticks: usize) {
    for _ in 0..ticks {
        app.update();
    }
}

fn place_player(app: &mut App, feet: Vec3) {
    let mut player = app
        .world_mut()
        .query_filtered::<&mut Transform, With<Player>>();
    let mut transform = player.single_mut(app.world_mut()).unwrap();
    transform.translation = feet + Vec3::Y * 0.92;
}

fn enemy(app: &mut App) -> (Mood, Vec3) {
    let mut enemies = app
        .world_mut()
        .query_filtered::<(&Mood, &Transform), With<Enemy>>();
    let (mood, transform) = enemies.single(app.world()).unwrap();
    (*mood, transform.translation)
}

fn life(app: &App) -> LifeState {
    *app.world().resource::<State<LifeState>>().get()
}

/// Runs until the enemy is in this mood and returns how many ticks it took.
fn wait_for(app: &mut App, mood: Mood, limit: usize) -> usize {
    for tick in 0..limit {
        if enemy(app).0 == mood {
            return tick;
        }
        app.update();
    }
    panic!("not {mood:?} after {limit} ticks");
}

/// A wall across the whole arena, with a door between the player and the enemy.
#[test]
fn opens_doors_on_its_way_but_cannot_see_through_them() {
    let row = -3;
    let walls: Vec<_> = (-5..=5)
        .filter(|x| ![0, 1].contains(x))
        .map(|x| (IVec2::new(x, row), IVec2::NEG_Y))
        .collect();
    for model in 0..MODELS.len() {
        let door = Doorway {
            at: IVec2::new(0, row),
            height: 0,
            side: IVec2::NEG_Y,
            model,
        };
        let mut app = arena_with_doors(&walls, vec![door]);
        // It patrols up to the door and back without noticing the player behind it.
        for _ in 0..4 * SECOND {
            app.update();
            assert_eq!(enemy(&mut app).0, Mood::Calm, "model {model}");
        }
        // Sent to the player's side, it opens the door and gets there.
        let goal = (IVec2::ZERO, FLOOR);
        let mut enemies = app.world_mut().query::<&mut Enemy>();
        enemies.single_mut(app.world_mut()).unwrap().chase = Some(Chase {
            goal,
            planned: false,
            searched: 0.0,
        });
        wait_for_death(&mut app, model);
    }
}

fn wait_for_death(app: &mut App, model: usize) {
    for _ in 0..6 * SECOND {
        app.update();
        if life(app) == LifeState::Dead {
            return;
        }
    }
    panic!("model {model} kept the enemy out at {}", enemy(app).1);
}

#[test]
fn stares_for_two_seconds_then_chases_and_kills() {
    let mut app = arena(&[]);
    wait_for(&mut app, Mood::Alert, SECOND);
    let noticed = enemy(&mut app).1;
    let staring = wait_for(&mut app, Mood::Excited, 3 * SECOND);
    assert!(staring.abs_diff(2 * SECOND) <= 1, "{staring} ticks");
    assert!(enemy(&mut app).1.distance(noticed) < 0.2);
    assert_eq!(life(&app), LifeState::Alive);

    run(&mut app, 2 * SECOND);
    assert_eq!(life(&app), LifeState::Dead);

    // A restart sends it back to the start of its patrol.
    app.world_mut()
        .resource_mut::<NextState<LifeState>>()
        .set(LifeState::Respawning);
    app.update();
    let (mood, at) = enemy(&mut app);
    assert_eq!(mood, Mood::Calm);
    assert!(
        (at.z / TILE_SIZE - 0.5 - PATROL[0] as f32).abs() < 0.1,
        "{at}"
    );
}

#[test]
fn chases_sooner_on_senior_than_on_junior() {
    let [junior, senior] = [Difficulty::Junior, Difficulty::Senior].map(|difficulty| {
        let mut app = arena(&[]);
        app.world_mut().resource_mut::<Settings>().difficulty = difficulty;
        wait_for(&mut app, Mood::Alert, SECOND);
        wait_for(&mut app, Mood::Excited, 4 * SECOND)
    });
    assert!(
        senior < junior,
        "junior {junior} ticks, senior {senior} ticks"
    );
}

#[test]
fn takes_longer_to_chase_a_crouched_player() {
    let mut app = arena(&[]);
    app.world_mut().resource_mut::<PlayerInput>().crouch = true;
    app.update();
    app.world_mut().resource_mut::<PlayerInput>().crouch = false;
    wait_for(&mut app, Mood::Alert, SECOND);

    let staring = wait_for(&mut app, Mood::Excited, 4 * SECOND);
    assert!(
        (3 * SECOND..4 * SECOND).contains(&staring),
        "{staring} ticks"
    );
}

#[test]
fn takes_longer_to_chase_with_only_the_upper_body_visible() {
    let mut app = arena(&[]);
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(1.8, 1.15, 0.18),
        Transform::from_xyz(0.0, 0.575, -1.5),
    ));
    wait_for(&mut app, Mood::Alert, SECOND);

    // One of the five samples is visible. The 2-second buildup takes 10 seconds.
    let staring = wait_for(&mut app, Mood::Excited, 11 * SECOND);
    assert!(staring.abs_diff(10 * SECOND) <= 1, "{staring} ticks");
}

#[test]
fn patrols_back_and_forth_when_the_player_is_hidden() {
    // A wall across the whole floor, between the patrol and the player.
    let wall: Vec<_> = (-5..=5)
        .map(|x| (IVec2::new(x, -3), IVec2::NEG_Y))
        .collect();
    let mut app = arena(&wall);
    let ends = PATROL.map(|y| (y as f32 + 0.5) * TILE_SIZE);
    let mut visits = Vec::new();
    for _ in 0..10 * SECOND {
        app.update();
        let (mood, at) = enemy(&mut app);
        assert_eq!(mood, Mood::Calm, "at {at}");
        assert!((at.y - HOVER).abs() < 0.01, "{at}");
        if let Some(end) = ends.iter().position(|z| (z - at.z).abs() < 0.01)
            && visits.last() != Some(&end)
        {
            visits.push(end);
        }
    }
    assert!(visits.len() >= 4, "{visits:?}");
}

#[test]
fn sees_only_within_its_range_and_cone() {
    let mut app = arena(&[]);
    place_player(&mut app, Vec3::new(100.0, -5.0, 100.0));
    run(&mut app, 2);
    let eye = Transform::from_xyz(0.0, 1.0, 0.0);
    let cases = [
        (Vec3::new(0.0, 1.0, -VIEW_RANGE + 0.1), true),
        (Vec3::new(0.0, 1.0, -VIEW_RANGE - 0.1), false),
        (Vec3::new(3.9, 1.0, -4.0), true),
        (Vec3::new(4.1, 1.0, -4.0), false),
        (Vec3::new(0.0, 1.0, 2.0), false),
    ];
    app.world_mut()
        .run_system_once(move |spatial: SpatialQuery| {
            for (target, seen) in cases {
                let filter = SpatialQueryFilter::default();
                assert_eq!(can_see(&spatial, &filter, &eye, target), seen, "{target}");
            }
            let filter = SpatialQueryFilter::default();
            let seen_at = |z| {
                let center = Vec3::new(0.0, 1.0, z);
                exposure(&spatial, &filter, &eye, center, 1.8)
            };
            assert!(seen_at(-VIEW_RANGE + 0.5) > 0.0);
            assert_eq!(seen_at(-VIEW_RANGE - 2.0), 0.0);
        })
        .unwrap();
}

#[test]
fn searches_where_it_lost_the_player_then_returns() {
    let mut app = arena(&[]);
    wait_for(&mut app, Mood::Excited, 4 * SECOND);
    // Out of sight at once: below the floor, falling.
    place_player(&mut app, Vec3::new(50.0, 0.0, 50.0));
    app.world_mut()
        .remove_resource::<crate::world::DeathHeight>();
    let calm = wait_for(&mut app, Mood::Calm, 8 * SECOND);
    assert!(calm > 4 * SECOND, "gave up after {calm} ticks");
    let (_, at) = enemy(&mut app);
    assert!(at.xz().length() < 1.5, "searched at {at}");

    run(&mut app, 8 * SECOND);
    let (_, at) = enemy(&mut app);
    assert!((at.x - 0.5 * TILE_SIZE).abs() < 0.01 && at.z < -4.0, "{at}");
}

#[test]
fn cannot_be_escaped_on_a_prop() {
    let mut app = arena(&[]);
    // A block on the player's tile, as high as the tallest prop.
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(0.7, 0.9, 0.7),
        Transform::from_xyz(0.45, 0.45, 0.45),
    ));
    place_player(&mut app, Vec3::new(0.45, 0.9, 0.45));
    wait_for(&mut app, Mood::Excited, 4 * SECOND);
    let mut player = app.world_mut().query_filtered::<&Transform, With<Player>>();
    let height = player.single(app.world()).unwrap().translation.y;
    assert!(height > 1.7, "not on the prop: {height}");
    run(&mut app, 3 * SECOND);
    assert_eq!(life(&app), LifeState::Dead);
}

#[test]
fn cities_get_repeatable_patrols_away_from_spawn() {
    thread::scope(|scope| {
        for mode in Mode::ALL {
            scope.spawn(move || {
                let mut app = app();
                app.insert_resource(WorldConfig { seed: 7, mode })
                    .add_plugins(WorldPlugin);
                app.finish();
                run(&mut app, 3);
                let mut enemies = app.world_mut().query::<&Enemy>();
                let patrols: Vec<_> = enemies
                    .iter(app.world())
                    .map(|enemy| enemy.patrol.clone())
                    .collect();
                assert_eq!(patrols.len(), 60, "{mode:?}");
                let spawn = app
                    .world()
                    .get_resource::<SpawnPoint>()
                    .map_or(Vec2::ZERO, |spawn| spawn.position.xz());
                for &(at, tile) in patrols.iter().flatten() {
                    let point = hover_point((at, tile));
                    assert!(point.xz().distance(spawn) > VIEW_RANGE - PLAYER_RADIUS * 2.0);
                }
                // Nothing is nearer than the sphere's surface, on the tiles and between them.
                let points: Vec<_> = patrols
                    .iter()
                    .flat_map(|patrol| patrol.windows(2))
                    .map(|step| [hover_point(step[0]), hover_point(step[1])])
                    .flat_map(|[a, b]| [a, a.midpoint(b)])
                    .collect();
                app.world_mut()
                    .run_system_once(move |spatial: SpatialQuery| {
                        for &point in &points {
                            let near = spatial.project_point(point, false, &default()).unwrap();
                            let room = near.point.distance(point);
                            assert!(room > RADIUS, "{mode:?}: {room} m at {point}");
                        }
                    })
                    .unwrap();
                let map = app.world().resource::<HyperMap>();
                let again = [(), ()].map(|()| spawn::patrols(map, |_| true, 7, spawn));
                assert_eq!(again[0], again[1]);
            });
        }
    });
}

#[test]
fn patrols_spread_over_the_city() {
    for seed in [1, 2, 3] {
        let (map, _) = crate::world::build(seed, Mode::Floating);
        let patrols = spawn::patrols(&map, |_| true, seed, Vec2::ZERO);
        assert_eq!(patrols.len(), 60, "seed {seed}");
        let mut cells = HashMap::new();
        for (at, tile) in patrols.iter().map(|patrol| patrol[0]) {
            let level = tile.height.div_euclid(LEVEL);
            *cells.entry((block(at), level)).or_insert(0) += 1;
        }
        let most = cells.values().max().unwrap();
        assert!(*most <= 2, "seed {seed}: {most} in one block");
    }
}
