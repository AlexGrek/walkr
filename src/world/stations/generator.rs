//! Places the stations and the server. Pure data, seeded, run after the map is built.

use std::cmp::Reverse;
use std::collections::VecDeque;

use bevy::{platform::collections::HashMap, prelude::*};
use rand::{RngExt, SeedableRng, rngs::StdRng};

use super::{CAB_DEPTH, CAB_WIDTH, Kind, Station, Stations};
use crate::world::{
    map::{
        DIRECTIONS, Ground, HyperMap, LEVEL, SUBHEIGHT_SIZE, SUBHEIGHTS, THICKNESS, TILE_SIZE,
        Tile, WALL_HEIGHT,
    },
    mode::Mode,
    structure::Structure,
};

/// How far a monorail cab rides along the rim to wait out of sight, in tiles.
const RAIL_TILES: i32 = 16;
/// Each further station is drawn from this many of the sites farthest from those chosen.
const BEST: usize = 3;

/// Lowest and highest corner tiles (both inclusive), bottom and top in subheights, as in
/// `Structure::reserved`.
type Volume = (IVec2, IVec2, i32, i32);

/// A place a station may dock, with every kind that fits there.
struct Site {
    front: IVec2,
    out: IVec2,
    height: i32,
    fits: Vec<Fit>,
}

/// One kind of station at a site: where its cab waits, and the space it needs.
#[derive(Clone, Copy)]
struct Fit {
    kind: Kind,
    away: Vec3,
    shaft: (i32, i32),
    /// The cab's columns and margin over its whole travel, then the doorway on the rim.
    volumes: [Volume; 2],
}

/// Also reserves the space of the cabs, shafts, rails and the server in `structure`, so that the
/// pipes, the power grid and the props keep out of it.
pub fn generate(map: &HyperMap, structure: &mut Structure, mode: Mode, seed: u64) -> Stations {
    // Its own stream, so the stations never change the layout of a seed.
    let mut rng = StdRng::seed_from_u64(seed ^ 0x57A7_0000);
    let mut sites = sites(map, structure, mode);
    let spawn = path_lengths(map, structure, IVec2::ZERO, 0);
    let Some(arrival) = (0..sites.len()).min_by_key(|&i| from_spawn(&spawn, &sites[i])) else {
        return Stations::default();
    };
    sites.swap(0, arrival);
    let (front, height) = (sites[0].front, sites[0].height);
    let steps = path_lengths(map, structure, front, height);
    sites.retain(|site| steps.contains_key(&(site.front, site.height)));

    let total = rng.random_range(2..=6);
    let mut chosen: Vec<(Station, [Volume; 2])> = Vec::new();
    let mut next = Some(0);
    while let Some(i) = next {
        let site = sites.swap_remove(i);
        let fits: Vec<Fit> = site
            .fits
            .into_iter()
            .filter(|fit| !clashes(&chosen, &fit.volumes))
            .collect();
        let fit = fits[rng.random_range(0..fits.len())];
        let docked = !chosen.is_empty() && rng.random_bool(0.5);
        let station = Station {
            kind: fit.kind,
            front: site.front,
            out: site.out,
            height: site.height,
            away: fit.away,
            shaft: fit.shaft,
            docked,
        };
        chosen.push((station, fit.volumes));
        if chosen.len() == total {
            break;
        }
        // The sites that still fit, farthest from every chosen station first.
        let mut spread: Vec<(i64, usize)> = (0..sites.len())
            .filter(|&i| {
                sites[i]
                    .fits
                    .iter()
                    .any(|fit| !clashes(&chosen, &fit.volumes))
            })
            .map(|i| {
                let site = &sites[i];
                let near = chosen
                    .iter()
                    .map(|(s, _)| distance(s.front, s.height, site.front, site.height));
                (near.min().unwrap_or(0), i)
            })
            .collect();
        spread.sort_by_key(|&(near, i)| (Reverse(near), i));
        spread.truncate(BEST);
        next = (!spread.is_empty()).then(|| spread[rng.random_range(0..spread.len())].1);
    }

    let server = server_spots(map, structure, &steps, &chosen)
        .into_iter()
        .min_by_key(|&(at, h, _)| Reverse(distance(front, height, at, h)))
        .map(|(at, h, _)| (at, h));
    for &(from, to, low, high) in chosen.iter().flat_map(|(_, volumes)| volumes) {
        structure.reserve(from, to, low, high);
    }
    if let Some((at, h)) = server {
        structure.reserve(at, at, h, h + WALL_HEIGHT);
    }
    Stations {
        list: chosen.into_iter().map(|(station, _)| station).collect(),
        server,
    }
}

/// Every place a station fits, in a fixed order.
fn sites(map: &HyperMap, structure: &Structure, mode: Mode) -> Vec<Site> {
    let mut tiles: Vec<_> = map.tiles().collect();
    // The map is a hash map; sort so that the seed alone decides the result.
    tiles.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));
    let heights = tiles.iter().map(|(_, tile)| tile.height);
    let (Some(lowest), Some(highest)) = (heights.clone().min(), heights.max()) else {
        return Vec::new();
    };
    // A ground city's shafts stand on the ground.
    let bottom = if mode == Mode::Ground {
        0
    } else {
        lowest - LEVEL
    };
    let shaft = (bottom, highest + LEVEL + WALL_HEIGHT);
    tiles
        .iter()
        .flat_map(|&(at, tile)| DIRECTIONS.map(|out| (at, tile.height, out)))
        .filter_map(|(front, height, out)| site(map, structure, mode, shaft, front, out, height))
        .collect()
}

/// The station that may dock beyond the rim tile `front`, facing back along `-out`.
fn site(
    map: &HyperMap,
    structure: &Structure,
    mode: Mode,
    shaft: (i32, i32),
    front: IVec2,
    out: IVec2,
    height: i32,
) -> Option<Site> {
    let along = out.perp();
    // In a ground city, the ground platform goes on past a square on the ground.
    // shortcut: such a cab may stand on open ground or a level-0 street, which then has a cab in it;
    // fine while the ground is open all round, revisit if level 0 gets walls or narrow ways.
    let on_ground = mode == Mode::Ground && height == 0;
    for k in -1..=1 {
        let rim = front + along * k;
        let tile = map
            .column(rim)
            .iter()
            .copied()
            .find(|t| t.height == height)?;
        let inner = map.walkable(rim, tile, -out)?;
        let beyond = map.joined(rim, tile, out);
        if tile.ground != Ground::Paving
            || tile.stairs.is_some()
            || tile.walls.contains(&true)
            || map.is_doorway(rim, height)
            || inner.stairs.is_some()
            || inner.height != height
            || beyond.is_some_and(|t| !on_ground || t.ground == Ground::Paving)
            || structure.fills(rim, height, height + WALL_HEIGHT)
            || structure.fills(rim - out, height, height + WALL_HEIGHT)
        {
            return None;
        }
    }
    let doorway = volume(front - along, front + along, height, height + WALL_HEIGHT);
    // The cab's columns from `first` to `last` along the rim, with the margin behind them.
    let columns = |first: i32, last: i32, low: i32, high: i32| {
        let far = out * (CAB_DEPTH + 1);
        volume(
            front + along * first + out,
            front + along * last + far,
            low,
            high,
        )
    };
    let side = CAB_WIDTH / 2 + 1;
    let mut fits = Vec::new();

    // The cab, floor and roof included, must stay in the shaft where it waits.
    let inside =
        |offset: i32| shaft.0 < height + offset && height + offset + WALL_HEIGHT <= shaft.1;
    let shaft_volume = columns(-side, side, shaft.0, shaft.1);
    let offset = [2 * LEVEL, -2 * LEVEL, LEVEL, -LEVEL]
        .into_iter()
        .find(|&o| inside(o));
    if let Some(offset) = offset
        && free(map, structure, shaft_volume)
    {
        fits.push(Fit {
            kind: Kind::Elevator,
            away: Vec3::Y * offset as f32 * SUBHEIGHT_SIZE,
            shaft,
            volumes: [shaft_volume, doorway],
        });
    }

    // Only floating cities may have things hanging in the air.
    if mode == Mode::Floating {
        // From under the cab's floor to over the rail above its roof.
        let (low, high) = (height - THICKNESS - SUBHEIGHTS, height + 4 * SUBHEIGHTS);
        let rail = [1, -1].into_iter().find_map(|way| {
            let ride = way * RAIL_TILES;
            let rail = columns(-side + ride.min(0), side + ride.max(0), low, high);
            free(map, structure, rail).then_some((ride, rail))
        });
        if let Some((ride, volume)) = rail {
            let away = (along * ride).as_vec2() * TILE_SIZE;
            fits.push(Fit {
                kind: Kind::Monorail,
                away: Vec3::new(away.x, 0.0, away.y),
                shaft: (0, 0),
                volumes: [volume, doorway],
            });
        }
    }
    (!fits.is_empty()).then_some(Site {
        front,
        out,
        height,
        fits,
    })
}

/// The volume between two corner tiles in any order.
fn volume(a: IVec2, b: IVec2, low: i32, high: i32) -> Volume {
    (a.min(b), a.max(b), low, high)
}

/// Whether no tile, wall, door or member takes up any of the volume.
fn free(map: &HyperMap, structure: &Structure, (from, to, low, high): Volume) -> bool {
    (from.y..=to.y)
        .flat_map(|y| (from.x..=to.x).map(move |x| IVec2::new(x, y)))
        .all(|at| {
            !structure.fills(at, low, high)
                && map.column(at).iter().all(|&tile| {
                    let (bottom, top) = span(map, at, tile);
                    top <= low || high <= bottom
                })
        })
}

/// Bottom and top of everything a tile holds, in subheights: its slab, its walls and its door.
/// The ground of a ground city tops out at 0, so a shaft may stand on it.
fn span(map: &HyperMap, at: IVec2, tile: Tile) -> (i32, i32) {
    let surface = tile
        .corner_height(IVec2::ZERO)
        .max(tile.corner_height(IVec2::ONE));
    let walled = tile.walls.contains(&true) || map.is_doorway(at, tile.height);
    let top = surface + if walled { WALL_HEIGHT } else { 0 };
    (tile.bottom(), top)
}

fn overlap((a0, a1, al, ah): Volume, (b0, b1, bl, bh): Volume) -> bool {
    a0.cmple(b1).all() && b0.cmple(a1).all() && al < bh && bl < ah
}

/// Whether any of the volumes overlaps one of a chosen station.
fn clashes(chosen: &[(Station, [Volume; 2])], volumes: &[Volume]) -> bool {
    chosen
        .iter()
        .flat_map(|(_, taken)| taken)
        .any(|&taken| volumes.iter().any(|&v| overlap(taken, v)))
}

/// Squared straight-line distance in tenths of a tile, with height in the same units: a layer is as
/// high as a tile is wide.
fn distance(a: IVec2, ah: i32, b: IVec2, bh: i32) -> i64 {
    ((a - b) * SUBHEIGHTS)
        .extend(ah - bh)
        .as_i64vec3()
        .length_squared()
}

/// How far a site is from the spawn point: on foot first, so the player usually arrives on the
/// spawn square, then in a straight line, for maps where spawn has no tile.
fn from_spawn(spawn: &HashMap<(IVec2, i32), u32>, site: &Site) -> (u32, i64) {
    let steps = spawn.get(&(site.front, site.height)).copied();
    (
        steps.unwrap_or(u32::MAX),
        distance(IVec2::ZERO, 0, site.front, site.height),
    )
}

/// Steps along `HyperMap::walkable` from a tile to every tile it reaches, by column and height.
/// Supports block the way, as in the generator's own reachability test.
fn path_lengths(
    map: &HyperMap,
    structure: &Structure,
    at: IVec2,
    height: i32,
) -> HashMap<(IVec2, i32), u32> {
    let mut steps = HashMap::new();
    let Some(&start) = map.column(at).iter().find(|t| t.height == height) else {
        return steps;
    };
    steps.insert((at, height), 0);
    let mut open = VecDeque::from([(at, start, 0)]);
    while let Some((at, tile, n)) = open.pop_front() {
        for step in DIRECTIONS {
            if let Some(next) = map.walkable(at, tile, step)
                && !structure.fills(at + step, next.height, next.height + 1)
                && !steps.contains_key(&(at + step, next.height))
            {
                steps.insert((at + step, next.height), n + 1);
                open.push_back((at + step, next, n + 1));
            }
        }
    }
    steps
}

/// Where the server may stand, with its path length: reachable flat paving that can be walked all
/// round and lies outside the stations, at least two thirds of the longest such walk away. Sorted.
fn server_spots(
    map: &HyperMap,
    structure: &Structure,
    steps: &HashMap<(IVec2, i32), u32>,
    chosen: &[(Station, [Volume; 2])],
) -> Vec<(IVec2, i32, u32)> {
    let mut spots: Vec<(IVec2, i32, u32)> = steps
        .iter()
        .map(|(&(at, h), &n)| (at, h, n))
        .filter(|&(at, h, _)| {
            let plain = |at: IVec2| {
                map.column(at)
                    .iter()
                    .any(|t| t.height == h && t.stairs.is_none() && !t.walls.contains(&true))
                    && !structure.fills(at, h, h + WALL_HEIGHT)
            };
            map.column(at)
                .iter()
                .any(|t| t.height == h && t.ground == Ground::Paving)
                && !map.is_doorway(at, h)
                && (-1..=1).all(|y| (-1..=1).all(|x| plain(at + IVec2::new(x, y))))
                && !clashes(chosen, &[(at, at, h, h + WALL_HEIGHT)])
        })
        .collect();
    spots.sort_by_key(|&(at, h, _)| (at.x, at.y, h));
    let longest = spots.iter().map(|spot| spot.2).max().unwrap_or(0);
    spots.retain(|spot| spot.2 * 3 >= longest * 2);
    spots
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{build, generator::BLOCK, pipes, power};

    const SEEDS: std::ops::Range<u64> = 0..20;

    struct City {
        name: String,
        mode: Mode,
        seed: u64,
        map: HyperMap,
        /// As the map generator left it.
        bare: Structure,
        /// With the stations' space reserved.
        structure: Structure,
        stations: Stations,
    }

    fn cities() -> impl Iterator<Item = City> {
        Mode::ALL.into_iter().flat_map(|mode| {
            SEEDS.map(move |seed| {
                let (map, bare) = build(seed, mode);
                let mut structure = build(seed, mode).1;
                let stations = generate(&map, &mut structure, mode, seed);
                City {
                    name: format!("seed {seed} {mode:?}"),
                    mode,
                    seed,
                    map,
                    bare,
                    structure,
                    stations,
                }
            })
        })
    }

    fn inside((from, to, low, high): Volume, point: Vec3) -> bool {
        let at = (point.xz() / TILE_SIZE).floor().as_ivec2();
        let y = point.y / SUBHEIGHT_SIZE;
        at == at.clamp(from, to) && low as f32 <= y && y < high as f32
    }

    #[test]
    fn stations_are_apart_reachable_and_clear() {
        let mut counts = Vec::new();
        for city in cities() {
            let City {
                name, map, bare, ..
            } = &city;
            let list = &city.stations.list;
            assert!((2..=6).contains(&list.len()), "{name}: {}", list.len());

            let arrival = list[0];
            assert!(!arrival.docked, "{name}");
            let spawn = path_lengths(map, bare, IVec2::ZERO, 0);
            let sites = sites(map, bare, city.mode);
            let nearest = sites.iter().map(|site| from_spawn(&spawn, site)).min();
            let steps = spawn[&(arrival.front, arrival.height)];
            let key = (
                steps,
                distance(IVec2::ZERO, 0, arrival.front, arrival.height),
            );
            assert_eq!(nearest, Some(key), "{name}");
            // Within a spawn square's reach of the spawn point, at its height.
            let on_spawn = arrival.height == 0 && steps <= 12;
            counts.push((city.mode, list.len(), on_spawn));
            let steps = path_lengths(map, bare, arrival.front, arrival.height);
            for station in list {
                assert!(
                    steps.contains_key(&(station.front, station.height)),
                    "{name}"
                );
                let monorail = station.kind == Kind::Monorail;
                assert!(!monorail || city.mode == Mode::Floating, "{name}");
                if !monorail {
                    let (low, high) = station.shaft;
                    let waits = station.height + (station.away.y / SUBHEIGHT_SIZE).round() as i32;
                    assert!(
                        low < waits && waits + WALL_HEIGHT <= high,
                        "{name}: {station:?}"
                    );
                    assert!(station.away.y.abs() >= LEVEL as f32 * SUBHEIGHT_SIZE - 1e-3);
                }
            }

            let reserved = &city.structure.reserved;
            assert_eq!(reserved.len(), 2 * list.len() + 1, "{name}");
            for (i, &a) in reserved.iter().enumerate() {
                assert!(free(map, bare, a), "{name}: {a:?} is taken");
                for &b in &reserved[..i] {
                    assert!(!overlap(a, b), "{name}: {a:?} {b:?}");
                }
            }
        }
        for mode in Mode::ALL {
            let counts: Vec<_> = counts.iter().filter(|c| c.0 == mode).collect();
            let on_spawn = counts.iter().filter(|c| c.2).count();
            let mut sizes: Vec<usize> = counts.iter().map(|c| c.1).collect();
            sizes.sort();
            let (min, median) = (sizes[0], sizes[sizes.len() / 2]);
            println!("{mode:?}: stations min {min} median {median}, {on_spawn} arrive at spawn");
        }
    }

    #[test]
    fn the_server_is_far_and_reachable() {
        let mut far = Vec::new();
        for city in cities() {
            let City {
                name, map, bare, ..
            } = &city;
            let arrival = city.stations.list[0];
            let (at, h) = city.stations.server.expect(name);
            let steps = path_lengths(map, bare, arrival.front, arrival.height);
            let path = steps[&(at, h)];
            let straight =
                (distance(arrival.front, arrival.height, at, h) as f32).sqrt() / SUBHEIGHTS as f32;
            far.push((city.mode, straight, path));
            assert!(straight >= (2 * BLOCK) as f32, "{name}: {straight} tiles");
            assert!(
                path as f32 >= straight,
                "{name}: {path} steps, {straight} tiles"
            );
            let chosen: Vec<_> = Vec::new();
            let longest = server_spots(map, bare, &steps, &chosen)
                .iter()
                .map(|spot| spot.2)
                .max();
            assert!(
                longest.is_some_and(|longest| path * 3 >= longest * 2),
                "{name}"
            );
        }
        for mode in Mode::ALL {
            let far: Vec<_> = far.iter().filter(|f| f.0 == mode).collect();
            let mut straight: Vec<f32> = far.iter().map(|f| f.1).collect();
            let mut path: Vec<u32> = far.iter().map(|f| f.2).collect();
            straight.sort_by(f32::total_cmp);
            path.sort();
            let (n, mid) = (far.len(), far.len() / 2);
            println!(
                "{mode:?} server: {n} cities, straight min {:.0} median {:.0}, path min {} median {}",
                straight[0], straight[mid], path[0], path[mid]
            );
        }
    }

    #[test]
    fn the_seed_decides() {
        for mode in Mode::ALL {
            let map = build(3, mode).0;
            let run = || {
                let mut structure = build(3, mode).1;
                let stations = generate(&map, &mut structure, mode, 3);
                (stations.list, stations.server, structure)
            };
            assert_eq!(run(), run());
        }
    }

    #[test]
    fn pipes_and_power_keep_out() {
        for city in cities().filter(|city| city.seed % 4 == 0) {
            let City {
                name,
                map,
                structure,
                seed,
                ..
            } = &city;
            let pipes = pipes::generator::generate(map, structure, *seed);
            let power = power::generator::generate(map, structure, &pipes, *seed);
            for &volume in &structure.reserved {
                for cell in pipes.0.keys() {
                    let (at, low) = (cell.truncate(), cell.z * SUBHEIGHTS);
                    let pipe = (at, at, low, low + SUBHEIGHTS);
                    assert!(!overlap(volume, pipe), "{name}: pipe {cell} in {volume:?}");
                }
                for fixture in &power.fixtures {
                    let point = fixture.transform.translation;
                    let kind = fixture.kind;
                    assert!(!inside(volume, point), "{name}: {kind:?} in {volume:?}");
                }
                for wire in &power.wires {
                    let clear = (0..=32).all(|i| !inside(volume, wire.point(i as f32 / 32.0)));
                    assert!(clear, "{name}: {wire:?} in {volume:?}");
                }
            }
        }
    }
}
