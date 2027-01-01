//! What the city stands on, or hangs from.

use std::str::FromStr;

use bevy::prelude::*;
use rand::{RngExt, SeedableRng, rngs::StdRng};

use super::map::{LEVEL, SUBHEIGHT_SIZE, TILE_SIZE};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// The whole city floats in the air.
    #[default]
    Floating,
    /// The city hangs off an endless wall on horizontal pylons.
    Wall,
    /// The city stands on columns on a large ground platform.
    Ground,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Floating, Mode::Wall, Mode::Ground];

    /// The mode of a run without `--mode`. Its own random stream, so the city of a seed is the same
    /// whether its mode was passed or picked.
    pub fn from_seed(seed: u64) -> Self {
        Self::ALL[StdRng::seed_from_u64(seed ^ 0x30DE_0000).random_range(0..3)]
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Floating => "floating",
            Mode::Wall => "wall",
            Mode::Ground => "ground",
        }
    }

    /// The smallest and largest block of the city: block x, block y and level.
    pub(super) fn blocks(self) -> (IVec3, IVec3) {
        match self {
            Mode::Floating => (IVec3::splat(-2), IVec3::splat(2)),
            // Along the wall, with the spawn square against it.
            Mode::Wall => (IVec3::new(-3, 0, -2), IVec3::new(3, 2, 2)),
            Mode::Ground => (IVec3::new(-2, -2, 0), IVec3::new(2, 2, 4)),
        }
    }

    /// World position of the middle of the city.
    pub fn centre(self) -> Vec3 {
        let (low, high) = self.blocks();
        let middle = (low + high).as_vec3() / 2.0;
        let block = super::generator::BLOCK as f32 * TILE_SIZE;
        Vec3::new(
            middle.x * block,
            middle.z * LEVEL as f32 * SUBHEIGHT_SIZE,
            middle.y * block,
        )
    }
}

impl FromStr for Mode {
    type Err = ();

    fn from_str(name: &str) -> Result<Self, ()> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.name() == name)
            .ok_or(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_parse_and_seeds_pick_every_mode() {
        for mode in Mode::ALL {
            assert_eq!(mode.name().parse(), Ok(mode));
            assert!((0..50).any(|seed| Mode::from_seed(seed) == mode));
        }
        assert_eq!("sideways".parse::<Mode>(), Err(()));
    }
}
