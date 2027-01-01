//! How the ground and each wall material look. The textures repeat and hold only shades of grey;
//! [`super::faces`] lays them out in voxels, so merged faces still show their pattern.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use rand::{RngExt, SeedableRng, rngs::StdRng};

use super::map::WallMaterial;

/// Voxels along an edge of every texture, a power of two. They repeat every 11.5 m.
pub const VOXELS: u32 = 64;
/// How much lighter or darker than its ground a voxel can be.
pub const SHADES: f32 = 0.12;
/// Texels along a voxel in the patterned textures, a power of two.
const DETAIL: u32 = 4;
/// How much of what is behind frosted glass it hides.
const GLASS_ALPHA: f32 = 0.72;

/// The material of the ground (`None`) or of walls. `tint` is that of the city.
pub fn surface(
    material: Option<WallMaterial>,
    tint: Color,
    images: &mut Assets<Image>,
) -> StandardMaterial {
    let color = match material {
        // The ground has its colours in the mesh.
        None => Color::WHITE,
        Some(WallMaterial::Concrete) => Color::srgb(0.68, 0.68, 0.67),
        Some(WallMaterial::Brick) => Color::srgb(0.66, 0.30, 0.22),
        Some(WallMaterial::Metal) => Color::srgb(0.62, 0.66, 0.70),
        Some(WallMaterial::Wood) => Color::srgb(0.62, 0.42, 0.24),
        Some(WallMaterial::Glass) => Color::srgb(0.74, 0.86, 0.90).with_alpha(GLASS_ALPHA),
    };
    let (color, tint) = (color.to_linear(), tint.to_linear());
    let (roughness, metallic) = match material {
        Some(WallMaterial::Metal) => (0.35, 0.6),
        Some(WallMaterial::Glass) => (0.4, 0.0),
        _ => (0.95, 0.0),
    };
    StandardMaterial {
        base_color: LinearRgba {
            red: color.red * tint.red,
            green: color.green * tint.green,
            blue: color.blue * tint.blue,
            alpha: color.alpha,
        }
        .into(),
        base_color_texture: Some(images.add(pattern(material))),
        perceptual_roughness: roughness,
        metallic,
        alpha_mode: if material == Some(WallMaterial::Glass) {
            AlphaMode::Blend
        } else {
            AlphaMode::Opaque
        },
        ..default()
    }
}

fn pattern(material: Option<WallMaterial>) -> Image {
    let mut rng = StdRng::seed_from_u64(0);
    let noise: Vec<f32> = (0..VOXELS * VOXELS)
        .map(|_| rng.random_range(1.0 - SHADES..=1.0 + SHADES) / (1.0 + SHADES))
        .collect();
    let noise = |x: u32, y: u32| noise[(y % VOXELS * VOXELS + x % VOXELS) as usize];
    match material {
        // One shade per voxel.
        None | Some(WallMaterial::Concrete) => texture(1, noise),
        // Bricks two voxels long and one high, each course shifted by half a brick.
        Some(WallMaterial::Brick) => texture(DETAIL, |x, y| {
            let course = y / DETAIL;
            let x = (x + course % 2 * DETAIL) % (VOXELS * DETAIL);
            let mortar = x.is_multiple_of(2 * DETAIL) || y.is_multiple_of(DETAIL);
            if mortar {
                0.45
            } else {
                noise(x / (2 * DETAIL), course)
            }
        }),
        // Plates four voxels wide and eight high, with dark seams.
        Some(WallMaterial::Metal) => texture(DETAIL, |x, y| {
            let (width, height) = (4 * DETAIL, 8 * DETAIL);
            if x % width == 0 || y % height == 0 {
                0.4
            } else {
                noise(x / width, y / height)
            }
        }),
        // Upright boards one voxel wide, with streaks of grain.
        Some(WallMaterial::Wood) => texture(DETAIL, |x, y| {
            if x % DETAIL == 0 {
                0.5
            } else {
                noise(x / DETAIL, 0) * noise(x, y / (4 * DETAIL) + 1)
            }
        }),
        // Fine grain.
        Some(WallMaterial::Glass) => texture(DETAIL, noise),
    }
}

/// A repeating texture of [`VOXELS`] voxels a side, each `detail` texels wide. `shade` gives the
/// brightness of a texel; row 0 is the lowest. Far away the shades fade into their average.
fn texture(detail: u32, shade: impl Fn(u32, u32) -> f32) -> Image {
    let size = VOXELS * detail;
    let mut level: Vec<f32> = (0..size * size)
        .map(|i| shade(i % size, i / size))
        .collect();
    let mut image = Image::new_fill(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[255; 4],
        // Linear: the shades multiply linear colours.
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    // All mip levels one after another, each half as wide as the one before.
    let (mut data, mut width) = (Vec::new(), size as usize);
    loop {
        for shade in &level {
            let grey = (shade * 255.0).round() as u8;
            data.extend([grey, grey, grey, 255]);
        }
        if width == 1 {
            break;
        }
        let at = |x: usize, y: usize| level[y * width + x];
        let half = width / 2;
        level = (0..half * half)
            .map(|i| (i % half * 2, i / half * 2))
            .map(|(x, y)| (at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1)) / 4.0)
            .collect();
        width = half;
    }
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = size.ilog2() + 1;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        // Crisp voxels up close.
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}
