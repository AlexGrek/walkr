//! What holds the city up: pylons out of the giant wall, or columns on the ground platform.
//! Pure data here; `spawn.rs` turns it into entities.
//!
//! Parts of the map will be destructible in the future. This module is the groundwork: it records
//! what rests on what, so that code which removes a part or a member can tell what has lost its
//! support, and every member is an entity of its own. The platforms are not ready for it: they still
//! share one collider, see [`super::mesh::collider`].

pub(super) mod spawn;

use bevy::{platform::collections::HashMap, prelude::*};

use super::{
    generator::{BLOCK, Square},
    map::{LEVEL, SUBHEIGHTS, THICKNESS},
    mode::Mode,
};

/// The giant wall's face is the low edge of this row of tiles (map y); nothing lies beyond it.
pub const GIANT_WALL: i32 = -6;
/// Pylons run this many tiles to either side of a block's centre line: under every square, which
/// covers at least 3 tiles each way, and clear of the streets, which cover at most 2.
const PYLON_OFFSET: i32 = 3;
/// Height of a pylon in subheights. Together with a slab it leaves exactly a wall's height between
/// two levels.
const PYLON_DEPTH: i32 = SUBHEIGHTS / 2;
/// Columns stand this many tiles off a block's centre on both axes: on every square, which covers at
/// least 2 tiles each way, and clear of the streets, which end outside the squares.
const COLUMN_OFFSET: i32 = 2;
/// Width of the widest column, in metres.
pub const COLUMN_WIDTH: f32 = 0.72;
/// Loads, in tiles, from which a member is built solid.
const HEAVY_PYLON: u32 = 200;
const HEAVY_COLUMN: u32 = 70;

/// What a part or member rests on. The indices point into [`Structure`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    /// The giant wall or the ground platform, which never give way.
    Anchor,
    Part(usize),
    Member(usize),
}

/// A square or a street. Any one of its supports is enough to hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub held_by: Vec<Support>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Horizontal, a solid box beam.
    Girder,
    /// Horizontal, a steel lattice with a deck on top.
    Truss,
    /// Upright, square and concrete.
    Pillar,
    /// Upright and round.
    Column,
    /// Upright, a steel lattice like that of a power line.
    Mast,
}

/// A beam or column: a box of whole tiles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub kind: Kind,
    /// Corner tiles, both inclusive.
    pub from: IVec2,
    pub to: IVec2,
    /// Bottom and top, in subheights.
    pub low: i32,
    pub high: i32,
    /// The mass it carries, in tiles.
    pub load: u32,
    pub rests_on: Support,
}

impl Member {
    pub fn is_upright(&self) -> bool {
        matches!(self.kind, Kind::Pillar | Kind::Column | Kind::Mast)
    }
}

/// A street as the generator built it: its size and the indices of the squares it joins.
pub struct Street {
    pub tiles: usize,
    pub ends: [usize; 2],
}

#[derive(Resource, Default, Debug, PartialEq, Eq)]
pub struct Structure {
    /// The squares, then the streets, in the order they were built.
    pub parts: Vec<Part>,
    pub members: Vec<Member>,
    /// Space kept free for something else, such as an elevator shaft: corner tiles (both
    /// inclusive), bottom and top. Not members, so nothing is built for them.
    pub reserved: Vec<(IVec2, IVec2, i32, i32)>,
    /// Space that furniture takes up, like `reserved`.
    pub furnished: Vec<(IVec2, IVec2, i32, i32)>,
    /// Bottom and top of everything above, by column.
    filled: HashMap<IVec2, Vec<(i32, i32)>>,
    /// Whether the giant wall fills everything beyond [`GIANT_WALL`].
    walled: bool,
}

impl Structure {
    pub(super) fn support(mode: Mode, squares: &[Square], streets: &[Street]) -> Self {
        let mut structure = Self {
            walled: mode == Mode::Wall,
            ..default()
        };
        let held_by = Vec::new();
        structure.parts = vec![Part { held_by }; squares.len()];
        // Every square carries half of each street that ends at it.
        let mut loads: Vec<u32> = squares.iter().map(|s| s.tiles().count() as u32).collect();
        for street in streets {
            structure.parts.push(Part {
                held_by: street.ends.map(Support::Part).to_vec(),
            });
            for end in street.ends {
                loads[end] += street.tiles as u32 / 2;
            }
        }
        match mode {
            Mode::Floating => {}
            Mode::Wall => structure.lay_pylons(squares, &loads),
            Mode::Ground => structure.raise_columns(squares, loads),
        }
        for i in 0..structure.members.len() {
            let member = &structure.members[i];
            let (from, to, low, high) = (member.from, member.to, member.low, member.high);
            structure.fill(from, to, low, high);
        }
        structure
    }

    /// Two pylons per column of blocks and level, from the giant wall to the farthest square there.
    fn lay_pylons(&mut self, squares: &[Square], loads: &[u32]) {
        let (first, last) = Mode::Wall.blocks();
        // A roof may lie a level above the last one.
        for level in first.z..=last.z + 1 {
            for x in first.x..=last.x {
                let carried: Vec<usize> = (0..squares.len())
                    .filter(|&i| (squares[i].node.x, squares[i].node.z) == (x, level))
                    .collect();
                let Some(end) = carried.iter().map(|&i| squares[i].high.y).max() else {
                    continue;
                };
                let load = carried.iter().map(|&i| loads[i]).sum::<u32>() / 2;
                let high = level * LEVEL - THICKNESS;
                for side in [-PYLON_OFFSET, PYLON_OFFSET] {
                    for &i in &carried {
                        self.parts[i]
                            .held_by
                            .push(Support::Member(self.members.len()));
                    }
                    self.members.push(Member {
                        kind: if load >= HEAVY_PYLON {
                            Kind::Girder
                        } else {
                            Kind::Truss
                        },
                        from: IVec2::new(x * BLOCK + side, GIANT_WALL),
                        to: IVec2::new(x * BLOCK + side, end),
                        low: high - PYLON_DEPTH,
                        high,
                        load,
                        rests_on: Support::Anchor,
                    });
                }
            }
        }
    }

    /// Four columns under every square, down to the next square of its block or to the ground.
    fn raise_columns(&mut self, squares: &[Square], mut loads: Vec<u32>) {
        // From the top down, so that the load of a square is complete when its turn comes.
        let mut order: Vec<usize> = (0..squares.len()).collect();
        order.sort_by_key(|&i| -squares[i].node.z);
        for i in order {
            let square = &squares[i];
            if square.node.z == 0 {
                self.parts[i].held_by.push(Support::Anchor);
                continue;
            }
            let below = (0..squares.len())
                .filter(|&j| squares[j].node.truncate() == square.node.truncate())
                .filter(|&j| squares[j].node.z < square.node.z)
                .max_by_key(|&j| squares[j].node.z);
            let load = loads[i] / 4;
            let (low, rests_on) = below.map_or((0, Support::Anchor), |j| {
                (squares[j].height, Support::Part(j))
            });
            let high = square.height - THICKNESS;
            let kind = if load >= HEAVY_COLUMN {
                Kind::Pillar
            } else if high - low > LEVEL {
                Kind::Mast
            } else {
                Kind::Column
            };
            for corner in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
                let at = square.node.truncate() * BLOCK + IVec2::from(corner) * COLUMN_OFFSET;
                self.parts[i]
                    .held_by
                    .push(Support::Member(self.members.len()));
                self.members.push(Member {
                    kind,
                    from: at,
                    to: at,
                    low,
                    high,
                    load,
                    rests_on,
                });
                if let Some(j) = below {
                    loads[j] += load;
                }
            }
        }
    }

    /// Keeps a box of columns free between two heights; [`Self::fills`] reports it from then on.
    pub fn reserve(&mut self, from: IVec2, to: IVec2, low: i32, high: i32) {
        self.reserved.push((from.min(to), from.max(to), low, high));
        self.fill(from.min(to), from.max(to), low, high);
    }

    /// Like [`Self::reserve`], for furniture.
    pub fn furnish(&mut self, from: IVec2, to: IVec2, low: i32, high: i32) {
        self.furnished.push((from, to, low, high));
        self.fill(from, to, low, high);
    }

    fn fill(&mut self, from: IVec2, to: IVec2, low: i32, high: i32) {
        for y in from.y..=to.y {
            for x in from.x..=to.x {
                let column = self.filled.entry(IVec2::new(x, y)).or_default();
                column.push((low, high));
            }
        }
    }

    /// Whether a member, a reserved box, furniture or the giant wall takes up any of this column between two
    /// heights.
    pub fn fills(&self, at: IVec2, low: i32, high: i32) -> bool {
        self.walled && at.y < GIANT_WALL
            || self
                .filled
                .get(&at)
                .is_some_and(|column| column.iter().any(|&(l, h)| l < high && low < h))
    }

    /// The tiles that members stand on, as column and height.
    pub fn footprints(&self) -> impl Iterator<Item = (IVec2, i32)> {
        self.members
            .iter()
            .filter(|member| member.is_upright())
            .map(|member| (member.from, member.low))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        build,
        map::{HyperMap, WALL_HEIGHT},
    };

    const SEEDS: std::ops::Range<u64> = 0..50;

    fn supported_cities() -> impl Iterator<Item = (String, HyperMap, Structure)> {
        [Mode::Wall, Mode::Ground].into_iter().flat_map(|mode| {
            SEEDS.map(move |seed| {
                let (map, structure) = build(seed, mode);
                (format!("seed {seed} {mode:?}"), map, structure)
            })
        })
    }

    /// How many parts have no chain of supports down to an anchor, with one member taken out.
    fn hanging(structure: &Structure, removed: Option<usize>) -> usize {
        let Structure { parts, members, .. } = structure;
        let mut held = vec![false; parts.len()];
        loop {
            let holds = |support: &Support| match *support {
                Support::Anchor => true,
                Support::Part(i) => held[i],
                Support::Member(i) => {
                    Some(i) != removed
                        && match members[i].rests_on {
                            Support::Part(part) => held[part],
                            other => other == Support::Anchor,
                        }
                }
            };
            let next: Vec<bool> = parts
                .iter()
                .map(|part| part.held_by.iter().any(holds))
                .collect();
            if next == held {
                return held.iter().filter(|&&held| !held).count();
            }
            held = next;
        }
    }

    #[test]
    fn nothing_hangs_in_the_air() {
        for (city, _, structure) in supported_cities() {
            assert!(!structure.members.is_empty());
            assert_eq!(hanging(&structure, None), 0, "{city}");
            // Every platform has a support to spare.
            for member in 0..structure.members.len() {
                assert_eq!(hanging(&structure, Some(member)), 0, "{city}");
            }
        }
        let (_, floating) = build(1, Mode::Floating);
        assert!(floating.members.is_empty() && hanging(&floating, None) > 0);
    }

    #[test]
    fn members_touch_what_they_carry_and_rest_on() {
        for (city, map, structure) in supported_cities() {
            for (i, part) in structure.parts.iter().enumerate() {
                for support in &part.held_by {
                    let &Support::Member(m) = support else {
                        continue;
                    };
                    let member = &structure.members[m];
                    // Its top meets the underside of a slab.
                    let slab = (member.from.y..=member.to.y).any(|y| {
                        map.column(IVec2::new(member.from.x, y))
                            .iter()
                            .any(|tile| tile.height - tile.thickness == member.high)
                    });
                    assert!(slab, "{city}: part {i} on {member:?}");
                }
            }
            for (at, height) in structure.footprints() {
                let found = map.column(at).iter().any(|tile| tile.height == height);
                assert!(found, "{city}: nothing below the column at {at}");
            }
        }
    }

    #[test]
    fn members_leave_headroom_and_cross_no_tiles() {
        for (city, map, structure) in supported_cities() {
            for member in &structure.members {
                for y in member.from.y..=member.to.y {
                    for tile in map.column(IVec2::new(member.from.x, y)) {
                        let bottom = tile.height - tile.thickness;
                        let top = tile
                            .corner_height(IVec2::ZERO)
                            .max(tile.corner_height(IVec2::ONE));
                        let crosses = bottom < member.high && top > member.low;
                        assert!(!crosses, "{city}: {member:?} {tile:?}");
                        let upright = member.from == member.to;
                        let room = upright || top > member.low || member.low - top >= WALL_HEIGHT;
                        assert!(room, "{city}: {member:?} {tile:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn loads_decide_the_kind_and_every_kind_turns_up() {
        let members: Vec<_> = supported_cities().flat_map(|(.., s)| s.members).collect();
        for kind in [
            Kind::Girder,
            Kind::Truss,
            Kind::Pillar,
            Kind::Column,
            Kind::Mast,
        ] {
            let loads = members.iter().filter(|m| m.kind == kind).map(|m| m.load);
            let count = loads.clone().count();
            println!(
                "{kind:?}: {count}, loads {:?} to {:?}",
                loads.clone().min(),
                loads.max()
            );
            assert!(count > members.len() / 50, "{kind:?}: {count}");
        }
    }
}
