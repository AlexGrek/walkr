//! A seeded city of floating squares, linked by streets and stairs across five levels.

use bevy::prelude::*;
use rand::{RngExt, SeedableRng, rngs::StdRng};

use super::map::{Ground, HyperMap, LEVEL, STAIRS_RISE, SUBHEIGHTS, THICKNESS, Tile};

/// Squares sit on a grid of blocks, `-REACH..=REACH` on both axes and in levels.
const REACH: i32 = 2;
/// Leaves at least 9 tiles between neighbouring squares, enough to climb a whole level.
const BLOCK: i32 = 22;
const ATTEMPTS: u32 = 4000;
/// The city stops growing once every level has this many squares.
const SQUARES_PER_LEVEL: usize = 12;
const LOOP_CHANCE: f64 = 0.1;

struct Square {
    /// Block x, block y and level.
    node: IVec3,
    centre: IVec2,
    half: IVec2,
    height: i32,
}

impl Square {
    fn random(rng: &mut StdRng, node: IVec3) -> Self {
        let mut pair =
            |low, high| IVec2::new(rng.random_range(low..=high), rng.random_range(low..=high));
        let centre = node.truncate() * BLOCK + pair(-1, 1);
        let half = pair(3, 5);
        let height = node.z * LEVEL + rng.random_range(0..=1) * STAIRS_RISE;
        Self {
            node,
            centre,
            half,
            height,
        }
    }

    fn tiles(&self) -> impl Iterator<Item = (IVec2, Tile)> {
        let (low, high) = (self.centre - self.half, self.centre + self.half);
        let tile = Tile::flat(Ground::Paving, self.height);
        (low.y..=high.y).flat_map(move |y| (low.x..=high.x).map(move |x| (IVec2::new(x, y), tile)))
    }
}

pub fn generate(seed: u64) -> HyperMap {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut map = HyperMap::default();

    // The player spawns on this one, so it does not move.
    let mut spawn = Square::random(&mut rng, IVec3::ZERO);
    (spawn.centre, spawn.height) = (IVec2::ZERO, 0);
    for (at, tile) in spawn.tiles() {
        map.set(at, tile);
    }
    let mut squares = vec![spawn];

    for _ in 0..ATTEMPTS {
        let built = |level| squares.iter().filter(|s| s.node.z == level).count();
        if (-REACH..=REACH).all(|level| built(level) >= SQUARES_PER_LEVEL) {
            break;
        }
        let from = &squares[rng.random_range(0..squares.len())];
        let dir = [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y][rng.random_range(0..4)];
        let node = from.node + dir.extend(rng.random_range(-1..=1));
        if node.abs().max_element() > REACH {
            continue;
        }

        let old = squares.iter().find(|square| square.node == node);
        if old.is_some() && !rng.random_bool(LOOP_CHANCE) {
            continue;
        }
        let new = old.is_none().then(|| Square::random(&mut rng, node));
        let Some(to) = old.or(new.as_ref()) else {
            continue;
        };

        let mut tiles = street(&mut rng, from, to, dir);
        tiles.extend(new.iter().flat_map(Square::tiles));
        if tiles.iter().all(|&(at, tile)| fits(&map, at, tile)) {
            for (at, tile) in tiles {
                map.set(at, tile);
            }
            squares.extend(new);
        }
    }
    map
}

/// The tiles between the facing edges of two neighbouring squares, with stairs somewhere on the way.
fn street(rng: &mut StdRng, from: &Square, to: &Square, dir: IVec2) -> Vec<(IVec2, Tile)> {
    let (ground, half_width) =
        [(Ground::Asphalt, 2), (Ground::Cobble, 1), (Ground::Dirt, 1)][rng.random_range(0..3)];
    // Distances along `dir`; the street runs on the block centre line, which every square covers.
    let start = from.centre.dot(dir) + from.half.dot(dir.abs()) + 1;
    let length = to.centre.dot(dir) - to.half.dot(dir.abs()) - start;
    let side = dir.perp().abs();
    let line = from.node.truncate() * BLOCK * side;

    let climb = to.height - from.height;
    let steps = climb.abs() / STAIRS_RISE;
    debug_assert!(steps <= length, "no room for the stairs");
    let first = rng.random_range(0..=length - steps);

    let mut tiles = Vec::new();
    for i in 0..length {
        let climbed = (i - first).clamp(0, steps) * STAIRS_RISE * climb.signum();
        let mut tile = Tile::flat(ground, from.height + climbed);
        if (first..first + steps).contains(&i) {
            tile.stairs = Some(dir * climb.signum());
            // The height of stairs is that of their low edge.
            tile.height += STAIRS_RISE * climb.signum().min(0);
        }
        for w in -half_width..=half_width {
            tiles.push((dir * (start + i) + line + side * w, tile));
        }
    }
    tiles
}

/// Whether the tile keeps headroom to everything already in its column.
fn fits(map: &HyperMap, at: IVec2, tile: Tile) -> bool {
    map.column(at).iter().all(|&other| clear(tile, other))
}

/// Whether two tiles of one column leave room for the player, half as high again, between them.
fn clear(a: Tile, b: Tile) -> bool {
    let (low, high) = if a.height < b.height { (a, b) } else { (b, a) };
    let top = low.height + low.stairs.map_or(0, |_| STAIRS_RISE);
    high.height - THICKNESS - top >= 3 * SUBHEIGHTS
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::platform::collections::HashSet;

    const SEEDS: std::ops::Range<u64> = 0..50;

    fn sorted(map: &HyperMap) -> Vec<(IVec2, Tile)> {
        let mut tiles: Vec<_> = map.tiles().collect();
        tiles.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));
        tiles
    }

    fn spawn_tile(map: &HyperMap) -> Tile {
        *map.column(IVec2::ZERO)
            .iter()
            .find(|tile| tile.height == 0)
            .expect("no tile at spawn")
    }

    #[test]
    fn every_tile_is_reachable_from_spawn() {
        for seed in SEEDS {
            let map = generate(seed);
            let mut seen = HashSet::new();
            let mut open = vec![(IVec2::ZERO, spawn_tile(&map))];
            seen.insert((IVec2::ZERO, 0));
            while let Some((at, tile)) = open.pop() {
                for step in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                    if let Some(next) = map.joined(at, tile, step)
                        && seen.insert((at + step, next.height))
                    {
                        open.push((at + step, next));
                    }
                }
            }
            assert_eq!(seen.len(), map.tiles().count(), "seed {seed}");
        }
    }

    #[test]
    fn all_levels_are_built_and_the_seed_decides() {
        for seed in SEEDS {
            let map = generate(seed);
            spawn_tile(&map);
            for level in -REACH..=REACH {
                let paving = map
                    .tiles()
                    .filter(|(_, t)| t.ground == Ground::Paving)
                    .filter(|(_, t)| t.height.div_euclid(LEVEL) == level)
                    .count();
                assert!(paving >= 200, "seed {seed} level {level}: {paving}");
            }
            assert_eq!(sorted(&map), sorted(&generate(seed)), "seed {seed}");
            assert_ne!(sorted(&map), sorted(&generate(seed + 1)), "seed {seed}");
        }
    }

    #[test]
    fn there_is_headroom_everywhere() {
        for seed in SEEDS {
            let map = generate(seed);
            for (at, _) in map.tiles() {
                let column = map.column(at);
                for (i, &a) in column.iter().enumerate() {
                    for &b in &column[i + 1..] {
                        assert!(clear(a, b), "seed {seed} at {at}: {a:?} {b:?}");
                    }
                }
            }
        }
    }
}
