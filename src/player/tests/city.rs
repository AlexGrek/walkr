//! Walks the real player through the generated city.

use std::{
    collections::{HashSet, VecDeque},
    ops::RangeInclusive,
    thread,
};

use bevy::ecs::schedule::SingleThreadedExecutor;

use super::*;
use crate::world::{
    WorldPlugin,
    map::{Ground, HyperMap, LEVEL, STAIRS_RISE, SUBHEIGHT_SIZE, TILE_SIZE, Tile},
};

/// A fixed city, so that the tours are the same on every run.
const SEED: u64 = 0x5EED;
const LEVELS: RangeInclusive<i32> = -2..=2;
const TARGETS_PER_LEVEL: usize = 3;
const STEPS: [IVec2; 4] = [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y];

type Place = (IVec2, Tile);

/// Every place reachable from spawn, nearest first, with the index of the place before it.
fn reachable(map: &HyperMap) -> Vec<(Place, usize)> {
    let spawn = *map
        .column(IVec2::ZERO)
        .iter()
        .find(|tile| tile.height == 0)
        .expect("no tile at spawn");
    let mut places = vec![((IVec2::ZERO, spawn), 0)];
    let mut seen = HashSet::from([(IVec2::ZERO, 0)]);
    let mut open = VecDeque::from([0]);
    while let Some(index) = open.pop_front() {
        let (at, tile) = places[index].0;
        for step in STEPS {
            if let Some(next) = map.joined(at, tile, step)
                && seen.insert((at + step, next.height))
            {
                open.push_back(places.len());
                places.push(((at + step, next), index));
            }
        }
    }
    places
}

fn is_platform_centre(map: &HyperMap, (at, tile): Place) -> bool {
    let paving = |step: IVec2| {
        (1..)
            .take_while(|&i| map.column(at + step * i).contains(&tile))
            .count()
    };
    tile.ground == Ground::Paving
        && paving(IVec2::X) == paving(IVec2::NEG_X)
        && paving(IVec2::Y) == paving(IVec2::NEG_Y)
}

/// Routes from spawn to the farthest platform centres of a level.
fn routes(map: &HyperMap, level: i32) -> Vec<Vec<Place>> {
    let places = reachable(map);
    (0..places.len())
        .rev()
        .filter(|&i| {
            let place = places[i].0;
            (place.1.height + LEVEL / 2).div_euclid(LEVEL) == level
                && is_platform_centre(map, place)
        })
        .take(TARGETS_PER_LEVEL)
        .map(|mut i| {
            let mut route = vec![places[i].0];
            while i != 0 {
                i = places[i].1;
                route.push(places[i].0);
            }
            route.reverse();
            route
        })
        .collect()
}

fn walk_to(app: &mut App, (at, tile): Place) {
    let target = (at.as_vec2() + 0.5) * TILE_SIZE;
    for _ in 0..64 {
        let offset = target - position(app).xz();
        if offset.length() < 0.3 {
            let feet = position(app).y - HEIGHT / 2.0;
            let rise = tile.stairs.map_or(0, |_| STAIRS_RISE);
            let low = tile.height as f32 * SUBHEIGHT_SIZE - 0.05;
            let high = (tile.height + rise) as f32 * SUBHEIGHT_SIZE + 0.12;
            assert!((low..high).contains(&feet), "feet at {feet}: {at} {tile:?}");
            return;
        }
        let mut angles = app.world_mut().query::<&mut LookAngles>();
        angles.single_mut(app.world_mut()).unwrap().yaw = (-offset.x).atan2(-offset.y);
        app.update();
    }
    panic!("stuck at {} before {at} {tile:?}", position(app));
}

fn tour(level: i32) {
    let mut app = empty_app();
    app.init_asset::<StandardMaterial>()
        .add_plugins(WorldPlugin { seed: SEED });
    app.finish();
    // The tours already run in parallel; spreading tiny systems over threads only slows them down.
    for (_, schedule) in app.world_mut().resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(SingleThreadedExecutor::new());
    }
    run(&mut app, 64);

    let routes = routes(app.world().resource::<HyperMap>(), level);
    assert_eq!(routes.len(), TARGETS_PER_LEVEL, "level {level}");
    walk(&mut app, 1.0);
    for route in &routes {
        for &place in route.iter().chain(route.iter().rev()) {
            walk_to(&mut app, place);
        }
    }
    let tiles: usize = routes.iter().map(|route| 2 * route.len()).sum();
    println!("level {level}: {tiles} tiles");
}

#[test]
fn walks_all_over_the_city_and_back() {
    // A panic in any of the threads fails the test when the scope ends.
    thread::scope(|scope| {
        for level in LEVELS {
            scope.spawn(move || tour(level));
        }
    });
}
