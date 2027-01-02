//! Geometry of a [`HyperMap`]: voxel meshes to look at and a smooth trimesh to walk on.

use super::faces::{Faces, Side};
use super::map::{
    DIRECTIONS, HyperMap, SUBHEIGHT_SIZE, SUBTILE_SIZE, SUBTILES, Skin, TILE_SIZE, Tile,
    WALL_HEIGHT, WallMaterial,
};
use avian3d::prelude::*;
use bevy::prelude::*;

/// Corners of a cell, counter-clockwise seen from above.
pub(super) const CORNERS: [IVec2; 4] = [IVec2::ZERO, IVec2::Y, IVec2::ONE, IVec2::X];

/// Ends of a cell's edge facing `d`, left then right as seen from outside.
pub(super) fn edge(d: IVec2) -> [IVec2; 2] {
    let right = IVec2::new(d.y, -d.x);
    [(IVec2::ONE + d - right) / 2, (IVec2::ONE + d + right) / 2]
}

/// World position of a grid point `cell` cells of width `size` from the origin, `height` in subheights.
pub(super) fn point(cell: IVec2, size: f32, height: f32) -> Vec3 {
    let at = cell.as_vec2() * size;
    Vec3::new(at.x, height * SUBHEIGHT_SIZE, at.y)
}

/// The meshes of a chunk by material, `None` for the ground.
pub type ChunkMeshes = Vec<(Option<WallMaterial>, Mesh)>;

/// The voxels of one chunk: every subtile is a block, with sides where no neighbour covers them.
pub fn chunk_meshes(map: &HyperMap, chunk: IVec2) -> ChunkMeshes {
    let mut faces = Faces::default();
    for (at, tile) in map.tiles_in(chunk) {
        for y in 0..SUBTILES {
            for x in 0..SUBTILES {
                block(&mut faces, map, at, tile, IVec2::new(x, y));
            }
        }
    }
    faces.meshes()
}

fn block(faces: &mut Faces, map: &HyperMap, at: IVec2, tile: Tile, subtile: IVec2) {
    let column = at * SUBTILES + subtile;
    let (floor, height) = tile.subtile_span(subtile);
    let ground = Skin::Ground(tile.ground);
    let glass = Skin::Wall(WallMaterial::Glass);
    let top = tile.skin(subtile, height - 1).unwrap_or(ground);
    faces.add(Side::Up, height, column, top);
    if top == glass {
        // The floor below it shows through.
        faces.add(Side::Up, tile.subtile_height(subtile), column, ground);
    }
    let bottom = tile.skin(subtile, floor).unwrap_or(ground);
    faces.add(Side::Down, floor, column, bottom);
    if bottom == glass {
        let slab = tile.subtile_height(subtile) - tile.thickness;
        faces.add(Side::Down, slab, column, ground);
    }
    for d in DIRECTIONS {
        let next = subtile + d;
        let inside = next.cmpge(IVec2::ZERO).all() && next.cmplt(IVec2::splat(SUBTILES)).all();
        let own = [tile];
        let neighbours = if inside { &own } else { map.column(at + d) };
        let local = next.rem_euclid(IVec2::splat(SUBTILES));
        // The grid line between the two columns, and the place along it.
        let plane = column.max(column + d).dot(d.abs());
        let along = column.dot(d.perp().abs());
        for level in floor..height {
            let Some(skin) = tile.skin(subtile, level) else {
                continue;
            };
            // Glass hides nothing but more glass.
            let covered = neighbours.iter().any(|other| {
                other
                    .skin(local, level)
                    .is_some_and(|other| other != glass || skin == glass)
            });
            if !covered {
                let cell = IVec2::new(along, level);
                faces.add(Side::Out(d), plane, cell, skin);
            }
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
        for (d, drop) in DIRECTIONS.into_iter().zip(tile.drops) {
            if drop > 0 {
                hanging_wall(&mut surface, at, tile, d, drop);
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

/// A wall below the slab. It is out of the player's reach, so its ends may leave seams.
fn hanging_wall(surface: &mut Surface, at: IVec2, tile: Tile, d: IVec2, drop: i32) {
    let [left, right] = edge(d);
    let top = tile.height - tile.thickness;
    let inset = Vec3::new(d.x as f32, 0.0, d.y as f32) * SUBTILE_SIZE;
    let outer = |corner, height: i32| point(at + corner, TILE_SIZE, height as f32);
    let inner = |corner, height| outer(corner, height) - inset;
    let low = top - drop;
    surface.quad([
        outer(left, low),
        outer(right, low),
        outer(right, top),
        outer(left, top),
    ]);
    surface.quad([
        inner(right, low),
        inner(left, low),
        inner(left, top),
        inner(right, top),
    ]);
    surface.quad([
        outer(right, low),
        outer(left, low),
        inner(left, low),
        inner(right, low),
    ]);
    surface.quad([
        inner(left, low),
        outer(left, low),
        outer(left, top),
        inner(left, top),
    ]);
    surface.quad([
        outer(right, low),
        inner(right, low),
        inner(right, top),
        outer(right, top),
    ]);
}

/// One trimesh for the whole map, with stairs as smooth slopes.
pub fn collider(map: &HyperMap) -> Collider {
    let Surface { vertices, indices } = surface(map);
    Collider::try_trimesh_with_config(vertices, indices, TrimeshFlags::FIX_INTERNAL_EDGES)
        .expect("the map surface should be a valid trimesh")
}

#[cfg(test)]
mod tests {
    use super::super::map::{Ground, LEVEL, STAIRS_RISE, THICKNESS};
    use super::*;

    /// Areas of a tile's top and of one side of its slab.
    const TOP: f32 = TILE_SIZE * TILE_SIZE;
    const SIDE: f32 = TILE_SIZE * THICKNESS as f32 * SUBHEIGHT_SIZE;

    fn stairs(up: IVec2, height: i32) -> Tile {
        Tile {
            stairs: Some(up),
            ..Tile::flat(Ground::Cobble, height)
        }
    }

    /// Checks that all faces look outwards; returns their number and their total area.
    fn faces(meshes: &[(Option<WallMaterial>, Mesh)]) -> (usize, f32) {
        let (quads, areas): (Vec<_>, Vec<_>) =
            meshes.iter().map(|(_, mesh)| mesh_faces(mesh)).unzip();
        (quads.iter().sum(), areas.iter().sum())
    }

    fn mesh_faces(mesh: &Mesh) -> (usize, f32) {
        let read = |attribute| mesh.attribute(attribute).unwrap().as_float3().unwrap();
        let positions = read(Mesh::ATTRIBUTE_POSITION);
        let normals = read(Mesh::ATTRIBUTE_NORMAL);
        let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
        let mut area = 0.0;
        for triangle in indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(positions[triangle[i]]));
            let facing = (b - a).cross(c - a);
            assert!(facing.normalize().dot(Vec3::from(normals[triangle[0]])) > 0.99);
            area += facing.length() / 2.0;
        }
        (indices.len() / 6, area)
    }

    #[test]
    fn lone_tile_is_a_closed_slab() {
        let mut map = HyperMap::default();
        map.set(IVec2::ZERO, Tile::flat(Ground::Dirt, 0));
        let (quads, area) = faces(&chunk_meshes(&map, IVec2::ZERO));
        assert_eq!(quads, 6);
        assert!((area - 2.0 * TOP - 4.0 * SIDE).abs() < 1e-3);
    }

    #[test]
    fn touching_tiles_hide_their_shared_sides() {
        let mut map = HyperMap::default();
        map.set(IVec2::ZERO, Tile::flat(Ground::Dirt, 0));
        map.set(IVec2::X, Tile::flat(Ground::Dirt, 0));
        // Another level overhead must not hide anything.
        map.set(IVec2::X, Tile::flat(Ground::Dirt, LEVEL));
        let (quads, area) = faces(&chunk_meshes(&map, IVec2::ZERO));
        // The two that touch are one slab.
        assert_eq!(quads, 2 * 6);
        assert!((area - 6.0 * TOP - 10.0 * SIDE).abs() < 1e-3);
    }

    #[test]
    fn faces_point_outwards_on_uneven_ground() {
        let mut map = HyperMap::default();
        map.set(IVec2::new(-1, 0), Tile::flat(Ground::Dirt, -3));
        map.set(IVec2::ZERO, stairs(IVec2::X, -3));
        map.set(IVec2::X, Tile::flat(Ground::Asphalt, 7));
        for chunk in map.chunks() {
            faces(&chunk_meshes(&map, chunk));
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
            let (_, area) = faces(&chunk_meshes(&map, IVec2::ZERO));
            let around = 2.0 * (TILE_SIZE + SUBTILE_SIZE);
            let wall = around * WALL_HEIGHT as f32 * SUBHEIGHT_SIZE;
            assert!(
                (area - 2.0 * TOP - 4.0 * SIDE - wall).abs() < 1e-3,
                "{side}"
            );
        }
    }

    #[test]
    fn what_stands_behind_glass_is_drawn() {
        let wall = |material| Tile {
            material,
            ..Tile::flat(Ground::Dirt, 0).walled(IVec2::X)
        };
        let area = |first, second| {
            let mut map = HyperMap::default();
            map.set(IVec2::ZERO, wall(first));
            map.set(IVec2::Y, wall(second));
            faces(&chunk_meshes(&map, IVec2::ZERO)).1
        };
        let (brick, glass) = (WallMaterial::Brick, WallMaterial::Glass);
        let opaque = area(brick, brick);
        let foot = TILE_SIZE * SUBTILE_SIZE;
        // The floor under each glass wall shows.
        assert!((area(glass, glass) - opaque - 2.0 * foot).abs() < 1e-3);
        // So does the end of the brick wall that the glass touches.
        let end = SUBTILE_SIZE * WALL_HEIGHT as f32 * SUBHEIGHT_SIZE;
        assert!((area(glass, brick) - opaque - foot - end).abs() < 1e-3);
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
