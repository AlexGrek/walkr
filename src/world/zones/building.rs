//! Tools the zones share: walls that reach the ceiling, entrances, stairs, lifts, and furniture that
//! never blocks the last way past it.

use bevy::{platform::collections::HashSet, prelude::*};
use rand::{RngExt, rngs::StdRng, seq::IndexedRandom};

use super::{
    District, Entrances, Furniture, Plot,
    furniture::{Kind, WALL},
};
use crate::world::{
    doors::MODELS,
    generator::{BLOCK, Square},
    hoists::Hoist,
    lifts::Lift,
    map::{
        DIRECTIONS, Doorway, Ground, HyperMap, LEVEL, STAIRS_RISE, THICKNESS, Tile, WALL_HEIGHT,
        WallMaterial,
    },
    structure::Structure,
};

/// Tiles along a stairway from one level to the next.
const STEPS: i32 = LEVEL / STAIRS_RISE;
/// Height of the opening of a lift, in subheights: that of the cab's doors.
const LIFT_OPENING: i32 = 26;
/// How far the pit of a lift lies below the lowest floor, in subheights: room for the cab's floor.
const PIT: i32 = 2;
/// The same for a hoist, whose deck is thinner.
const HOIST_PIT: i32 = 1;
/// Of a call post, in subheights, rounded up.
const POST_HEIGHT: i32 = 13;

/// A rectangle of tiles, both corners inclusive.
#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub low: IVec2,
    pub high: IVec2,
}

impl Area {
    pub fn tiles(self) -> impl Iterator<Item = IVec2> {
        let Area { low, high } = self;
        (low.y..=high.y).flat_map(move |y| (low.x..=high.x).map(move |x| IVec2::new(x, y)))
    }

    pub fn size(self) -> IVec2 {
        self.high - self.low + 1
    }

    /// The tiles along one side.
    pub fn edge(self, side: IVec2) -> Area {
        let Area { low, high } = self;
        Area {
            low: if side.element_sum() > 0 {
                low + (high - low) * side
            } else {
                low
            },
            high: if side.element_sum() < 0 {
                high + (high - low) * side
            } else {
                high
            },
        }
    }
}

/// One platform of the district: a plot and a level above its base.
#[derive(Clone, Copy, Debug)]
pub struct Floor {
    pub plot: Plot,
    pub level: i32,
    pub area: Area,
    pub height: i32,
}

impl Floor {
    pub fn centre(&self) -> IVec2 {
        self.plot.at * BLOCK
    }

    pub fn is_outdoors(&self) -> bool {
        self.plot.roof.is_none()
    }

    /// The part of the floor in one corner, off the ways 3 tiles wide that cross in the middle.
    /// `corner` has a sign for each axis.
    pub fn quarter(&self, corner: IVec2) -> Area {
        let centre = self.centre();
        let low = IVec2::select(corner.cmpgt(IVec2::ZERO), centre + 2, self.area.low);
        let high = IVec2::select(corner.cmpgt(IVec2::ZERO), self.area.high, centre - 2);
        Area { low, high }
    }
}

pub const CORNERS: [IVec2; 4] = [
    IVec2::new(-1, -1),
    IVec2::new(1, -1),
    IVec2::new(-1, 1),
    IVec2::new(1, 1),
];

/// A district under construction.
pub struct Site<'a> {
    pub rng: &'a mut StdRng,
    map: &'a mut HyperMap,
    structure: &'a mut Structure,
    district: &'a District,
    entrances: &'a Entrances,
    pub floors: Vec<Floor>,
    /// Tiles, as column and height, where no furniture goes.
    keep: HashSet<(IVec2, i32)>,
    /// Furniture, and the gaps beside it that are too narrow for the player.
    narrow: HashSet<(IVec2, i32)>,
    /// Index of its first furniture in the map.
    first: usize,
}

impl<'a> Site<'a> {
    pub fn new(
        rng: &'a mut StdRng,
        map: &'a mut HyperMap,
        structure: &'a mut Structure,
        district: &'a District,
        squares: &[Square],
        entrances: &'a Entrances,
    ) -> Self {
        let floors = squares
            .iter()
            .filter(|square| square.ground != Ground::Roof)
            .filter_map(|square| {
                Some(Floor {
                    plot: *district.plot(square.node.truncate())?,
                    level: square.node.z - district.base,
                    area: Area {
                        low: square.low,
                        high: square.high,
                    },
                    height: square.height,
                })
            })
            .collect();
        let first = map.furniture.len();
        Self {
            rng,
            map,
            structure,
            district,
            entrances,
            floors,
            keep: HashSet::new(),
            narrow: HashSet::new(),
            first,
        }
    }

    pub fn is_centre(&self, plot: Plot) -> bool {
        plot.at == self.district.plots[0].at
    }

    /// The place of a plot in the order the district grew.
    pub fn index(&self, plot: Plot) -> usize {
        let same = |other: &Plot| other.at == plot.at;
        self.district.plots.iter().position(same).unwrap_or(0)
    }

    /// Whether a street or another plot of the zone joins this side of the floor.
    pub fn leads_on(&self, floor: &Floor, side: IVec2) -> bool {
        let node = floor.plot.at.extend(self.district.base + floor.level);
        self.entrances.contains_key(&(node, side))
            || self.district.plot(floor.plot.at + side).is_some()
    }

    fn edit(&mut self, at: IVec2, height: i32, change: impl FnOnce(&mut Tile)) {
        if let Some(mut tile) = self.map.tile(at, height) {
            change(&mut tile);
            self.map.set(at, tile);
        }
    }

    pub fn pave(&mut self, area: Area, height: i32, ground: Ground) {
        for at in area.tiles() {
            self.edit(at, height, |tile| tile.ground = ground);
        }
    }

    /// Covers a small building with a roof one level up, which rests on its walls.
    pub fn roof(&mut self, area: Area, height: i32) {
        for at in area.tiles() {
            self.map.set(at, Tile::flat(Ground::Roof, height + LEVEL));
        }
    }

    /// A wall on one side of a tile, up to the ceiling if there is one.
    pub fn wall(&mut self, at: IVec2, height: i32, side: IVec2, material: WallMaterial) {
        self.edit(at, height, |tile| {
            // A tile has one material: outer walls come first and keep theirs.
            if tile.walls == [false; 4] {
                tile.material = material;
            }
            *tile = tile.walled(side);
        });
        self.hang(at, height, side, WALL_HEIGHT, material);
    }

    /// A wall from the ceiling down to `opening` above the floor.
    fn hang(&mut self, at: IVec2, height: i32, side: IVec2, opening: i32, material: WallMaterial) {
        let above = self.map.column(at).iter().filter(|t| t.height > height);
        let Some(&ceiling) = above.min_by_key(|tile| tile.height) else {
            return;
        };
        let drop = ceiling.height - ceiling.thickness - height - opening;
        if drop <= 0 {
            return;
        }
        self.edit(at, ceiling.height, |tile| {
            if tile.walls == [false; 4] && tile.drops == [0; 4] {
                tile.material = material;
            }
            for (own, direction) in tile.drops.iter_mut().zip(DIRECTIONS) {
                if direction == side {
                    *own = drop;
                }
            }
        });
    }

    /// A wall along one side of an area with an opening two tiles wide, `first` and the next tile,
    /// which gets a door unless `model` is `None`.
    pub fn front(
        &mut self,
        area: Area,
        height: i32,
        side: IVec2,
        material: WallMaterial,
        first: IVec2,
        model: Option<&str>,
    ) {
        let way = Doorway {
            at: first,
            height,
            side,
            model: model
                .and_then(|file| MODELS.iter().position(|model| model.file == file))
                .unwrap_or(0),
        };
        for at in area.edge(side).tiles() {
            if way.tiles().contains(&at) {
                self.hang(at, height, side, WALL_HEIGHT, material);
                for step in -1..=2 {
                    self.keep.insert((at + side * step, height));
                }
            } else {
                self.wall(at, height, side, material);
            }
        }
        if model.is_some() {
            self.map.doors.push(way);
        }
    }

    pub fn side(&mut self, area: Area, height: i32, side: IVec2, material: WallMaterial) {
        for at in area.edge(side).tiles() {
            self.wall(at, height, side, material);
        }
    }

    /// The outer walls of every building in the district, with doors of these models.
    pub fn enclose(&mut self, material: WallMaterial, models: &[&str]) {
        for floor in self.floors.clone() {
            if floor.plot.roof.is_none() {
                continue;
            }
            for side in DIRECTIONS {
                let next = self.district.plot(floor.plot.at + side);
                let next = next.copied().filter(|next| floor.level < next.floors);
                let node = floor.plot.at.extend(self.district.base + floor.level);
                // `Some(true)` for an opening with a door.
                let open = match next {
                    Some(next) if next.roof.is_some() => {
                        if next.building == floor.plot.building {
                            continue;
                        }
                        // Only one of the two walls gets the door.
                        Some(floor.plot.building < next.building)
                    }
                    Some(_) => Some(true),
                    None => self.entrances.get(&(node, side)).copied(),
                };
                let Some(door) = open else {
                    self.side(floor.area, floor.height, side, material);
                    continue;
                };
                // In the middle of the block, where the streets run.
                let along = side.perp().abs();
                let edge = floor.area.edge(side).low;
                let first = edge * side.abs() + (floor.centre() - 1) * along;
                let model = models.choose(self.rng).copied().filter(|_| door);
                self.front(floor.area, floor.height, side, material, first, model);
            }
        }
    }

    /// Stairs and a lift through all floors of the centre. They take three of its quarters: the
    /// stairs the two towards -y in turns, the lift the one towards +x and +y.
    pub fn core(&mut self, material: WallMaterial) {
        let floors: Vec<Floor> = self
            .floors
            .iter()
            .copied()
            .filter(|floor| self.is_centre(floor.plot))
            .collect();
        for floor in &floors[..floors.len() - 1] {
            self.stairs(floor, if floor.level % 2 == 0 { -7 } else { 6 }, material);
        }
        self.lift(&floors, material);
    }

    /// Two tiles wide, from `x` off the middle, climbing towards +y up to the way across.
    fn stairs(&mut self, floor: &Floor, x: i32, material: WallMaterial) {
        let (low, high) = (floor.height, floor.height + LEVEL);
        let foot = floor.centre() + IVec2::new(x, -1 - STEPS);
        for column in [foot, foot + IVec2::X] {
            for i in 0..STEPS {
                let at = column + IVec2::Y * i;
                let Some(tile) = self.map.tile(at, low) else {
                    continue;
                };
                self.map.remove(at, low);
                // Only the first step leaves headroom below the upper floor.
                if i > 0 {
                    self.map.remove(at, high);
                }
                let rise = i * STAIRS_RISE;
                // Solid below, as nobody fits under it.
                self.map.set(
                    at,
                    Tile {
                        height: low + rise,
                        stairs: Some(IVec2::Y),
                        thickness: THICKNESS + rise,
                        ..tile
                    },
                );
            }
            self.wall(column, high, IVec2::Y, material);
            self.keep.insert((column - IVec2::Y, low));
            self.keep.insert((column + IVec2::Y * STEPS, high));
        }
        for i in 1..STEPS {
            self.wall(foot + IVec2::new(-1, i), high, IVec2::X, material);
            self.wall(foot + IVec2::new(2, i), high, IVec2::NEG_X, material);
        }
    }

    fn lift(&mut self, floors: &[Floor], material: WallMaterial) {
        let (bottom, top) = (floors[0], floors[floors.len() - 1]);
        let front = bottom.centre() + IVec2::new(5, 2);
        let shaft = Area {
            low: front + IVec2::new(-1, 1),
            high: front + IVec2::new(1, 2),
        };
        for floor in floors {
            let h = floor.height;
            for at in shaft.tiles() {
                self.map.remove(at, h);
            }
            for y in shaft.low.y..=shaft.high.y {
                self.wall(IVec2::new(shaft.low.x - 1, y), h, IVec2::X, material);
                self.wall(IVec2::new(shaft.high.x + 1, y), h, IVec2::NEG_X, material);
            }
            for x in shaft.low.x..=shaft.high.x {
                self.wall(IVec2::new(x, shaft.high.y + 1), h, IVec2::NEG_Y, material);
                let at = IVec2::new(x, front.y);
                if x == front.x {
                    self.hang(at, h, IVec2::Y, LIFT_OPENING, material);
                } else {
                    self.wall(at, h, IVec2::Y, material);
                }
                self.keep.insert((at, h));
                self.keep.insert((at - IVec2::Y, h));
            }
            let post = front + IVec2::X;
            self.structure.furnish(post, post, h, h + POST_HEIGHT);
        }
        let pit = bottom.height - PIT;
        for at in shaft.tiles() {
            self.map.set(at, Tile::flat(Ground::Roof, pit));
        }
        // Up to the underside of the roof.
        let ceiling = top.height + LEVEL - THICKNESS;
        self.structure.furnish(shaft.low, shaft.high, pit, ceiling);
        self.map.lifts.push(Lift {
            front: front.into(),
            floors: floors.iter().map(|floor| floor.height).collect(),
        });
    }

    /// A builder's hoist in the hall beside the centre, up to an opening in the centre's wall one
    /// level above. Not into the corner `closed` of the centre, which has walls of its own.
    pub fn hoist(&mut self, closed: IVec2) {
        let floor = |at: IVec2, level| {
            let mut floors = self.floors.iter();
            floors.find(|floor| floor.plot.at == at && floor.level == level)
        };
        // The second plot has always grown out of the first.
        let &[centre, hall, ..] = &self.district.plots[..] else {
            return;
        };
        let (Some(&lower), Some(&upper)) = (floor(hall.at, 0), floor(centre.at, 1)) else {
            return;
        };
        let front = hall.at - centre.at;
        // Where the mast stands as seen from the centre, as `Hoist::turn` has it.
        let right = -front.perp();
        let wall = lower.area.edge(-front).low * front.abs() + lower.centre() * right.abs();
        let (h, top) = (lower.height, upper.height);
        let rows = |first: i32, out: i32| {
            (first..first + 3).flat_map(move |along| {
                (0..2).map(move |deep| wall + right * along + front * (out * deep + out.min(0)))
            })
        };
        let inside = upper.quarter(closed);
        let fits = |&first: &i32| {
            let free = |at: IVec2, height| {
                let flat = |tile: Tile| tile.stairs.is_none();
                self.map.tile(at, height).is_some_and(flat)
                    && !self.keep.contains(&(at, height))
                    && !self.structure.fills(at, h - HOIST_PIT, top + WALL_HEIGHT)
            };
            let in_closed = |at: IVec2| at == at.clamp(inside.low, inside.high);
            rows(first, 1).all(|at| free(at, h))
                && rows(first, -1).all(|at| free(at, top) && !in_closed(at))
        };
        // Off the door in the middle, on either side, and clear of pylons.
        let Some(first) = [2, -4, 4, -6].into_iter().find(fits) else {
            return;
        };

        let material = self
            .map
            .tile(wall, h)
            .map_or_else(default, |tile| tile.material);
        let platform: Vec<IVec2> = rows(first, 1).take(4).collect();
        for &at in &platform {
            self.map.remove(at, h);
            self.map.set(at, Tile::flat(Ground::Roof, h - HOIST_PIT));
            self.keep.insert((at + front * 2, h));
        }
        for along in first..first + 2 {
            let at = wall + right * along;
            self.hang(at, h, -front, LEVEL + WALL_HEIGHT, material);
            self.edit(at - front, top, |tile| {
                for (wall, side) in tile.walls.iter_mut().zip(DIRECTIONS) {
                    *wall &= side != front;
                }
            });
            self.keep.insert((at - front, top));
            self.keep.insert((at - front * 2, top));
        }
        let shaft: Vec<IVec2> = rows(first, 1).collect();
        let low = shaft.iter().copied().reduce(IVec2::min).unwrap_or(wall);
        let high = shaft.iter().copied().reduce(IVec2::max).unwrap_or(wall);
        self.structure
            .furnish(low, high, h - HOIST_PIT, top + WALL_HEIGHT);
        let post = wall + right * (first + 2) - front;
        self.structure.furnish(post, post, top, top + POST_HEIGHT);
        let corner = platform.into_iter().reduce(IVec2::min).unwrap_or(wall);
        self.map.hoists.push(Hoist {
            at: corner.into(),
            height: h,
            turn: facing(front),
        });
    }

    // Furniture.

    /// Puts it there if there is room for it and for a way around it.
    pub fn place(&mut self, kind: Kind, at: IVec2, height: i32, turn: i32) -> bool {
        let furniture = Furniture {
            kind,
            at: at.into(),
            height,
            turn: turn.rem_euclid(4),
        };
        let (low, high) = furniture.tiles();
        let area = Area { low, high };
        let top = height + kind.voxels().z;
        let fits = area.tiles().all(|at| {
            let room = |tile: &Tile| tile.height <= height || tile.bottom() >= top;
            // No wall runs through it.
            let whole = |step: IVec2| {
                let next = at + step;
                next.cmpgt(high).any()
                    || self
                        .map
                        .tile(at, height)
                        .is_some_and(|tile| self.map.walkable(at, tile, step).is_some())
            };
            self.map
                .tile(at, height)
                .is_some_and(|t| t.stairs.is_none())
                && self.map.column(at).iter().all(room)
                && !self.keep.contains(&(at, height))
                && !self.structure.fills(at, height, top)
                && whole(IVec2::X)
                && whole(IVec2::Y)
        });
        if !fits {
            return false;
        }
        // Next to a wall one tile away, the player does not fit in between.
        let mut blocked = area;
        for side in DIRECTIONS {
            let gap = area.edge(side).tiles().any(|at| {
                let next = self.map.tile(at, height);
                let next = next.and_then(|tile| self.map.walkable(at, tile, side));
                next.is_some_and(|tile| tile.has_wall(side))
            });
            if gap {
                blocked.low += side.min(IVec2::ZERO);
                blocked.high += side.max(IVec2::ZERO);
            }
        }
        if !self.can_pass(area, height, false) || !self.can_pass(blocked, height, true) {
            return false;
        }
        self.narrow.extend(blocked.tiles().map(|at| (at, height)));
        self.structure.furnish(low, high, height, top);
        self.map.furniture.push(furniture);
        true
    }

    /// Takes away the furniture that has no room to stand off its wall, because of a neighbour or
    /// because the way past it gets too narrow. Comes last, so that it changes nothing else of a
    /// seed; for the same reason the tiles stay taken.
    pub fn settle(&mut self) {
        let mut i = self.first;
        while let Some(&it) = self.map.furniture.get(i) {
            if it.walls(self.map).next().is_none() || self.fits_off_walls(i, it) {
                i += 1;
            } else {
                self.map.furniture.remove(i);
            }
        }
    }

    fn fits_off_walls(&mut self, index: usize, it: Furniture) -> bool {
        let (low, high) = it.tiles();
        let (from, to) = it.bounds(self.map);
        // From the piece to the edge of its tiles, in half voxels.
        let spare = |side: IVec2| {
            let (low, high) = (from - low * 20, (high + 1) * 20 - to);
            if side.element_sum() > 0 { high } else { low }.dot(side.abs())
        };
        // Between two walls it has nowhere to go.
        if it.walls(self.map).any(|side| spare(side) < WALL) {
            return false;
        }
        let mut others = self.map.furniture.iter().enumerate();
        if others.any(|(i, other)| {
            let (low, high) = other.bounds(self.map);
            i != index && other.height == it.height && low.cmplt(to).all() && high.cmpgt(from).all()
        }) {
            return false;
        }
        for side in DIRECTIONS.into_iter().filter(|&side| spare(side) < 0) {
            // It reaches into the next tiles, which must stay wide enough to walk past.
            let mut narrow = false;
            for at in (Area { low, high }).edge(side).tiles() {
                let step = |at: IVec2| {
                    let tile = self.map.tile(at, it.height)?;
                    self.map.walkable(at, tile, side)
                };
                let next = at + side;
                if step(at).is_none_or(|tile| tile.stairs.is_some())
                    || self.keep.contains(&(next, it.height))
                {
                    return false;
                }
                narrow |= step(next).is_none_or(|tile| {
                    self.structure
                        .fills(next + side, tile.height, tile.height + 1)
                });
            }
            if narrow {
                let wide = Area {
                    low: low + side.min(IVec2::ZERO),
                    high: high + side.max(IVec2::ZERO),
                };
                if !self.can_pass(wide, it.height, true) {
                    return false;
                }
                self.narrow.extend(wide.tiles().map(|at| (at, it.height)));
            }
        }
        true
    }

    /// Whether the free tiles around the area stay connected with each other when it is taken. Then
    /// everything stays reachable, as every way through it can go around it instead.
    /// `wide` leaves out the gaps that the player does not fit through.
    fn can_pass(&self, area: Area, height: i32, wide: bool) -> bool {
        let free = |at: IVec2| {
            let tiles = self.map.column(at).iter().copied();
            let mut near = tiles.filter(|tile| {
                tile.height == height
                    || tile.stairs.is_some() && tile.height == height - STAIRS_RISE
            });
            near.find(|tile| {
                !self.structure.fills(at, tile.height, tile.height + 1)
                    && !(wide && self.narrow.contains(&(at, tile.height)))
            })
        };
        let (low, high) = (area.low - 1, area.high + 1);
        let mut ring: Vec<IVec2> = Vec::new();
        ring.extend((low.x..high.x).map(|x| IVec2::new(x, low.y)));
        ring.extend((low.y..high.y).map(|y| IVec2::new(high.x, y)));
        ring.extend((low.x + 1..=high.x).rev().map(|x| IVec2::new(x, high.y)));
        ring.extend((low.y + 1..=high.y).rev().map(|y| IVec2::new(low.x, y)));
        let n = ring.len();
        let linked = |i: usize| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            free(a).is_some_and(|tile| {
                free(b).is_some() && self.map.walkable(a, tile, b - a) == free(b)
            })
        };
        // Whether one can step into the area from here.
        let beside = |i: usize| {
            let at = ring[i];
            let step = at.clamp(area.low, area.high) - at;
            step.abs().element_sum() == 1
                && free(at).is_some_and(|tile| self.map.walkable(at, tile, step).is_some())
        };
        let links: Vec<bool> = (0..n).map(linked).collect();
        // Start behind a break, so that no stretch is counted twice.
        let Some(start) = links.iter().position(|linked| !linked) else {
            return true;
        };
        let (mut stretches, mut counted) = (0, false);
        for i in (1..=n).map(|i| (start + i) % n) {
            if beside(i) && !counted {
                stretches += 1;
                counted = true;
            }
            if !links[i] {
                counted = false;
            }
        }
        stretches == 1
    }

    /// Tries this many random places in the area, turned at random.
    pub fn scatter(&mut self, area: Area, height: i32, kinds: &[Kind], tries: usize) {
        for _ in 0..tries {
            let at = IVec2::new(
                self.rng.random_range(area.low.x..=area.high.x),
                self.rng.random_range(area.low.y..=area.high.y),
            );
            if let Some(&kind) = kinds.choose(self.rng) {
                let turn = self.rng.random_range(0..4);
                self.place(kind, at, height, turn);
            }
        }
    }

    /// Tries this many random places along the walls of the area, with the back to the wall.
    pub fn line_walls(&mut self, area: Area, height: i32, kinds: &[Kind], tries: usize) {
        for _ in 0..tries {
            let side = DIRECTIONS[self.rng.random_range(0..4)];
            let edge: Vec<IVec2> = area.edge(side).tiles().collect();
            let (Some(&at), Some(&kind)) = (edge.choose(self.rng), kinds.choose(self.rng)) else {
                continue;
            };
            if self
                .map
                .tile(at, height)
                .is_some_and(|tile| tile.has_wall(side))
            {
                self.place(kind, at, height, facing(-side));
            }
        }
    }
}

/// The turn of furniture whose front looks along a map direction.
pub fn facing(front: IVec2) -> i32 {
    match front {
        IVec2::Y => 0,
        IVec2::X => 1,
        IVec2::NEG_Y => 2,
        _ => 3,
    }
}
