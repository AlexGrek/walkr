//! Random pipelines: walks through the grid of cells that turn now and then, and sometimes run as a
//! pair. They keep overhead, out of the way of the player, except where they go straight through.

use bevy::prelude::*;
use rand::{RngExt, SeedableRng, rngs::StdRng};

use super::{DIRS, Pipe, PipeMap};
use crate::world::map::{Ground, HyperMap, STAIRS_RISE, SUBHEIGHTS, WALL_HEIGHT};
use crate::world::structure::Structure;

/// Pipelines to build, and random starts tried for them. Many starts fail or come out too short.
const PIPELINES: usize = 60;
const ATTEMPTS: u32 = 1000;
/// Far more of them fail where a pipeline must be held by a platform.
const HELD_ATTEMPTS: u32 = 10_000;
/// That many for each of these tiles in the map, rounded down, but for one at least.
const TILES: usize = 12_000;
const MIN_CELLS: usize = 4;
const MAX_CELLS: usize = 30;
const TURN_CHANCE: f64 = 0.2;
const PAIR_CHANCE: f64 = 0.3;
/// Space above a surface that stays clear, so a standing player never touches a pipe: the player's
/// height, which is also the height of a cell's lower pipes above its floor.
const HEADROOM: i32 = 2 * SUBHEIGHTS;
/// Tiles around spawn where no pipe reaches the ground.
const SPAWN_CLEARANCE: i32 = 2;

#[derive(PartialEq)]
enum Cell {
    /// Overhead: pipes may run any way, even through the top of a wall.
    Free,
    /// Inside a platform or in the headroom above one: pipes may only pass straight up or down.
    /// Only for flat, wall-free paving, so a post never blocks stairs, a street or a door.
    Post,
    Blocked,
}

fn cell(map: &HyperMap, structure: &Structure, at: IVec3) -> Cell {
    let column = at.truncate();
    let (low, high) = (at.z * SUBHEIGHTS, (at.z + 1) * SUBHEIGHTS);
    if structure.fills(column, low, high) {
        return Cell::Blocked;
    }
    let mut cell = Cell::Free;
    for tile in map.column(column) {
        let top = tile.height + tile.stairs.map_or(0, |_| STAIRS_RISE);
        let door = map.is_doorway(column, tile.height);
        let headroom = if door { WALL_HEIGHT } else { HEADROOM };
        if tile.bottom() >= high || low >= top + headroom {
            continue;
        }
        if door
            || tile.stairs.is_some()
            || tile.walls != [false; 4]
            || tile.ground != Ground::Paving
            || column.abs().max_element() <= SPAWN_CLEARANCE
        {
            return Cell::Blocked;
        }
        cell = Cell::Post;
    }
    cell
}

pub fn generate(map: &HyperMap, structure: &Structure, seed: u64) -> PipeMap {
    let mut rng = StdRng::seed_from_u64(seed ^ 0x91FE_0000);
    // The map is a hash map; sort so that the seed alone decides the result.
    let mut tiles: Vec<_> = map.tiles().collect();
    tiles.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));
    let mut pipes = PipeMap::default();
    let mut built = 0;
    // Nothing hangs in the air in a city that stands on something.
    let must_be_held = !structure.members.is_empty();
    let attempts = if must_be_held {
        HELD_ATTEMPTS
    } else {
        ATTEMPTS
    };
    let scale = (tiles.len() / TILES).max(1);
    for _ in 0..attempts as usize * scale {
        if built == PIPELINES * scale || tiles.is_empty() {
            break;
        }
        let (at, tile) = tiles[rng.random_range(0..tiles.len())];
        // Start in the first cell clear of the tile's headroom, or a little higher.
        let floor = tile.height + tile.stairs.map_or(0, |_| STAIRS_RISE) + HEADROOM;
        let layer = floor.div_euclid(SUBHEIGHTS) + 1 + rng.random_range(0..=3);
        let stack = rng
            .random_bool(PAIR_CHANCE)
            .then(|| [IVec3::X, IVec3::Y][rng.random_range(0..2)]);
        let path = walk(&mut rng, map, structure, &pipes, at.extend(layer), stack);
        let held = !must_be_held || path.iter().any(|&at| in_slab(map, at));
        if path.len() >= MIN_CELLS && held {
            built += 1;
            lay(&mut pipes, &path, stack);
        }
    }
    pipes
}

/// Whether a platform's slab passes through the cell, and so holds the pipe in it.
fn in_slab(map: &HyperMap, at: IVec3) -> bool {
    let (low, high) = (at.z * SUBHEIGHTS, (at.z + 1) * SUBHEIGHTS);
    map.column(at.truncate())
        .iter()
        .any(|tile| tile.height > low && tile.height - tile.thickness < high)
}

/// The cells of one pipeline, from `start`, which may come out empty. A pair turns only in the plane
/// across its stacking axis.
fn walk(
    rng: &mut StdRng,
    map: &HyperMap,
    structure: &Structure,
    pipes: &PipeMap,
    start: IVec3,
    stack: Option<IVec3>,
) -> Vec<IVec3> {
    let cell = |at| cell(map, structure, at);
    if cell(start) != Cell::Free || pipes.0.contains_key(&start) {
        return Vec::new();
    }
    let dirs: Vec<IVec3> = DIRS
        .into_iter()
        .filter(|&dir| stack.is_none_or(|stack| dir.dot(stack) == 0))
        .collect();
    let mut dir = dirs[rng.random_range(0..dirs.len())];
    let mut path = vec![start];
    for _ in 0..rng.random_range(MIN_CELLS..=MAX_CELLS) {
        let here = path[path.len() - 1];
        // Posts only go straight, so the turns happen in the open.
        if cell(here) == Cell::Free && rng.random_bool(TURN_CHANCE) {
            let turns: Vec<_> = dirs.iter().filter(|turn| turn.dot(dir) == 0).collect();
            dir = *turns[rng.random_range(0..turns.len())];
        }
        let next = here + dir;
        let room = !pipes.0.contains_key(&next) && !path.contains(&next);
        let fits = match cell(next) {
            Cell::Free => true,
            Cell::Post => dir.z != 0,
            Cell::Blocked => false,
        };
        if !(room && fits) {
            break;
        }
        path.push(next);
    }
    // A pipeline ends in the open, not halfway through a platform.
    while path.last().is_some_and(|&end| cell(end) != Cell::Free) {
        path.pop();
    }
    path
}

/// Each cell joins the one before it and the one after it; the two ends get one port.
fn lay(pipes: &mut PipeMap, path: &[IVec3], stack: Option<IVec3>) {
    for (i, &at) in path.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| path[i] - at);
        let after = path.get(i + 1).map(|&next| next - at);
        let ports = before.into_iter().chain(after).collect();
        pipes.0.insert(at, Pipe { ports, stack });
    }
}

#[cfg(test)]
mod tests {
    use bevy::platform::collections::HashSet;

    use super::*;
    use crate::world::{Mode, build};

    const SEEDS: std::ops::Range<u64> = 0..20;

    /// The seeds take turns through the modes.
    fn pipes(seed: u64) -> (HyperMap, Structure, PipeMap) {
        let (map, structure) = build(seed, Mode::ALL[seed as usize % 3]);
        let pipes = generate(&map, &structure, seed);
        (map, structure, pipes)
    }

    #[test]
    fn the_seed_decides() {
        let (map, structure) = build(1, Mode::Floating);
        let pipes = |seed| generate(&map, &structure, seed);
        assert!(pipes(1) == pipes(1));
        assert!(pipes(1) != pipes(2));
    }

    #[test]
    fn pipelines_are_joined_up() {
        for seed in SEEDS {
            let (.., pipes) = pipes(seed);
            for (&at, pipe) in &pipes.0 {
                for &port in &pipe.ports {
                    let other = &pipes.0[&(at + port)];
                    assert!(other.ports.contains(&-port), "seed {seed}, cell {at}");
                    assert_eq!(other.stack, pipe.stack, "seed {seed}, cell {at}");
                }
            }
        }
    }

    #[test]
    fn platforms_hold_every_pipeline_of_a_supported_city() {
        for seed in SEEDS {
            let (map, structure, pipes) = pipes(seed);
            if structure.members.is_empty() {
                continue;
            }
            let mut left: HashSet<IVec3> = pipes.0.keys().copied().collect();
            let mut pipelines = 0;
            while let Some(&start) = left.iter().next() {
                left.remove(&start);
                let (mut open, mut held) = (vec![start], false);
                while let Some(at) = open.pop() {
                    held |= in_slab(&map, at);
                    let next = pipes.0[&at].ports.iter().map(|&port| at + port);
                    open.extend(next.filter(|next| left.remove(next)));
                }
                assert!(held, "seed {seed}: loose pipeline at {start}");
                pipelines += 1;
            }
            assert!(pipelines >= PIPELINES / 2, "seed {seed}: {pipelines}");
        }
    }

    #[test]
    fn only_the_open_air_has_turns_and_pairs_stay_in_their_plane() {
        let (mut posts, mut pairs, mut cells) = (0, 0, 0);
        for seed in SEEDS {
            let (map, structure, pipes) = pipes(seed);
            for (&at, pipe) in &pipes.0 {
                cells += 1;
                pairs += pipe.stack.is_some() as usize;
                assert!(
                    pipe.ports
                        .iter()
                        .all(|&p| pipe.stack.is_none_or(|s| p.dot(s) == 0))
                );
                match cell(&map, &structure, at) {
                    Cell::Free => {}
                    Cell::Post => {
                        posts += 1;
                        assert!(
                            pipe.ports.iter().all(|p| p.z != 0),
                            "seed {seed}, cell {at}"
                        );
                    }
                    Cell::Blocked => panic!("seed {seed}: pipe in a blocked cell {at}"),
                }
            }
        }
        assert!(
            cells > 0 && pairs > 0 && posts > 0,
            "{cells} {pairs} {posts}"
        );
    }
}
