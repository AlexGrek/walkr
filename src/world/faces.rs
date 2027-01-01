//! Voxel faces, merged into as few quads as possible. What tells the voxels of a merged face apart
//! is a texture, [`voxel_texture`], with one texel per voxel.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    mesh::Indices,
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{Extent3d, PrimitiveTopology, TextureDimension, TextureFormat},
};
use rand::{RngExt, SeedableRng, rngs::StdRng};

use super::{
    map::{Ground, SUBTILE_SIZE},
    mesh::{CORNERS, edge, point},
};

/// Texels along an edge of the voxel texture, a power of two. It repeats every 11.5 m.
const TEXELS: u32 = 64;
/// How much lighter or darker than its ground a voxel can be.
const SHADES: f32 = 0.12;

/// Which way a face looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Up,
    Down,
    /// Outwards along one of the four map directions.
    Out(IVec2),
}

/// Faces by side and plane. The plane is a height in subheights, or for `Out` a grid line in
/// subtiles. A cell of a plane is a subtile, or for `Out` one subtile wide and one subheight high.
#[derive(Default)]
pub struct Faces(HashMap<(Side, i32), HashMap<IVec2, Ground>>);

impl Faces {
    pub fn add(&mut self, side: Side, plane: i32, cell: IVec2, ground: Ground) {
        self.0
            .entry((side, plane))
            .or_default()
            .insert(cell, ground);
    }

    /// Greedy: each quad grows along its row first, then over as many equal rows as it can.
    pub fn mesh(self) -> Mesh {
        let mut quads = Quads::default();
        for ((side, plane), mut cells) in self.0 {
            let mut order: Vec<IVec2> = cells.keys().copied().collect();
            order.sort_by_key(|cell| (cell.y, cell.x));
            for low in order {
                let Some(ground) = cells.get(&low).copied() else {
                    continue;
                };
                let same = |cell: IVec2| cells.get(&cell) == Some(&ground);
                let width = (1..).find(|&x| !same(low + IVec2::X * x)).unwrap();
                let row = |y| (0..width).all(|x| same(low + IVec2::new(x, y)));
                let height = (1..).find(|&y| !row(y)).unwrap();
                let size = IVec2::new(width, height);
                for y in 0..height {
                    for x in 0..width {
                        cells.remove(&(low + IVec2::new(x, y)));
                    }
                }
                quads.add(side, plane, low, size, ground);
            }
        }
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, quads.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, quads.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, quads.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, quads.colors)
        .with_inserted_indices(Indices::U32(quads.indices))
    }
}

#[derive(Default)]
struct Quads {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<Vec2>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Quads {
    fn add(&mut self, side: Side, plane: i32, low: IVec2, size: IVec2, ground: Ground) {
        // Corner cells, counter-clockwise seen from the front.
        let [a, b, c, d] = CORNERS;
        let (corners, normal) = match side {
            Side::Up => ([a, b, c, d], Vec3::Y),
            Side::Down => ([d, c, b, a], Vec3::NEG_Y),
            Side::Out(out) => {
                let along = out.perp().abs();
                let [left, right] = edge(out).map(|end| IVec2::X * end.dot(along));
                let up = IVec2::Y;
                let normal = Vec3::new(out.x as f32, 0.0, out.y as f32);
                ([left, right, right + up, left + up], normal)
            }
        };
        let first = self.positions.len() as u32;
        for corner in corners {
            let cell = low + corner * size;
            let (position, voxel) = match side {
                Side::Up | Side::Down => (point(cell, SUBTILE_SIZE, plane as f32), cell.as_vec2()),
                Side::Out(out) => {
                    let at = out.abs() * plane + out.perp().abs() * cell.x;
                    // A voxel is two subheights high.
                    let voxel = Vec2::new(cell.x as f32, cell.y as f32 / 2.0);
                    (point(at, SUBTILE_SIZE, cell.y as f32), voxel)
                }
            };
            // Shifted from plane to plane, so that stacked platforms and steps do not look alike.
            let shift = (IVec2::new(17, 29) * plane).rem_euclid(IVec2::splat(TEXELS as i32));
            self.positions.push(position);
            self.uvs.push((voxel + shift.as_vec2()) / TEXELS as f32);
        }
        self.normals.extend([normal; 4]);
        self.colors.extend([color(ground); 4]);
        self.indices
            .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
    }
}

/// Colour of the lightest voxels, which the texture only darkens.
fn color(ground: Ground) -> [f32; 4] {
    let (r, g, b) = match ground {
        Ground::Paving => (0.66, 0.62, 0.56),
        Ground::Asphalt => (0.32, 0.32, 0.36),
        Ground::Cobble => (0.40, 0.44, 0.52),
        Ground::Dirt => (0.45, 0.31, 0.18),
    };
    (Color::srgb(r, g, b).to_linear() * (1.0 + SHADES)).to_f32_array()
}

/// Random shades of grey, one texel per voxel, repeating. Far away they fade into their average.
pub fn voxel_texture() -> Image {
    let mut rng = StdRng::seed_from_u64(0);
    let mut level: Vec<f32> = (0..TEXELS * TEXELS)
        .map(|_| rng.random_range(1.0 - SHADES..=1.0 + SHADES) / (1.0 + SHADES))
        .collect();
    let mut image = Image::new_fill(
        Extent3d {
            width: TEXELS,
            height: TEXELS,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[255; 4],
        // Linear: the shades multiply linear colours.
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    // All mip levels one after another, each half as wide as the one before.
    let (mut data, mut width) = (Vec::new(), TEXELS as usize);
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
    image.texture_descriptor.mip_level_count = TEXELS.ilog2() + 1;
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
