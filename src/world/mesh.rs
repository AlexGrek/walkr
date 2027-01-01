//! Geometry of a [`HyperMap`]: voxel meshes to look at and a smooth trimesh to walk on.

use super::map::{
    DIRECTIONS, Ground, HyperMap, SUBHEIGHT_SIZE, SUBTILE_SIZE, SUBTILES, TILE_SIZE, Tile,
    WALL_HEIGHT,
};
use avian3d::prelude::*;
use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};

/// Corners of a cell, counter-clockwise seen from above.
const CORNERS: [IVec2; 4] = [IVec2::ZERO, IVec2::Y, IVec2::ONE, IVec2::X];

/// Ends of a cell's edge facing `d`, left then right as seen from outside.
fn edge(d: IVec2) -> [IVec2; 2] {
    let right = IVec2::new(d.y, -d.x);
    [(IVec2::ONE + d - right) / 2, (IVec2::ONE + d + right) / 2]
}

/// World position of a grid point `cell` cells of width `size` from the origin, `height` in subheights.
fn point(cell: IVec2, size: f32, height: f32) -> Vec3 {
    let at = cell.as_vec2() * size;
    Vec3::new(at.x, height * SUBHEIGHT_SIZE, at.y)
}

#[derive(Default)]
struct Voxels {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Voxels {
    fn quad(&mut self, corners: [Vec3; 4], normal: Vec3, color: [f32; 4]) {
        let first = self.positions.len() as u32;
        self.positions.extend(corners);
        self.normals.extend([normal; 4]);
        self.colors.extend([color; 4]);
        self.indices
            .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
    }
}

/// Colour of the voxel at `column` whose layer (two subheights) ends at or above `top`.
fn voxel_color(ground: Ground, column: IVec2, top: i32) -> [f32; 4] {
    let (r, g, b) = match ground {
        Ground::Paving => (0.66, 0.62, 0.56),
        Ground::Asphalt => (0.32, 0.32, 0.36),
        Ground::Cobble => (0.40, 0.44, 0.52),
        Ground::Dirt => (0.45, 0.31, 0.18),
    };
    let layer = (top - 1).div_euclid(2);
    let mut hash = (column.x as u32).wrapping_mul(0x8DA6_B343)
        ^ (column.y as u32).wrapping_mul(0xD816_3841)
        ^ (layer as u32).wrapping_mul(0xCB1A_B31F);
    hash = (hash ^ (hash >> 15)).wrapping_mul(0x2C1B_3C6D);
    let brightness = 0.88 + 0.24 * ((hash >> 24) as f32 / 255.0);
    let color = Color::srgb(r, g, b).to_linear();
    [
        color.red * brightness,
        color.green * brightness,
        color.blue * brightness,
        1.0,
    ]
}

/// The voxels of one chunk: every subtile is a block, with sides where no neighbour covers them.
pub fn chunk_mesh(map: &HyperMap, chunk: IVec2) -> Mesh {
    let mut voxels = Voxels::default();
    for (at, tile) in map.tiles_in(chunk) {
        for y in 0..SUBTILES {
            for x in 0..SUBTILES {
                block(&mut voxels, map, at, tile, IVec2::new(x, y));
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, voxels.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, voxels.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, voxels.colors)
    .with_inserted_indices(Indices::U32(voxels.indices))
}

fn block(voxels: &mut Voxels, map: &HyperMap, at: IVec2, tile: Tile, subtile: IVec2) {
    let column = at * SUBTILES + subtile;
    let (floor, height) = tile.subtile_span(subtile);
    let corner = |offset, height: i32| point(column + offset, SUBTILE_SIZE, height as f32);
    voxels.quad(
        CORNERS.map(|offset| corner(offset, height)),
        Vec3::Y,
        voxel_color(tile.ground, column, height),
    );
    let [a, b, c, d] = CORNERS;
    voxels.quad(
        [d, c, b, a].map(|offset| corner(offset, floor)),
        Vec3::NEG_Y,
        voxel_color(tile.ground, column, floor + 1),
    );
    for d in DIRECTIONS {
        let next = subtile + d;
        let inside = next.cmpge(IVec2::ZERO).all() && next.cmplt(IVec2::splat(SUBTILES)).all();
        let own = [tile];
        let neighbours = if inside { &own } else { map.column(at + d) };
        let spans = || {
            neighbours
                .iter()
                .map(|other| other.subtile_span(next.rem_euclid(IVec2::splat(SUBTILES))))
        };
        let [left, right] = edge(d);
        let mut top = height;
        while top > floor {
            if let Some((low, _)) = spans().find(|&(low, high)| high >= top && low < top) {
                top = low;
                continue;
            }
            // One cube face at most, and not past the top of a lower neighbour.
            let cube = ((top - 1).div_euclid(2) * 2).max(floor);
            let bottom = spans()
                .map(|(_, high)| high)
                .filter(|&high| high < top)
                .fold(cube, i32::max);
            voxels.quad(
                [
                    corner(left, bottom),
                    corner(right, bottom),
                    corner(right, top),
                    corner(left, top),
                ],
                Vec3::new(d.x as f32, 0.0, d.y as f32),
                voxel_color(tile.ground, column, top),
            );
            top = bottom;
        }
    }
}

#[derive(Default)]
struct Surface {
    vertices: Vec<Vec3>,
    indices: Vec<[u32; 3]>,
}

impl Surface {
    fn quad(&mut self, corners: [Vec3; 4]) {
        let first = self.vertices.len() as u32;
        self.vertices.extend(corners);
        self.indices
            .extend([[0, 1, 2], [0, 2, 3]].map(|triangle| triangle.map(|i| first + i)));
    }
}

fn surface(map: &HyperMap) -> Surface {
    let mut surface = Surface::default();
    for (at, tile) in map.tiles() {
        let corner = |corner, drop: i32| {
            let height = tile.corner_height(corner) - drop;
            point(at + corner, TILE_SIZE, height as f32)
        };
        surface.quad(CORNERS.map(|c| corner(c, 0)));
        let [a, b, c, d] = CORNERS;
        surface.quad([d, c, b, a].map(|c| corner(c, tile.thickness)));
        for d in DIRECTIONS {
            // A partly covered side stays whole: what is hidden inside the neighbour is harmless.
            // A thinner neighbour covers only the top, down to its own underside.
            let covered = map.joined(at, tile, d).map_or(0, |next| next.thickness);
            if covered < tile.thickness {
                let [left, right] = edge(d);
                surface.quad([
                    corner(left, tile.thickness),
                    corner(right, tile.thickness),
                    corner(right, covered),
                    corner(left, covered),
                ]);
            }
            if tile.has_wall(d) {
                wall(&mut surface, map, at, tile, d);
            }
        }
    }
    surface
}

/// The wall on side `d` of a tile, open at the bottom, where it stands on the tile.
fn wall(surface: &mut Surface, map: &HyperMap, at: IVec2, tile: Tile, d: IVec2) {
    let [left, right] = edge(d);
    let outer = |corner, height: i32| point(at + corner, TILE_SIZE, height as f32);
    let inset = Vec3::new(d.x as f32, 0.0, d.y as f32) * SUBTILE_SIZE;
    // Mitred where another wall of the tile meets this one, so no edge is left inside a flat face.
    let inner = |corner: IVec2, height| {
        let end = if corner == left {
            left - right
        } else {
            right - left
        };
        let mitre = if tile.has_wall(end) { end } else { IVec2::ZERO };
        outer(corner, height)
            - inset
            - Vec3::new(mitre.x as f32, 0.0, mitre.y as f32) * SUBTILE_SIZE
    };
    let top = |corner| tile.corner_height(corner) + WALL_HEIGHT;
    // On stairs the foot is sunk into the slab.
    let base = tile.height;
    let (left_top, right_top) = (top(left), top(right));
    surface.quad([
        outer(left, base),
        outer(right, base),
        outer(right, right_top),
        outer(left, left_top),
    ]);
    surface.quad([
        inner(right, base),
        inner(left, base),
        inner(left, left_top),
        inner(right, right_top),
    ]);
    surface.quad([
        outer(left, left_top),
        outer(right, right_top),
        inner(right, right_top),
        inner(left, left_top),
    ]);
    // No ends inside a longer wall or a corner: they would be seams for the player to catch on.
    let ends = |step| {
        !tile.has_wall(step)
            && map
                .joined(at, tile, step)
                .is_none_or(|next| !next.has_wall(d))
    };
    if ends(left - right) {
        surface.quad([
            inner(left, base),
            outer(left, base),
            outer(left, left_top),
            inner(left, left_top),
        ]);
    }
    if ends(right - left) {
        surface.quad([
            outer(right, base),
            inner(right, base),
            inner(right, right_top),
            outer(right, right_top),
        ]);
    }
}

/// One trimesh for the whole map, with stairs as smooth slopes.
pub fn collider(map: &HyperMap) -> Collider {
    let Surface { vertices, indices } = surface(map);
    Collider::try_trimesh_with_config(vertices, indices, TrimeshFlags::FIX_INTERNAL_EDGES)
        .expect("the map surface should be a valid trimesh")
}

#[cfg(test)]
mod tests {
    use super::super::map::{LEVEL, STAIRS_RISE, THICKNESS};
    use super::*;

    fn stairs(up: IVec2, height: i32) -> Tile {
        Tile {
            stairs: Some(up),
            ..Tile::flat(Ground::Cobble, height)
        }
    }

    fn assert_normals_match(mesh: &Mesh) -> usize {
        let read = |attribute| mesh.attribute(attribute).unwrap().as_float3().unwrap();
        let positions = read(Mesh::ATTRIBUTE_POSITION);
        let normals = read(Mesh::ATTRIBUTE_NORMAL);
        let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
        for triangle in indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(positions[triangle[i]]));
            let facing = (b - a).cross(c - a).normalize();
            assert!(facing.dot(Vec3::from(normals[triangle[0]])) > 0.99);
        }
        indices.len() / 6
    }

    #[test]
    fn lone_tile_is_a_closed_slab() {
        let mut map = HyperMap::default();
        map.set(IVec2::ZERO, Tile::flat(Ground::Dirt, 0));
        let quads = assert_normals_match(&chunk_mesh(&map, IVec2::ZERO));
        let sides = 4 * SUBTILES * (THICKNESS + 1) / 2;
        assert_eq!(quads as i32, 2 * SUBTILES * SUBTILES + sides);
    }

    #[test]
    fn touching_tiles_hide_their_shared_sides() {
        let mut map = HyperMap::default();
        map.set(IVec2::ZERO, Tile::flat(Ground::Dirt, 0));
        map.set(IVec2::X, Tile::flat(Ground::Dirt, 0));
        // Another level overhead must not hide anything.
        map.set(IVec2::X, Tile::flat(Ground::Dirt, LEVEL));
        let quads = assert_normals_match(&chunk_mesh(&map, IVec2::ZERO));
        let side = SUBTILES * (THICKNESS + 1) / 2;
        assert_eq!(quads as i32, 3 * 2 * SUBTILES * SUBTILES + 10 * side);
    }

    #[test]
    fn faces_point_outwards_on_uneven_ground() {
        let mut map = HyperMap::default();
        map.set(IVec2::new(-1, 0), Tile::flat(Ground::Dirt, -3));
        map.set(IVec2::ZERO, stairs(IVec2::X, -3));
        map.set(IVec2::X, Tile::flat(Ground::Asphalt, 7));
        for chunk in map.chunks() {
            assert_normals_match(&chunk_mesh(&map, chunk));
        }
    }

    fn hit(collider: &Collider, x: f32, z: f32) -> (f32, Vec3) {
        let from = Vec3::new(x * TILE_SIZE, 10.0, z * TILE_SIZE);
        let (distance, normal) = collider
            .cast_ray(Vec3::ZERO, Quat::IDENTITY, from, Vec3::NEG_Y, 100.0, true)
            .expect("ray should hit the map");
        (10.0 - distance, normal)
    }

    #[test]
    fn stairs_are_slopes() {
        for up in DIRECTIONS {
            let mut map = HyperMap::default();
            map.set(IVec2::ZERO, stairs(up, 2));
            map.set(-up, Tile::flat(Ground::Paving, 2));
            map.set(up, Tile::flat(Ground::Paving, 2 + STAIRS_RISE));
            let collider = collider(&map);
            let center = Vec2::splat(0.5);
            for along in [0.1, 0.35, 0.5, 0.9] {
                let at = center + up.as_vec2() * (along - 0.5);
                let (y, normal) = hit(&collider, at.x, at.y);
                let expected = (2.0 + along * STAIRS_RISE as f32) * SUBHEIGHT_SIZE;
                assert!((y - expected).abs() < 1e-4, "{up} {along}: {y} {expected}");
                assert!(normal.y > 0.8);
            }
            for (side, height) in [(-up, 2), (up, 2 + STAIRS_RISE)] {
                let at = center + side.as_vec2();
                let (y, normal) = hit(&collider, at.x, at.y);
                assert!((y - height as f32 * SUBHEIGHT_SIZE).abs() < 1e-4);
                assert!(normal.y > 0.99);
            }
        }
    }

    #[test]
    fn walls_are_closed_voxel_blocks() {
        for side in DIRECTIONS {
            let mut map = HyperMap::default();
            map.set(IVec2::ZERO, Tile::flat(Ground::Dirt, 0).walled(side));
            let quads = assert_normals_match(&chunk_mesh(&map, IVec2::ZERO));
            let slab = 2 * SUBTILES * SUBTILES + 4 * SUBTILES * (THICKNESS + 1) / 2;
            // Around the wall, one cube face per two subheights.
            let wall = 2 * (SUBTILES + 1) * WALL_HEIGHT / 2;
            assert_eq!(quads as i32, slab + wall, "{side}");
        }
    }

    #[test]
    fn walls_are_solid_from_every_side() {
        for side in DIRECTIONS {
            let along = side.perp();
            for ground in [
                Tile::flat(Ground::Dirt, 0),
                stairs(along, 0),
                stairs(side, 0),
            ] {
                let mut map = HyperMap::default();
                map.set(IVec2::ZERO, ground.walled(side));
                let collider = collider(&map);
                // The middle of the wall, as a fraction of the tile.
                let centre = Vec2::splat(0.5) + side.as_vec2() * 0.4;
                let centre = Vec3::new(centre.x, 1.5, centre.y) * TILE_SIZE;
                for (from, half) in [(side, 0.1), (-side, 0.1), (along, 0.5), (-along, 0.5)] {
                    let from = Vec3::new(from.x as f32, 0.0, from.y as f32);
                    let (distance, normal) = collider
                        .cast_ray(
                            Vec3::ZERO,
                            Quat::IDENTITY,
                            centre + from * 5.0,
                            -from,
                            9.0,
                            true,
                        )
                        .expect("ray should hit the wall");
                    assert!((distance - (5.0 - half * TILE_SIZE)).abs() < 1e-4);
                    assert!(normal.dot(from) > 0.99, "{side} {from}: {normal}");
                }
                let above = (centre / TILE_SIZE).xz();
                let (y, normal) = hit(&collider, above.x, above.y);
                assert!(y >= WALL_HEIGHT as f32 * SUBHEIGHT_SIZE - 1e-4 && normal.y > 0.8);
            }
        }
    }

    #[test]
    fn stairs_between_platforms_enclose_their_volume() {
        for up in DIRECTIONS {
            let mut map = HyperMap::default();
            map.set(-up, Tile::flat(Ground::Dirt, 0));
            map.set(IVec2::ZERO, stairs(up, 0));
            // Solid down to the ground, like the foot of a stairway on the ground platform.
            let thick = Tile {
                thickness: 4 * THICKNESS,
                ..Tile::flat(Ground::Dirt, STAIRS_RISE)
            };
            map.set(up, thick);
            let surface = surface(&map);
            // Only a closed surface facing outwards everywhere gives the exact volume.
            let volume: f32 = surface
                .indices
                .iter()
                .map(|triangle| {
                    let [a, b, c] = triangle.map(|i| surface.vertices[i as usize]);
                    a.dot(b.cross(c)) / 6.0
                })
                .sum();
            let expected = 6.0 * THICKNESS as f32 * SUBHEIGHT_SIZE * TILE_SIZE * TILE_SIZE;
            assert!((volume - expected).abs() < 1e-3, "{volume} {expected}");
        }
    }
}
