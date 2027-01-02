//! Hand-made maps for tests: a [`MapPart`] is a TOML file of tiles and doors. `--map FILE ...` plays
//! some of them, put together, instead of a generated city; headless tests insert one as a resource.

use std::{ffi::OsString, fs, path::Path};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::{
    doors::MODELS,
    hoists::Hoist,
    lifts::Lift,
    map::{DIRECTIONS, Doorway, Ground, HyperMap, THICKNESS, Tile, WallMaterial},
    zones::Furniture,
};

/// Longest edge of a block, so that a typing error does not fill the memory.
const MAX_SIZE: i32 = 256;

/// Exists only on a hand-made map.
#[derive(Resource, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct MapPart {
    /// What the seed adds, as it does to a city. Nothing by default.
    pub extras: Vec<Extra>,
    /// Later blocks replace earlier ones where they overlap.
    pub tiles: Vec<Block>,
    pub doors: Vec<Door>,
    pub furniture: Vec<Furniture>,
    pub lifts: Vec<Lift>,
    pub hoists: Vec<Hoist>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Extra {
    Pipes,
    /// The power grid with its lamps.
    Power,
    Props,
    Enemies,
    /// The elevators and monorails, with the server; the player arrives at the first station.
    Stations,
}

/// A rectangle of equal tiles. Heights are in subheights, 10 to 0.9 m.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Block {
    /// The lowest corner, in tiles.
    at: [i32; 2],
    #[serde(default = "single")]
    size: [i32; 2],
    ground: Ground,
    #[serde(default)]
    height: i32,
    /// Uphill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stairs: Option<Side>,
    #[serde(default = "slab")]
    thickness: i32,
    /// Every tile of the block has a wall on each of these sides.
    #[serde(default)]
    walls: Vec<Side>,
    /// How far walls hang below the slab on each side, in the order +x, -x, +y, -y.
    #[serde(default)]
    drops: [i32; 4],
    #[serde(default)]
    material: WallMaterial,
}

fn single() -> [i32; 2] {
    [1, 1]
}

fn slab() -> i32 {
    THICKNESS
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Door {
    /// The first of the two tiles it opens from; the next one follows along +x or +y.
    at: [i32; 2],
    #[serde(default)]
    height: i32,
    side: Side,
    /// A file name from `doors::MODELS`, such as `door_planks`.
    model: String,
}

/// In the order of [`DIRECTIONS`].
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    #[serde(rename = "+x")]
    East,
    #[serde(rename = "-x")]
    West,
    #[serde(rename = "+y")]
    South,
    #[serde(rename = "-y")]
    North,
}

impl Side {
    const ALL: [Side; 4] = [Side::East, Side::West, Side::South, Side::North];

    fn direction(self) -> IVec2 {
        DIRECTIONS[self as usize]
    }

    fn of(direction: IVec2) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|side| side.direction() == direction)
    }
}

impl MapPart {
    /// The files after `--map`, put together. `None` without that option.
    pub fn from_args(args: impl IntoIterator<Item = OsString>) -> Result<Option<Self>, String> {
        let mut args = args.into_iter().skip_while(|arg| arg != "--map");
        if args.next().is_none() {
            return Ok(None);
        }
        let mut whole = Self::default();
        let mut files = 0;
        for path in args.take_while(|arg| !arg.as_encoded_bytes().starts_with(b"--")) {
            let error = |error: String| format!("--map: `{}`: {error}", path.display());
            let text = fs::read_to_string(Path::new(&path)).map_err(|e| error(e.to_string()))?;
            let part = Self::from_toml(&text).map_err(error)?;
            whole.extras.extend(part.extras);
            whole.tiles.extend(part.tiles);
            whole.doors.extend(part.doors);
            whole.furniture.extend(part.furniture);
            whole.lifts.extend(part.lifts);
            whole.hoists.extend(part.hoists);
            files += 1;
        }
        if files == 0 {
            return Err("--map needs at least one path".into());
        }
        let map = whole.map().map_err(|error| format!("--map: {error}"))?;
        if !map.column(IVec2::ZERO).iter().any(|tile| tile.height == 0) {
            return Err(
                "--map: the player spawns on tile [0, 0] at height 0, put one there".into(),
            );
        }
        Ok(Some(whole))
    }

    pub fn from_toml(text: &str) -> Result<Self, String> {
        // Windows editors like to add a byte order mark.
        toml::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| error.to_string())
    }

    pub fn map(&self) -> Result<HyperMap, String> {
        let mut map = HyperMap::default();
        for block in &self.tiles {
            let (at, size) = (IVec2::from(block.at), IVec2::from(block.size));
            if size != size.clamp(IVec2::ONE, IVec2::splat(MAX_SIZE)) {
                return Err(format!(
                    "tiles at {at}: size must be 1 to {MAX_SIZE} each way"
                ));
            }
            if block.drops.iter().any(|&drop| drop < 0) {
                return Err(format!("tiles at {at}: drops must not be negative"));
            }
            if block.thickness < 1 {
                return Err(format!("tiles at {at}: thickness must be at least 1"));
            }
            let flat = Tile {
                stairs: block.stairs.map(Side::direction),
                thickness: block.thickness,
                drops: block.drops,
                material: block.material,
                ..Tile::flat(block.ground, block.height)
            };
            let tile = block
                .walls
                .iter()
                .fold(flat, |tile, side| tile.walled(side.direction()));
            for y in 0..size.y {
                for x in 0..size.x {
                    map.set(at + IVec2::new(x, y), tile);
                }
            }
        }
        for door in &self.doors {
            let model = MODELS
                .iter()
                .position(|model| model.file == door.model)
                .ok_or_else(|| format!("no door model `{}`", door.model))?;
            let way = Doorway {
                at: door.at.into(),
                height: door.height,
                side: door.side.direction(),
                model,
            };
            let fits = way.tiles().into_iter().all(|at| {
                map.column(at).iter().any(|tile| {
                    tile.height == way.height && tile.stairs.is_none() && !tile.has_wall(way.side)
                })
            });
            if !fits {
                return Err(format!(
                    "door at {}: both its tiles need a flat floor at height {} and no wall on its side",
                    way.at, way.height
                ));
            }
            map.doors.push(way);
        }
        map.furniture.clone_from(&self.furniture);
        map.lifts.clone_from(&self.lifts);
        map.hoists.clone_from(&self.hoists);
        Ok(map)
    }
}

/// Everything in the map, with equal tiles in a row joined into one block.
impl From<&HyperMap> for MapPart {
    fn from(map: &HyperMap) -> Self {
        let mut tiles: Vec<_> = map.tiles().collect();
        tiles.sort_by_key(|(at, tile)| (tile.height, at.y, at.x));
        let mut blocks: Vec<Block> = Vec::new();
        for (at, tile) in tiles {
            let block = Block {
                at: at.into(),
                size: single(),
                ground: tile.ground,
                height: tile.height,
                stairs: tile.stairs.and_then(Side::of),
                thickness: tile.thickness,
                walls: Side::ALL
                    .into_iter()
                    .filter(|side| tile.has_wall(side.direction()))
                    .collect(),
                drops: tile.drops,
                material: tile.material,
            };
            if let Some(last) = blocks.last_mut()
                && last.size[0] < MAX_SIZE
                && *last
                    == (Block {
                        at: [block.at[0] - last.size[0], block.at[1]],
                        size: last.size,
                        ..block.clone()
                    })
            {
                last.size[0] += 1;
            } else {
                blocks.push(block);
            }
        }
        let doors = map.doors.iter().filter_map(|way| {
            Some(Door {
                at: way.at.into(),
                height: way.height,
                side: Side::of(way.side)?,
                model: MODELS[way.model].file.into(),
            })
        });
        Self {
            extras: Vec::new(),
            tiles: blocks,
            doors: doors.collect(),
            furniture: map.furniture.clone(),
            lifts: map.lifts.clone(),
            hoists: map.hoists.clone(),
        }
    }
}

/// Run condition: whether the map gets this from the seed. A generated city gets everything.
pub fn wants(extra: Extra) -> impl Fn(Option<Res<MapPart>>) -> bool + Clone {
    move |part| part.is_none_or(|part| part.extras.contains(&extra))
}

#[cfg(test)]
mod tests;
