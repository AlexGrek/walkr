//! Zones: districts of whole blocks that each have their own way of building. A district starts at
//! its centre block and grows outwards into whatever shape the gaps allow; the chaotic generator in
//! [`super::generator`] fills the rest of the city and links them.
//!
//! [`draw`] decides where the districts lie and what stands on each block, before anything is built;
//! [`fit_out`] adds the walls, stairs, lifts and furniture once the streets are known. Pure data.

mod building;
mod furniture;
mod industry;
mod office;
mod outdoors;
#[cfg(test)]
mod tests;

pub(super) use furniture::spawn_piece;
pub use furniture::{Furniture, FurniturePlugin, Kind};

use bevy::{
    platform::collections::{HashMap, HashSet},
    prelude::*,
};
use rand::{RngExt, rngs::StdRng, seq::IndexedRandom, seq::SliceRandom};

use super::{
    generator::{BLOCK, Square},
    map::{DIRECTIONS, Ground, HyperMap, LEVEL},
    mode::Mode,
    structure::{GIANT_WALL, Structure},
};
use building::Site;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Zone {
    /// Squares and streets at random, as everywhere between the other zones.
    Chaotic,
    /// Glazed floors of rooms along corridors, around a core with stairs and a lift.
    Office,
    /// One tall hall of racks, containers and pallets.
    Warehouse,
    /// A control tower with a lift, halls for reactors and turbines, and a yard of cooling towers.
    Powerplant,
    /// One tall hall of production lines.
    Factory,
    /// Crossing roads, lined with shops.
    Street,
    /// One open space around a fountain.
    Plaza,
}

impl Zone {
    pub const ALL: [Zone; 7] = [
        Zone::Chaotic,
        Zone::Office,
        Zone::Warehouse,
        Zone::Powerplant,
        Zone::Factory,
        Zone::Street,
        Zone::Plaza,
    ];

    /// Fewest and most blocks a district grows to. It may still take in a gap or two.
    fn size(self) -> (usize, usize) {
        match self {
            Zone::Chaotic => (0, 0),
            Zone::Plaza => (3, 5),
            Zone::Warehouse | Zone::Factory => (4, 7),
            Zone::Office | Zone::Powerplant => (5, 8),
            Zone::Street => (6, 9),
        }
    }

    fn ground(self) -> Ground {
        match self {
            Zone::Office => Ground::Carpet,
            Zone::Warehouse | Zone::Factory => Ground::Concrete,
            _ => Ground::Paving,
        }
    }
}

/// What stands on one block of a district.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plot {
    /// Block x and y.
    pub at: IVec2,
    /// Platforms above each other, from the district's base level up.
    floors: i32,
    /// Levels from the base to the roof; `None` in the open.
    roof: Option<i32>,
    /// Plots of one building share their inside; between two buildings stands a wall with a door.
    building: u32,
}

#[derive(Clone, Debug)]
pub struct District {
    pub zone: Zone,
    /// The level of the lowest floor, where the zone meets the rest of the city.
    pub base: i32,
    /// The centre first.
    pub plots: Vec<Plot>,
}

impl District {
    fn plot(&self, at: IVec2) -> Option<&Plot> {
        self.plots.iter().find(|plot| plot.at == at)
    }

    /// The platforms and roofs. Platforms of neighbouring plots touch.
    pub(super) fn squares(&self, mode: Mode) -> impl Iterator<Item = Square> {
        self.plots.iter().flat_map(move |plot| {
            let centre = plot.at * BLOCK;
            // Ten tiles each way, and the one that is left over between two plots.
            let reach = |axis: IVec2| 10 + i32::from(self.plot(plot.at - axis).is_some());
            let mut low = centre - IVec2::new(reach(IVec2::X), reach(IVec2::Y));
            if mode == Mode::Wall && plot.at.y == 0 {
                low.y = GIANT_WALL;
            }
            let ground = match plot.roof {
                Some(_) if self.zone == Zone::Powerplant => Ground::Concrete,
                _ => self.zone.ground(),
            };
            let floors = (0..plot.floors).map(move |floor| (floor, ground));
            let roof = plot.roof.map(|roof| (roof, Ground::Roof));
            floors.chain(roof).map(move |(level, ground)| Square {
                node: plot.at.extend(self.base + level),
                low,
                high: centre + 10,
                height: (self.base + level) * LEVEL,
                ground,
            })
        })
    }
}

/// The zones of a city, 3 to 5 different ones, and the districts of those that are not chaotic.
pub fn draw(rng: &mut StdRng, mode: Mode) -> (Vec<Zone>, Vec<District>) {
    let (first, last) = mode.blocks();
    let mut zones = Zone::ALL.to_vec();
    zones.shuffle(rng);
    zones.truncate(rng.random_range(3..=5));

    let blocks: Vec<IVec2> = (first.y..=last.y)
        .flat_map(|y| (first.x..=last.x).map(move |x| IVec2::new(x, y)))
        .collect();
    // The player's square stays what it is.
    let mut taken = HashSet::from([IVec2::ZERO]);
    let mut centres: Vec<(Zone, IVec2, usize)> = Vec::new();
    for &zone in zones.iter().filter(|&&zone| zone != Zone::Chaotic) {
        // The first row at the giant wall is too short for the stairs of a centre.
        let free = |gap: i32| -> Vec<IVec2> {
            let far = |at: IVec2, other: IVec2, gap| (at - other).abs().max_element() >= gap;
            blocks
                .iter()
                .copied()
                .filter(|&at| mode != Mode::Wall || at.y > 0)
                .filter(|&at| far(at, IVec2::ZERO, 2))
                .filter(|&at| centres.iter().all(|centre| far(at, centre.1, gap)))
                .collect()
        };
        let wide = free(3);
        let candidates = if wide.is_empty() { free(2) } else { wide };
        let Some(&centre) = candidates.choose(rng) else {
            continue;
        };
        let (fewest, most) = zone.size();
        centres.push((zone, centre, rng.random_range(fewest..=most)));
        taken.insert(centre);
    }

    // All grow at once, block by block, so they share the space.
    let mut shapes: Vec<Vec<IVec2>> = centres.iter().map(|centre| vec![centre.1]).collect();
    for _ in 0..centres.iter().map(|centre| centre.2).max().unwrap_or(0) {
        for (shape, &(zone, centre, size)) in shapes.iter_mut().zip(&centres) {
            if shape.len() >= size {
                continue;
            }
            let free = |at: &IVec2| blocks.contains(at) && !taken.contains(at);
            let mut next: Vec<IVec2> = shape
                .iter()
                .flat_map(|&at| DIRECTIONS.map(|side| at + side))
                .filter(free)
                .collect();
            let touching = |at: IVec2| {
                let sides = DIRECTIONS.into_iter();
                sides.filter(|&side| shape.contains(&(at + side))).count()
            };
            match zone {
                // Two straight roads, while there is room.
                Zone::Street if next.iter().any(|at| (at - centre).min_element() == 0) => {
                    next.retain(|at| (at - centre).min_element() == 0);
                }
                // Compact.
                Zone::Plaza => {
                    let best = next.iter().map(|&at| touching(at)).max();
                    next.retain(|&at| Some(touching(at)) == best);
                }
                _ => {}
            }
            if let Some(&at) = next.choose(rng) {
                shape.push(at);
                taken.insert(at);
            }
        }
    }
    // Gaps that a district nearly encloses become part of it.
    for &at in &blocks {
        let around = |shape: &Vec<IVec2>| {
            let sides = DIRECTIONS.into_iter();
            sides.filter(|&side| shape.contains(&(at + side))).count() >= 3
        };
        if !taken.contains(&at)
            && let Some(shape) = shapes.iter_mut().find(|shape| around(shape))
        {
            shape.push(at);
            taken.insert(at);
        }
    }

    let districts = centres
        .iter()
        .zip(shapes)
        .map(|(&(zone, ..), shape)| {
            let mut plots: Vec<Plot> = Vec::new();
            for (i, at) in shape.into_iter().enumerate() {
                let beside = plots
                    .iter()
                    .filter(|plot| (plot.at - at).abs().element_sum() == 1)
                    .map(|plot| plot.floors)
                    .max();
                let (floors, roof, building) = match zone {
                    // Lower away from the centre. Each floor continues one next to it, so the
                    // stairs in the centre reach it.
                    Zone::Office => {
                        let floors =
                            beside.map_or(3, |most| rng.random_range(1.max(most - 1)..=most));
                        (floors, Some(floors), 0)
                    }
                    Zone::Warehouse | Zone::Factory => (1, Some(2), 0),
                    Zone::Powerplant if i == 0 => (3, Some(3), 0),
                    Zone::Powerplant if i <= 2 => (1, Some(3), 1),
                    _ => (1, None, 0),
                };
                plots.push(Plot {
                    at,
                    floors,
                    roof,
                    building,
                });
            }
            let height = plots.iter().filter_map(|plot| plot.roof).max().unwrap_or(1);
            // Only a roof may lie above the last level.
            let base = if mode == Mode::Ground {
                0
            } else {
                rng.random_range(first.z..=last.z + 1 - height)
            };
            District { zone, base, plots }
        })
        .collect();
    (zones, districts)
}

/// Where streets reach the squares of the zones, by node and side, and whether a door may go there.
pub type Entrances = HashMap<(IVec3, IVec2), bool>;

/// Everything above the bare platforms of the districts.
/// `loose` is the random stream of the crates.
pub(super) fn fit_out(
    rng: &mut StdRng,
    loose: &mut StdRng,
    map: &mut HyperMap,
    structure: &mut Structure,
    districts: &[District],
    squares: &[Square],
    entrances: &Entrances,
) {
    for district in districts {
        for plot in &district.plots {
            map.zones.insert(plot.at, district.zone);
        }
        let mut site = Site::new(rng, map, structure, district, squares, entrances);
        match district.zone {
            Zone::Chaotic => {}
            Zone::Office => office::build(&mut site),
            Zone::Warehouse => industry::warehouse(&mut site),
            Zone::Factory => industry::factory(&mut site),
            Zone::Powerplant => industry::powerplant(&mut site),
            Zone::Street => outdoors::street(&mut site),
            Zone::Plaza => outdoors::plaza(&mut site),
        }
        site.rng = &mut *loose;
        industry::crates(&mut site, district.zone);
        site.settle();
    }
}
