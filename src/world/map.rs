//! The hypermap: a sparse, chunked grid of columns, each holding tiles at any number of heights.
//! Pure data: nothing here spawns entities.
//!
//! Map coordinates are `IVec2`, where `x` is world X and `y` is world Z.

use bevy::{platform::collections::HashMap, prelude::*};
use serde::{Deserialize, Serialize};

use crate::player;

use super::{
    hoists::Hoist,
    lifts::Lift,
    zones::{Furniture, Zone},
};

/// Subtiles along a tile edge. The smallest width anything in the world may have.
pub const SUBTILES: i32 = 5;
/// Half the player's height.
pub const LAYER_HEIGHT: f32 = player::HEIGHT / 2.0;
/// Tiles are as wide as a layer is high.
pub const TILE_SIZE: f32 = LAYER_HEIGHT;
pub const SUBTILE_SIZE: f32 = TILE_SIZE / SUBTILES as f32;
/// Height steps in a layer. Two per subtile width, so stairs climb at a walkable 27 degrees.
pub const SUBHEIGHTS: i32 = 2 * SUBTILES;
pub const SUBHEIGHT_SIZE: f32 = LAYER_HEIGHT / SUBHEIGHTS as f32;
/// How far one stairs tile climbs, in subheights: one per subtile.
pub const STAIRS_RISE: i32 = SUBTILES;
/// A tile is usually a slab this thick, in subheights, with open air below.
pub const THICKNESS: i32 = SUBTILES;
/// Distance between platform levels, in subheights. Leaves headroom to jump under a platform.
pub const LEVEL: i32 = 4 * SUBHEIGHTS;
/// How far a wall rises above its tile, in subheights. The generator keeps this much headroom.
pub const WALL_HEIGHT: i32 = 3 * SUBHEIGHTS;
/// The sides of a tile.
pub const DIRECTIONS: [IVec2; 4] = [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y];
/// Tiles along a chunk edge.
pub const CHUNK: i32 = 16;

const CHUNK_AREA: usize = (CHUNK * CHUNK) as usize;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Paving,
    Asphalt,
    Cobble,
    Dirt,
    /// Floor of an office or a shop.
    Carpet,
    /// Floor of a hall.
    Concrete,
    /// Nobody is meant to get here: on top of a building, or the pit of a lift.
    Roof,
}

impl Ground {
    /// Whether it is inside a building of a zone, or on top of one.
    pub fn is_building(self) -> bool {
        matches!(self, Ground::Carpet | Ground::Concrete | Ground::Roof)
    }
}

/// What walls are made of.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WallMaterial {
    #[default]
    Concrete,
    Brick,
    Metal,
    Wood,
    /// Frosted: lets light and shapes through to the eye, but enemies cannot see through it.
    Glass,
}

impl WallMaterial {
    pub const ALL: [WallMaterial; 5] = [
        WallMaterial::Concrete,
        WallMaterial::Brick,
        WallMaterial::Metal,
        WallMaterial::Wood,
        WallMaterial::Glass,
    ];
}

/// What a voxel is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skin {
    Ground(Ground),
    Wall(WallMaterial),
}

/// A gap in a room's wall, two tiles wide with at least one tile of wall on either side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Doorway {
    /// The first of the two tiles inside the room, along positive x or y.
    pub at: IVec2,
    /// Of the floor, in subheights.
    pub height: i32,
    /// The way out, one of [`DIRECTIONS`]. The door stands in the line of the wall on this side.
    pub side: IVec2,
    /// Index into `doors::MODELS`.
    pub model: usize,
}

impl Doorway {
    /// The two tiles inside the room that the doorway opens from.
    pub fn tiles(&self) -> [IVec2; 2] {
        [self.at, self.at + self.side.perp().abs()]
    }

    /// Whether the step between two tiles at the doorway's height leads through it, either way.
    pub fn crossed_by(&self, a: IVec2, b: IVec2) -> bool {
        let inside = self.tiles();
        let outside = inside.map(|at| at + self.side);
        (inside.contains(&a) && outside.contains(&b))
            || (inside.contains(&b) && outside.contains(&a))
    }

    /// The steps that an open hinged leaf blocks, as a tile and a direction: sideways out of the
    /// tiles before and behind the doorway.
    pub fn leaf_steps(&self) -> impl Iterator<Item = (IVec2, IVec2)> {
        let [first, last] = self.tiles();
        let along = last - first;
        [IVec2::ZERO, self.side]
            .into_iter()
            .flat_map(move |out| [(first + out, -along), (last + out, along)])
            .flat_map(|(at, step)| [(at, step), (at + step, -step)])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    pub ground: Ground,
    /// Top of the tile in subheights. For stairs, the top of the low edge.
    pub height: i32,
    /// Uphill direction, one of the four unit vectors. `None` for a flat tile.
    pub stairs: Option<IVec2>,
    /// How far the solid part reaches below the surface, in subheights.
    pub thickness: i32,
    /// Walls on the outermost subtiles of each side, in the order of [`DIRECTIONS`].
    pub walls: [bool; 4],
    /// How far a wall hangs below the slab on each side, in subheights. Closes the gap between the
    /// walls of a building and its roof, and above its openings.
    pub drops: [i32; 4],
    /// Of all its walls, hanging ones too. Means nothing on a tile without any.
    pub material: WallMaterial,
}

impl Tile {
    pub const fn flat(ground: Ground, height: i32) -> Self {
        Self {
            ground,
            height,
            stairs: None,
            thickness: THICKNESS,
            walls: [false; 4],
            drops: [0; 4],
            material: WallMaterial::Concrete,
        }
    }

    /// The same tile with a wall on one more side.
    pub fn walled(mut self, side: IVec2) -> Self {
        for (wall, direction) in self.walls.iter_mut().zip(DIRECTIONS) {
            *wall |= direction == side;
        }
        self
    }

    /// The lowest point of the tile, hanging walls included, in subheights.
    pub fn bottom(&self) -> i32 {
        self.height - self.thickness - self.drops.into_iter().max().unwrap_or(0)
    }

    pub fn has_wall(&self, side: IVec2) -> bool {
        DIRECTIONS
            .into_iter()
            .zip(self.walls)
            .any(|(direction, wall)| wall && direction == side)
    }

    /// Height of the walkable surface at a tile corner, in subheights. `corner` is 0 or 1 per axis.
    pub fn corner_height(&self, corner: IVec2) -> i32 {
        let uphill = self
            .stairs
            .is_some_and(|up| (corner * 2 - IVec2::ONE).dot(up) > 0);
        self.height + if uphill { STAIRS_RISE } else { 0 }
    }

    /// Bottom and top of the solid part of a subtile, its wall included, in subheights.
    pub fn subtile_span(&self, subtile: IVec2) -> (i32, i32) {
        let surface = self.subtile_height(subtile);
        let (mut wall, mut drop) = (0, 0);
        for (side, side_drop) in DIRECTIONS.into_iter().zip(self.drops) {
            let next = subtile + side;
            if next != next.clamp(IVec2::ZERO, IVec2::splat(SUBTILES - 1)) {
                wall = wall.max(if self.has_wall(side) { WALL_HEIGHT } else { 0 });
                drop = drop.max(side_drop);
            }
        }
        (surface - self.thickness - drop, surface + wall)
    }

    /// What fills a subtile at a height, if anything does.
    pub fn skin(&self, subtile: IVec2, level: i32) -> Option<Skin> {
        let (low, high) = self.subtile_span(subtile);
        (low..high).contains(&level).then(|| {
            let surface = self.subtile_height(subtile);
            if (surface - self.thickness..surface).contains(&level) {
                Skin::Ground(self.ground)
            } else {
                Skin::Wall(self.material)
            }
        })
    }

    /// Height of the walkable surface of a subtile, in subheights. `subtile` is `0..SUBTILES` per axis.
    pub fn subtile_height(&self, subtile: IVec2) -> i32 {
        let Some(up) = self.stairs else {
            return self.height;
        };
        let along = subtile.dot(up);
        let step = if up.element_sum() > 0 {
            along
        } else {
            SUBTILES - 1 + along
        };
        self.height + step + 1
    }
}

/// Only chunks that hold a tile exist, so the map has no fixed size.
/// A column holds at most one tile per height layer.
#[derive(Resource, Default)]
pub struct HyperMap {
    chunks: HashMap<IVec2, Vec<Vec<Tile>>>,
    pub doors: Vec<Doorway>,
    pub furniture: Vec<Furniture>,
    pub lifts: Vec<Lift>,
    pub hoists: Vec<Hoist>,
    /// The zone of each block (see `generator::BLOCK`); any other block is chaotic.
    pub zones: HashMap<IVec2, Zone>,
}

impl HyperMap {
    /// Every tile of a column, in no particular order.
    pub fn column(&self, at: IVec2) -> &[Tile] {
        self.chunks
            .get(&chunk_of(at))
            .map_or(&[], |chunk| &chunk[local_index(at)])
    }

    /// Adds a tile, replacing the one in the same column and height layer.
    pub fn set(&mut self, at: IVec2, tile: Tile) {
        let layer = |tile: &Tile| tile.height.div_euclid(SUBHEIGHTS);
        let column = &mut self
            .chunks
            .entry(chunk_of(at))
            .or_insert_with(|| vec![Vec::new(); CHUNK_AREA])[local_index(at)];
        column.retain(|other| layer(other) != layer(&tile));
        column.push(tile);
    }

    /// Takes out the tile at exactly this height.
    pub fn remove(&mut self, at: IVec2, height: i32) {
        if let Some(chunk) = self.chunks.get_mut(&chunk_of(at)) {
            chunk[local_index(at)].retain(|tile| tile.height != height);
        }
    }

    /// The tile whose surface is at exactly this height.
    pub fn tile(&self, at: IVec2, height: i32) -> Option<Tile> {
        self.column(at)
            .iter()
            .copied()
            .find(|tile| tile.height == height)
    }

    /// The neighbour one `step` away whose surface continues that of `tile` without a height gap.
    /// Walls between the two do not matter here.
    pub fn joined(&self, at: IVec2, tile: Tile, step: IVec2) -> Option<Tile> {
        let edge = step.max(IVec2::ZERO);
        let corners = [edge, edge + step.perp().abs()];
        self.column(at + step).iter().copied().find(|other| {
            corners
                .iter()
                .all(|&corner| tile.corner_height(corner) == other.corner_height(corner - step))
        })
    }

    /// Like [`Self::joined`], but only if no wall stands between the two tiles.
    pub fn walkable(&self, at: IVec2, tile: Tile, step: IVec2) -> Option<Tile> {
        self.joined(at, tile, step)
            .filter(|other| !tile.has_wall(step) && !other.has_wall(-step))
    }

    /// Whether a door stands on the edge of this tile. Like a wall, it is [`WALL_HEIGHT`] high.
    pub fn is_doorway(&self, at: IVec2, height: i32) -> bool {
        self.doors
            .iter()
            .any(|door| door.height == height && door.tiles().contains(&at))
    }

    /// Positions of the existing chunks, in no particular order.
    pub fn chunks(&self) -> impl Iterator<Item = IVec2> {
        self.chunks.keys().copied()
    }

    /// The tiles of one chunk with their map positions.
    pub fn tiles_in(&self, chunk: IVec2) -> impl Iterator<Item = (IVec2, Tile)> {
        (0..CHUNK)
            .flat_map(|y| (0..CHUNK).map(move |x| IVec2::new(x, y)))
            .flat_map(move |local| {
                let at = chunk * CHUNK + local;
                self.column(at).iter().map(move |&tile| (at, tile))
            })
    }

    /// Every tile of the map with its position.
    pub fn tiles(&self) -> impl Iterator<Item = (IVec2, Tile)> {
        self.chunks().flat_map(|chunk| self.tiles_in(chunk))
    }
}

fn chunk_of(tile: IVec2) -> IVec2 {
    tile.div_euclid(IVec2::splat(CHUNK))
}

fn local_index(tile: IVec2) -> usize {
    let local = tile.rem_euclid(IVec2::splat(CHUNK));
    (local.y * CHUNK + local.x) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doorways_know_the_steps_through_and_beside_them() {
        for side in DIRECTIONS {
            let door = Doorway {
                at: IVec2::new(3, -4),
                height: 0,
                side,
                model: 0,
            };
            let [first, last] = door.tiles();
            assert!(door.crossed_by(first, first + side) && door.crossed_by(last + side, first));
            assert!(!door.crossed_by(first, last) && !door.crossed_by(first, first - side));
            assert!(!door.crossed_by(first * 2 - last, first * 2 - last + side));

            let blocked: Vec<_> = door.leaf_steps().collect();
            assert_eq!(blocked.len(), 8);
            assert!(blocked.contains(&(first, first - last)));
            assert!(blocked.contains(&(last * 2 - first + side, first - last)));
            assert!(!blocked.contains(&(first, last - first)));
        }
    }

    #[test]
    fn negative_tiles_keep_their_place() {
        let mut map = HyperMap::default();
        for x in [-CHUNK - 1, -CHUNK, -1, 0, CHUNK] {
            map.set(IVec2::new(x, -1), Tile::flat(Ground::Dirt, x));
        }
        for x in [-CHUNK - 1, -CHUNK, -1, 0, CHUNK] {
            assert_eq!(map.column(IVec2::new(x, -1))[0].height, x);
        }
        assert!(map.column(IVec2::new(1, -1)).is_empty());
        assert_eq!(map.tiles().count(), 5);
    }

    #[test]
    fn columns_stack_one_tile_per_layer() {
        let mut map = HyperMap::default();
        for height in [-1, 0, SUBHEIGHTS - 1, LEVEL] {
            map.set(IVec2::ZERO, Tile::flat(Ground::Dirt, height));
        }
        let heights: Vec<_> = map.column(IVec2::ZERO).iter().map(|t| t.height).collect();
        assert_eq!(heights, [-1, SUBHEIGHTS - 1, LEVEL]);
    }

    #[test]
    fn stairs_join_only_at_their_ends() {
        let mut map = HyperMap::default();
        let low = Tile::flat(Ground::Dirt, 0);
        let high = Tile::flat(Ground::Dirt, STAIRS_RISE);
        let stairs = Tile {
            stairs: Some(IVec2::NEG_Y),
            ..low
        };
        map.set(IVec2::ZERO, stairs);
        for side in [IVec2::Y, IVec2::X] {
            map.set(side, low);
        }
        map.set(IVec2::NEG_Y, high);
        assert_eq!(map.joined(IVec2::ZERO, stairs, IVec2::Y), Some(low));
        assert_eq!(map.joined(IVec2::ZERO, stairs, IVec2::NEG_Y), Some(high));
        assert_eq!(map.joined(IVec2::ZERO, stairs, IVec2::X), None);
        assert_eq!(map.joined(IVec2::NEG_Y, high, IVec2::Y), Some(stairs));
    }

    #[test]
    fn walls_take_the_outer_subtiles_and_block_the_way() {
        let plain = Tile::flat(Ground::Dirt, 0);
        for side in DIRECTIONS {
            let tile = plain.walled(side);
            assert_eq!(
                DIRECTIONS.map(|d| tile.has_wall(d)),
                DIRECTIONS.map(|d| d == side)
            );
            let outer = (0..SUBTILES * SUBTILES)
                .map(|i| IVec2::new(i % SUBTILES, i / SUBTILES))
                .filter(|&subtile| tile.subtile_span(subtile) == (-THICKNESS, WALL_HEIGHT))
                .inspect(|subtile| {
                    assert_eq!(
                        (*subtile - IVec2::splat(SUBTILES / 2)).dot(side),
                        SUBTILES / 2
                    );
                })
                .count();
            assert_eq!(outer as i32, SUBTILES);

            let mut map = HyperMap::default();
            map.set(IVec2::ZERO, tile);
            map.set(side, plain);
            map.set(-side, plain);
            assert_eq!(map.joined(IVec2::ZERO, tile, side), Some(plain));
            assert_eq!(map.walkable(IVec2::ZERO, tile, side), None);
            assert_eq!(map.walkable(side, plain, -side), None);
            assert_eq!(map.walkable(IVec2::ZERO, tile, -side), Some(plain));
        }
    }

    #[test]
    fn stairs_climb_in_every_direction() {
        for up in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
            let tile = Tile {
                stairs: Some(up),
                ..Tile::flat(Ground::Cobble, 10)
            };
            // From the subtile and corner at the low end, walk uphill.
            let low = (IVec2::ONE - up).clamp(IVec2::ZERO, IVec2::ONE);
            for step in 0..SUBTILES {
                let subtile = low * (SUBTILES - 1) * up.abs() + up * step;
                assert_eq!(tile.subtile_height(subtile), 11 + step, "{up} {step}");
            }
            let low = low * up.abs();
            assert_eq!(tile.corner_height(low), 10);
            assert_eq!(tile.corner_height(low + up), 10 + STAIRS_RISE);
        }
    }
}
