//! A seeded city of squares, linked by streets and stairs across five levels. The [`Mode`] decides
//! what holds them up.

use bevy::{platform::collections::HashSet, prelude::*};
use rand::{
    RngExt, SeedableRng,
    rngs::StdRng,
    seq::{IndexedRandom, index::sample},
};

use super::{
    doors::MODELS,
    map::{
        DIRECTIONS, Doorway, Ground, HyperMap, LEVEL, STAIRS_RISE, SUBHEIGHTS, Tile, WALL_HEIGHT,
        WallMaterial,
    },
    mode::Mode,
    structure::{GIANT_WALL, Street, Structure},
};

/// Distance between the centres of neighbouring blocks, which hold at most one square per level.
/// Leaves at least 9 tiles between neighbouring squares, enough to climb a whole level.
pub(super) const BLOCK: i32 = 22;
const ATTEMPTS: u32 = 4000;
/// The city stops growing once every level has this many squares.
const SQUARES_PER_LEVEL: usize = 12;
const LOOP_CHANCE: f64 = 0.1;
/// Random places tried for a room. Few squares have the space, so only some get one.
const ROOM_ATTEMPTS: u32 = 400;
/// Random places tried for a run of walls. Most are taken or too cramped.
const WALL_ATTEMPTS: u32 = 1000;
/// The ground platform spans the tiles `-GROUND_REACH..=GROUND_REACH`, past the outermost squares.
const GROUND_REACH: i32 = 2 * BLOCK + 10;
/// Thickness of the ground platform, in subheights.
const GROUND_THICKNESS: i32 = 3 * SUBHEIGHTS;

pub(super) struct Square {
    /// Block x, block y and level.
    pub node: IVec3,
    /// Corner tiles, both inclusive.
    pub low: IVec2,
    pub high: IVec2,
    pub height: i32,
}

impl Square {
    fn random(rng: &mut StdRng, mode: Mode, node: IVec3) -> Self {
        // Pylons need wider squares, see `structure::support`.
        let smallest = if mode == Mode::Wall { 4 } else { 3 };
        let mut pair =
            |low, high| IVec2::new(rng.random_range(low..=high), rng.random_range(low..=high));
        let centre = node.truncate() * BLOCK + pair(-1, 1);
        let half = pair(smallest, 5);
        let raised = match mode {
            Mode::Floating => true,
            // Anything higher would not fit under a pylon.
            Mode::Wall => false,
            Mode::Ground => node.z > 0,
        };
        let step = rng.random_range(0..=1) * STAIRS_RISE;
        let mut square = Self {
            node,
            low: centre - half,
            high: centre + half,
            height: node.z * LEVEL + if raised { step } else { 0 },
        };
        square.reach_wall(mode);
        square
    }

    /// The first row of blocks touches the giant wall.
    fn reach_wall(&mut self, mode: Mode) {
        if mode == Mode::Wall && self.node.y == 0 {
            self.low.y = GIANT_WALL;
        }
    }

    pub(super) fn tiles(&self) -> impl Iterator<Item = (IVec2, Tile)> {
        let (low, high) = (self.low, self.high);
        let tile = Tile::flat(Ground::Paving, self.height);
        (low.y..=high.y).flat_map(move |y| (low.x..=high.x).map(move |x| (IVec2::new(x, y), tile)))
    }
}

/// The floating city of a seed.
#[cfg(test)]
pub fn generate(seed: u64) -> HyperMap {
    build(seed, Mode::Floating).0
}

pub fn build(seed: u64, mode: Mode) -> (HyperMap, Structure) {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut map = HyperMap::default();
    let (first, last) = mode.blocks();

    // The player spawns on this one, so it does not move.
    let mut spawn = Square::random(&mut rng, mode, IVec3::ZERO);
    let half = (spawn.high - spawn.low) / 2;
    (spawn.low, spawn.high, spawn.height) = (-half, half, 0);
    spawn.reach_wall(mode);
    for (at, tile) in spawn.tiles() {
        map.set(at, tile);
    }
    let mut squares = vec![spawn];
    let mut streets = Vec::new();

    for _ in 0..ATTEMPTS {
        let built = |level| squares.iter().filter(|s| s.node.z == level).count();
        if (first.z..=last.z).all(|level| built(level) >= SQUARES_PER_LEVEL) {
            break;
        }
        let index = rng.random_range(0..squares.len());
        let from = &squares[index];
        let dir = DIRECTIONS[rng.random_range(0..4)];
        let node = from.node + dir.extend(rng.random_range(-1..=1));
        if node != node.clamp(first, last) {
            continue;
        }

        let old = squares.iter().position(|square| square.node == node);
        if old.is_some() && !rng.random_bool(LOOP_CHANCE) {
            continue;
        }
        let new = old.is_none().then(|| Square::random(&mut rng, mode, node));
        let Some(to) = old.map(|old| &squares[old]).or(new.as_ref()) else {
            continue;
        };

        let street = street(&mut rng, from, to, dir);
        let mut tiles = street.clone();
        tiles.extend(new.iter().flat_map(Square::tiles));
        if tiles.iter().all(|&(at, tile)| fits(&map, at, tile)) {
            for (at, tile) in tiles {
                map.set(at, tile);
            }
            streets.push(Street {
                tiles: street.len(),
                ends: [index, old.unwrap_or(squares.len())],
            });
            squares.extend(new);
        }
    }
    if mode == Mode::Ground {
        lay_ground(&mut map);
    }
    let structure = Structure::support(mode, &squares, &streets);
    // Its own random stream, so that looks never change the layout of a seed.
    let mut looks = StdRng::seed_from_u64(seed ^ 0x3A7E_0000);
    build_walls(&mut rng, &mut looks, &mut map, &structure);
    (map, structure)
}

/// The ground platform: dirt wherever there is headroom for it. What is too low to walk under, such
/// as the foot of a stairway, becomes solid down to the ground.
fn lay_ground(map: &mut HyperMap) {
    for y in -GROUND_REACH..=GROUND_REACH {
        for x in -GROUND_REACH..=GROUND_REACH {
            let at = IVec2::new(x, y);
            let mut ground = Tile {
                thickness: GROUND_THICKNESS,
                ..Tile::flat(Ground::Dirt, 0)
            };
            let lowest = map.column(at).iter().min_by_key(|tile| tile.height);
            if let Some(&tile) = lowest.filter(|&&tile| !clear(ground, tile)) {
                ground = Tile {
                    thickness: tile.height + GROUND_THICKNESS,
                    ..tile
                };
            }
            map.set(at, ground);
        }
    }
}

/// Every tile in a fixed order: the map is a hash map, and only the seed may decide.
fn sorted(map: &HyperMap) -> Vec<(IVec2, Tile)> {
    let mut tiles: Vec<_> = map.tiles().collect();
    tiles.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));
    tiles
}

/// Places, as column and height, that no further walls may touch.
type Claimed = HashSet<(IVec2, i32)>;

/// Whether the column continues the same flat ground, without any walls on or next to it.
fn is_free(map: &HyperMap, claimed: &Claimed, at: IVec2, tile: Tile) -> bool {
    map.column(at).contains(&tile) && !claimed.contains(&(at, tile.height))
}

/// Rooms without a roof at random places on the squares and the ground platform. Each claims its tiles and the ring around
/// them, so there is always a way round and through the door. `looks` picks a material for each room
/// and the 2 to 4 door models of the city, which the rooms take in turn so that as many as possible
/// show up.
fn build_rooms(
    rng: &mut StdRng,
    looks: &mut StdRng,
    materials: &[WallMaterial],
    map: &mut HyperMap,
    tiles: &[(IVec2, Tile)],
    claimed: &mut Claimed,
) {
    let count = looks.random_range(2..=4);
    let models = sample(looks, MODELS.len(), count).into_vec();
    for _ in 0..ROOM_ATTEMPTS {
        let (low, tile) = tiles[rng.random_range(0..tiles.len())];
        let size = IVec2::new(rng.random_range(4..=6), rng.random_range(4..=6));
        let door_side = DIRECTIONS[rng.random_range(0..4)];
        // The first of the two door tiles, clear of the corners.
        let door = rng.random_range(1..=size.dot(door_side.perp().abs()) - 3);
        // Dirt is the ground platform: streets are too narrow for a room.
        if !matches!(tile.ground, Ground::Paving | Ground::Dirt) {
            continue;
        }
        let area: Vec<IVec2> = (-1..=size.y)
            .flat_map(|y| (-1..=size.x).map(move |x| IVec2::new(x, y)))
            .collect();
        if !area.iter().all(|&at| is_free(map, claimed, low + at, tile)) {
            continue;
        }
        claimed.extend(area.iter().map(|&at| (low + at, tile.height)));
        let material = materials[looks.random_range(0..materials.len())];
        map.doors.push(Doorway {
            at: low
                + door_side.perp().abs() * door
                + (size - IVec2::ONE) * door_side.max(IVec2::ZERO),
            height: tile.height,
            side: door_side,
            model: models[map.doors.len() % models.len()],
        });
        let inside = |at: IVec2| at.cmpge(IVec2::ZERO).all() && at.cmplt(size).all();
        for at in area.into_iter().filter(|&at| inside(at)) {
            let along = at.dot(door_side.perp().abs());
            let is_door = |side| side == door_side && (door..door + 2).contains(&along);
            let walled = DIRECTIONS
                .into_iter()
                .filter(|&side| !inside(at + side) && !is_door(side))
                .fold(tile, Tile::walled);
            map.set(low + at, Tile { material, ..walled });
        }
    }
}

/// Rooms, then straight runs of walls at random places. Each run claims the tiles along both its sides and one
/// more at either end, so there is always a way around it and every tile stays reachable.
fn build_walls(rng: &mut StdRng, looks: &mut StdRng, map: &mut HyperMap, structure: &Structure) {
    let tiles = sorted(map);
    // The player spawns where these four tiles meet.
    let mut claimed = HashSet::from([(-1, -1), (-1, 0), (0, -1), (0, 0)].map(|at| (at.into(), 0)));
    claimed.extend(structure.footprints());
    // A city uses only some of the materials.
    let count = looks.random_range(2..=4);
    let materials: Vec<_> = WallMaterial::ALL.sample(looks, count).copied().collect();
    build_rooms(rng, looks, &materials, map, &tiles, &mut claimed);
    for _ in 0..WALL_ATTEMPTS {
        let (at, tile) = tiles[rng.random_range(0..tiles.len())];
        let side = DIRECTIONS[rng.random_range(0..4)];
        let length = rng.random_range(2..=6);
        if tile.stairs.is_some() {
            continue;
        }
        let row: Vec<IVec2> = (-1..=length).map(|i| at + side.perp().abs() * i).collect();
        let free = |at| is_free(map, &claimed, at, tile);
        let inside = row.iter().all(|&at| free(at + side));
        let outside = row.iter().all(|&at| map.joined(at, tile, side).is_none());
        if !row.iter().all(|&at| free(at)) || !(inside || outside) {
            continue;
        }
        claimed.extend(
            row.iter()
                .flat_map(|&at| [(at, tile.height), (at + side, tile.height)]),
        );
        let material = materials[looks.random_range(0..materials.len())];
        for &at in &row[1..row.len() - 1] {
            map.set(
                at,
                Tile {
                    material,
                    ..tile.walled(side)
                },
            );
        }
    }
}

/// The tiles between the facing edges of two neighbouring squares, with stairs somewhere on the way.
fn street(rng: &mut StdRng, from: &Square, to: &Square, dir: IVec2) -> Vec<(IVec2, Tile)> {
    let (ground, half_width) =
        [(Ground::Asphalt, 2), (Ground::Cobble, 1), (Ground::Dirt, 1)][rng.random_range(0..3)];
    // Distances along `dir`; the street runs on the block centre line, which every square covers.
    let start = from.low.dot(dir).max(from.high.dot(dir)) + 1;
    let length = to.low.dot(dir).min(to.high.dot(dir)) - start;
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

/// Whether two tiles of one column leave room for a wall, half as high again as the player.
fn clear(a: Tile, b: Tile) -> bool {
    let (low, high) = if a.height < b.height { (a, b) } else { (b, a) };
    let top = low.height + low.stairs.map_or(0, |_| STAIRS_RISE);
    high.height - high.thickness - top >= WALL_HEIGHT
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEEDS: std::ops::Range<u64> = 0..50;

    fn spawn_tile(map: &HyperMap) -> Tile {
        *map.column(IVec2::ZERO)
            .iter()
            .find(|tile| tile.height == 0)
            .expect("no tile at spawn")
    }

    /// Every mode with every seed, named for messages.
    fn cities() -> impl Iterator<Item = (String, (HyperMap, Structure))> {
        Mode::ALL.into_iter().flat_map(|mode| {
            SEEDS.map(move |seed| (format!("seed {seed} {mode:?}"), build(seed, mode)))
        })
    }

    #[test]
    fn every_tile_is_reachable_from_spawn() {
        for (seed, (map, structure)) in cities() {
            let column = |at, height| structure.fills(at, height, height + 1);
            let mut seen = HashSet::new();
            let mut open = vec![(IVec2::ZERO, spawn_tile(&map))];
            seen.insert((IVec2::ZERO, 0));
            while let Some((at, tile)) = open.pop() {
                for step in DIRECTIONS {
                    if let Some(next) = map.walkable(at, tile, step)
                        && !column(at + step, next.height)
                        && seen.insert((at + step, next.height))
                    {
                        open.push((at + step, next));
                    }
                }
            }
            let open = map.tiles().filter(|&(at, tile)| !column(at, tile.height));
            assert_eq!(seen.len(), open.count(), "{seed}");
        }
    }

    #[test]
    fn all_levels_are_built_and_the_seed_decides() {
        for mode in Mode::ALL {
            let (first, last) = mode.blocks();
            for seed in SEEDS {
                let (map, structure) = build(seed, mode);
                spawn_tile(&map);
                for level in first.z..=last.z {
                    let paving = map
                        .tiles()
                        .filter(|(_, t)| t.ground == Ground::Paving)
                        .filter(|(_, t)| t.height.div_euclid(LEVEL) == level)
                        .count();
                    assert!(paving >= 200, "seed {seed} {mode:?} {level}: {paving}");
                }
                let again = build(seed, mode);
                assert_eq!(sorted(&map), sorted(&again.0), "seed {seed} {mode:?}");
                assert_eq!(structure, again.1, "seed {seed} {mode:?}");
                assert_ne!(
                    sorted(&map),
                    sorted(&build(seed + 1, mode).0),
                    "seed {seed}"
                );
            }
        }
    }

    #[test]
    fn several_stairways_leave_the_ground_and_are_solid_below() {
        for seed in SEEDS {
            let (map, _) = build(seed, Mode::Ground);
            let feet = map
                .tiles()
                .filter(|(_, tile)| tile.height == 0 && tile.stairs.is_some());
            // Streets are at most 5 tiles wide.
            assert!(feet.count() > 5, "seed {seed}");
            for (at, _) in map.tiles() {
                let lowest = map.column(at).iter().map(|t| t.height - t.thickness).min();
                assert_eq!(lowest, Some(-GROUND_THICKNESS), "seed {seed} at {at}");
            }
        }
    }

    #[test]
    fn walls_stand_inside_and_on_edges_but_not_at_spawn() {
        for (seed, (map, _)) in cities() {
            let (mut inside, mut outside) = (0, 0);
            for (at, tile) in map.tiles() {
                for side in DIRECTIONS.into_iter().filter(|&side| tile.has_wall(side)) {
                    match map.joined(at, tile, side) {
                        Some(_) => inside += 1,
                        None => outside += 1,
                    }
                }
            }
            assert!(inside > 0 && outside > 0, "{seed}: {inside} {outside}");
            for (x, y) in [(-1, -1), (-1, 0), (0, -1), (0, 0)] {
                let walls = map.column(IVec2::new(x, y)).iter();
                assert!(
                    walls
                        .filter(|t| t.height == 0)
                        .all(|t| t.walls == [false; 4])
                );
            }
        }
    }

    #[test]
    fn some_squares_hold_a_closed_room() {
        for (seed, (map, _)) in cities() {
            // Runs are straight, so only rooms have tiles with two walls: their corners.
            let corners = map
                .tiles()
                .filter(|(_, tile)| tile.walls.iter().filter(|&&wall| wall).count() == 2)
                .count();
            println!("{seed}: {} rooms", corners / 4);
            assert!(corners > 0 && corners % 4 == 0, "{seed}: {corners}");
        }
    }

    #[test]
    fn every_room_has_a_door_between_walls_of_its_material() {
        for (seed, (map, _)) in cities() {
            let corners = map
                .tiles()
                .filter(|(_, tile)| tile.walls.iter().filter(|&&wall| wall).count() == 2)
                .count();
            assert_eq!(map.doors.len(), corners / 4, "{seed}");
            for door in &map.doors {
                let tile = |at| {
                    let found = map
                        .column(at)
                        .iter()
                        .find(|tile| tile.height == door.height);
                    *found.unwrap_or_else(|| panic!("{seed}: no tile at {at}"))
                };
                let [first, last] = door.tiles();
                let along = last - first;
                for at in [first, last] {
                    assert!(map.walkable(at, tile(at), door.side).is_some(), "{seed}");
                }
                let beside = [tile(first - along), tile(last + along)];
                assert!(beside.iter().all(|tile| tile.has_wall(door.side)), "{seed}");
                assert_eq!(beside[0].material, beside[1].material, "{seed}");
            }
        }
    }

    #[test]
    fn a_city_uses_two_to_four_wall_materials_and_every_material_turns_up() {
        let mut seen = HashSet::new();
        for seed in 0..40 {
            let materials: HashSet<_> = generate(seed)
                .tiles()
                .filter(|(_, tile)| tile.walls.contains(&true))
                .map(|(_, tile)| tile.material)
                .collect();
            assert!((2..=4).contains(&materials.len()), "seed {seed}");
            seen.extend(materials);
        }
        assert_eq!(seen.len(), WallMaterial::ALL.len());
    }

    #[test]
    fn a_city_uses_two_to_four_door_models_and_every_model_turns_up() {
        let mut seen = HashSet::new();
        for seed in 0..40 {
            let doors = generate(seed).doors;
            let models: HashSet<_> = doors.iter().map(|door| door.model).collect();
            assert!(models.len() <= 4, "seed {seed}");
            assert!(models.len() >= doors.len().min(2), "seed {seed}");
            seen.extend(models);
        }
        assert_eq!(seen.len(), MODELS.len());
    }

    #[test]
    fn there_is_headroom_everywhere() {
        for (seed, (map, _)) in cities() {
            for (at, _) in map.tiles() {
                let column = map.column(at);
                for (i, &a) in column.iter().enumerate() {
                    for &b in &column[i + 1..] {
                        assert!(clear(a, b), "{seed} at {at}: {a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn floating_cities_keep_their_layout() {
        // Seeds are shared between players, so the same seed must keep giving the same city.
        let hash = |seed| {
            sorted(&generate(seed))
                .iter()
                .fold(0u64, |hash, (at, tile)| {
                    let stairs = tile.stairs.unwrap_or_default();
                    let walls = tile
                        .walls
                        .iter()
                        .fold(0, |bits, &wall| bits * 2 + wall as i32);
                    [
                        at.x,
                        at.y,
                        tile.height,
                        tile.ground as i32,
                        stairs.x,
                        stairs.y,
                        walls,
                    ]
                    .iter()
                    .fold(hash, |hash, &n| {
                        (hash ^ n as u64).wrapping_mul(0x100_0000_01B3)
                    })
                })
        };
        assert_eq!(
            [1, 42].map(hash),
            [11148211081283092537, 14680715902381799599]
        );
    }
}
