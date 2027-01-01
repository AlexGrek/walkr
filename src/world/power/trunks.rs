//! Trunk cables: power from outside the city. They come out of the giant wall along the pylons, or
//! out of the ground up the columns, and branch off below the platforms to poles on their rims.

use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use rand::{RngExt, SeedableRng, rngs::StdRng};

use super::Wire;
use super::generator::{HUG, Pole, centre, hug_clear, solid};
use crate::world::{
    generator::BLOCK,
    map::{SUBHEIGHT_SIZE, THICKNESS, TILE_SIZE},
    pipes::PipeMap,
    structure::{COLUMN_WIDTH, GIANT_WALL, Member, Structure},
};

/// Share of pylons, and of stacks of columns, that carry a trunk.
const TRUNK_CHANCE: f64 = 0.7;
/// How far from a support its branches reach a rim, in tiles.
const BRANCH_REACH: i32 = 5;

#[derive(Default)]
pub struct Trunks {
    pub wires: Vec<Wire>,
    /// Indices of the poles fed from below; each needs a riser.
    pub fed: Vec<usize>,
    /// Where the trunks that feed something come in; a trunk with no branch lays no wire.
    pub feeds: Vec<Vec3>,
}

/// `taken` are the poles that something else feeds already.
pub fn lay(
    structure: &Structure,
    pipes: &PipeMap,
    poles: &[Pole],
    taken: &HashSet<usize>,
    seed: u64,
) -> Trunks {
    // A stream of its own: a city without supports stays the same.
    let mut rng = StdRng::seed_from_u64(seed ^ 0x7200_0000);
    let mut trunks = Trunks::default();
    let mut taken = taken.clone();
    let mut stacks: HashMap<IVec2, Vec<&Member>> = HashMap::new();
    for member in &structure.members {
        stacks.entry(member.from).or_default().push(member);
    }
    // Members come in a fixed order, unlike the stacks.
    for member in &structure.members {
        let upright = member.is_upright();
        // The side facing away from the middle of the block.
        let side = if member.from.x.rem_euclid(BLOCK) < BLOCK / 2 {
            IVec2::X
        } else {
            IVec2::NEG_X
        };
        // A stack is handled once, with its lowest column.
        if upright && member.low != 0 || !rng.random_bool(TRUNK_CHANCE) {
            continue;
        }
        // Beside a column it stays within the column's own tile, out of everyone's way.
        let half = if upright {
            COLUMN_WIDTH / 2.0
        } else {
            TILE_SIZE / 2.0
        };
        let x = centre(member.from).x + side.x as f32 * (half + HUG);
        let below = |high: i32| high as f32 * SUBHEIGHT_SIZE - HUG;
        let source = if upright {
            Vec3::new(x, 0.0, centre(member.from).y)
        } else {
            Vec3::new(x, below(member.high), GIANT_WALL as f32 * TILE_SIZE)
        };

        // Where branches leave the trunk, with the distance from its source.
        let mut stops = vec![(0.0, source)];
        let carriers: &[&Member] = if upright {
            &stacks[&member.from]
        } else {
            &[member]
        };
        for carrier in carriers {
            let mut served = HashSet::new();
            for (i, pole) in poles.iter().enumerate() {
                let off = (pole.at.x - member.from.x) * side.x;
                let along = if upright {
                    (pole.at.y - member.from.y).abs() <= 2 * BRANCH_REACH
                } else {
                    (member.from.y..=member.to.y).contains(&pole.at.y)
                };
                // One pole per platform, which is one block along a pylon.
                let block = (pole.at.y + BLOCK / 2).div_euclid(BLOCK);
                if pole.out != side
                    || pole.height != carrier.high + THICKNESS
                    || !(0..=BRANCH_REACH).contains(&off)
                    || !along
                    || taken.contains(&i)
                    || served.contains(&block)
                {
                    continue;
                }
                let foot = pole.riser().from;
                let y = below(carrier.high);
                let rim = centre(pole.at).x + side.x as f32 * (TILE_SIZE / 2.0 + HUG);
                let tap = if upright {
                    source.with_y(y)
                } else {
                    Vec3::new(x, y, foot.z)
                };
                let path = [
                    tap,
                    Vec3::new(x, y, foot.z),
                    Vec3::new(rim, y, foot.z),
                    Vec3::new(rim, foot.y, foot.z),
                    foot,
                ];
                let branch = solid(path.windows(2).map(|ends| straight(ends[0], ends[1])));
                if branch.iter().all(|wire| hug_clear(pipes, wire))
                    && hug_clear(pipes, &straight(source, tap))
                {
                    served.insert(block);
                    taken.insert(i);
                    trunks.fed.push(i);
                    trunks.wires.extend(branch);
                    stops.push((source.distance(tap), tap));
                }
            }
        }
        // Cut where the branches leave, so that every joint is a shared end.
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        let cuts = stops.windows(2).map(|ends| straight(ends[0].1, ends[1].1));
        trunks.wires.extend(solid(cuts));
        if stops.len() > 1 {
            trunks.feeds.push(source);
        }
    }
    trunks
}

fn straight(from: Vec3, to: Vec3) -> Wire {
    Wire { from, to, sag: 0.0 }
}
