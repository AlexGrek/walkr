//! Seeded tints for the city surfaces and its night lighting.

use bevy::prelude::*;

use crate::{core::session::game_start, world::WorldConfig};

const HUES: [f32; 6] = [24.0, 53.0, 146.0, 192.0, 251.0, 306.0];

#[derive(Clone, Copy)]
pub(crate) struct CityPalette {
    hue: f32,
}

impl CityPalette {
    pub(crate) fn from_seed(seed: u64) -> Self {
        // Mix all seed bits with SplitMix64 independently of world generation.
        let bits = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let bits = (bits ^ (bits >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let bits = (bits ^ (bits >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let bits = bits ^ (bits >> 31);
        Self {
            hue: HUES[(bits % HUES.len() as u64) as usize],
        }
    }

    pub(crate) fn sky(self) -> Color {
        Color::hsl(self.hue, 0.26, 0.025)
    }

    pub(crate) fn fog(self) -> DistanceFog {
        DistanceFog {
            color: Color::hsla(self.hue, 0.22, 0.11, 0.55),
            falloff: FogFalloff::ExponentialSquared { density: 0.012 },
            ..default()
        }
    }

    pub(crate) fn surface_tint(self) -> Color {
        Color::hsl(self.hue, 0.18, 0.82)
    }

    pub(crate) fn ambient_light(self) -> Color {
        Color::hsl(self.hue, 0.25, 0.75)
    }

    pub(crate) fn moonlight(self) -> Color {
        Color::hsl(self.hue, 0.18, 0.76)
    }

    pub(crate) fn neon(self, hue_offset: f32) -> Color {
        Color::hsl((self.hue + hue_offset).rem_euclid(360.0), 0.74, 0.56)
    }
}

pub(crate) struct CityPalettePlugin;

impl Plugin for CityPalettePlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(start, set_sky);
    }
}

fn set_sky(mut commands: Commands, config: Res<WorldConfig>) {
    commands.insert_resource(ClearColor(CityPalette::from_seed(config.seed).sky()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_are_repeatable_and_use_the_full_hue_range() {
        let mut seen = [false; HUES.len()];
        for seed in (0..64).chain([u64::MAX]) {
            let palette = CityPalette::from_seed(seed);
            assert_eq!(palette.hue, CityPalette::from_seed(seed).hue);
            seen[HUES.iter().position(|&hue| hue == palette.hue).unwrap()] = true;
        }
        assert!(seen.into_iter().all(|used| used));
    }
}
