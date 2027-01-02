//! Voxel faces, merged into as few quads as possible. What tells the voxels of a merged face apart
//! is a texture from [`super::material`].

use bevy::{
    asset::RenderAssetUsages, mesh::Indices, platform::collections::HashMap, prelude::*,
    render::render_resource::PrimitiveTopology,
};

use super::{
    map::{Ground, SUBTILE_SIZE, Skin, WallMaterial},
    material::{SHADES, VOXELS},
    mesh::{CORNERS, ChunkMeshes, edge, point},
};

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
pub struct Faces(HashMap<(Side, i32), HashMap<IVec2, Skin>>);

impl Faces {
    pub fn add(&mut self, side: Side, plane: i32, cell: IVec2, skin: Skin) {
        self.0.entry((side, plane)).or_default().insert(cell, skin);
    }

    /// Greedy: each quad grows along its row first, then over as many equal rows as it can.
    /// One mesh for the ground (`None`) and one for each wall material.
    pub fn meshes(self) -> ChunkMeshes {
        let mut meshes: HashMap<Option<WallMaterial>, Quads> = HashMap::default();
        for ((side, plane), mut cells) in self.0 {
            let mut order: Vec<IVec2> = cells.keys().copied().collect();
            order.sort_by_key(|cell| (cell.y, cell.x));
            for low in order {
                let Some(skin) = cells.get(&low).copied() else {
                    continue;
                };
                let same = |cell: IVec2| cells.get(&cell) == Some(&skin);
                let width = (1..).find(|&x| !same(low + IVec2::X * x)).unwrap();
                let row = |y| (0..width).all(|x| same(low + IVec2::new(x, y)));
                let height = (1..).find(|&y| !row(y)).unwrap();
                let size = IVec2::new(width, height);
                for y in 0..height {
                    for x in 0..width {
                        cells.remove(&(low + IVec2::new(x, y)));
                    }
                }
                let (material, color) = match skin {
                    Skin::Ground(ground) => (None, color(ground)),
                    Skin::Wall(material) => (Some(material), [1.0; 4]),
                };
                meshes
                    .entry(material)
                    .or_default()
                    .add(side, plane, low, size, color);
            }
        }
        meshes
            .into_iter()
            .map(|(material, quads)| (material, quads.mesh()))
            .collect()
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
    fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices))
    }

    fn add(&mut self, side: Side, plane: i32, low: IVec2, size: IVec2, color: [f32; 4]) {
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
            let shift = (IVec2::new(17, 29) * plane).rem_euclid(IVec2::splat(VOXELS as i32));
            self.positions.push(position);
            self.uvs.push((voxel + shift.as_vec2()) / VOXELS as f32);
        }
        self.normals.extend([normal; 4]);
        self.colors.extend([color; 4]);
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
        Ground::Carpet => (0.30, 0.36, 0.42),
        Ground::Concrete => (0.50, 0.51, 0.50),
        Ground::Roof => (0.26, 0.27, 0.29),
    };
    (Color::srgb(r, g, b).to_linear() * (1.0 + SHADES)).to_f32_array()
}
