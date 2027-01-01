//! Spawns the power grid: a model per fixture, one mesh for all wires, and one static compound
//! collider for all of it.

use avian3d::prelude::*;
use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};

use super::{Kind, PowerMap, WIRE_RADIUS, Wire};
use crate::rendering::fallback::FallbackBox;

pub(super) fn spawn_power(
    mut commands: Commands,
    power: Res<PowerMap>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let models = Kind::ALL.map(|k| {
        assets.load(GltfAssetLabel::Scene(0).from_asset(format!("models/{}.glb", k.spec().model)))
    });
    // One static body and one compound for the whole grid, like the map: no collider entities
    // per fixture, and the compound's own tree keeps queries local.
    let mut shapes = Vec::new();
    for fixture in &power.fixtures {
        let spec = fixture.kind.spec();
        let size = spec.size;
        // shortcut: one box per fixture, so a transformer can (above head height) has no collider;
        // add one if jumping through it shows.
        shapes.push((
            fixture.transform.transform_point(Vec3::Y * size.y / 2.0),
            fixture.transform.rotation,
            Collider::cuboid(size.x, size.y, size.z),
        ));
        // `Kind::ALL` lists the kinds in declaration order.
        let model = models[fixture.kind as usize].clone();
        commands.spawn((
            Name::new(spec.name),
            fixture.transform,
            Visibility::default(),
            children![(WorldAssetRoot(model), FallbackBox(size))],
        ));
    }
    for wire in &power.wires {
        let points = samples(wire, COLLIDER_SEGMENTS);
        shapes.extend(points.windows(2).map(|p| {
            (
                Vec3::ZERO,
                Quat::IDENTITY,
                Collider::capsule_endpoints(WIRE_RADIUS, p[0], p[1]),
            )
        }));
    }
    if shapes.is_empty() {
        return;
    }
    commands.spawn((
        Name::new("Power grid collider"),
        RigidBody::Static,
        Collider::compound(shapes),
        Transform::default(),
    ));
    if !power.wires.is_empty() {
        commands.spawn((
            Name::new("Wires"),
            Mesh3d(meshes.add(wire_mesh(&power.wires))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgb(0.05, 0.05, 0.06),
                perceptual_roughness: 0.8,
                ..default()
            })),
        ));
    }
}

/// Bends in a sagging wire's mesh, and in its collider: 3 capsules stray at most sag / 9 from the
/// curve, about 3 cm on a 5 m span, and hanging wires are above head height anyway.
const MESH_SEGMENTS: usize = 12;
const COLLIDER_SEGMENTS: usize = 3;

/// Points along a wire, `bends` segments if it sags. Straight wires need no bends.
fn samples(wire: &Wire, bends: usize) -> Vec<Vec3> {
    let n = if wire.sag == 0.0 { 1 } else { bends };
    (0..=n).map(|i| wire.point(i as f32 / n as f32)).collect()
}

fn wire_mesh(wires: &[Wire]) -> Mesh {
    let (mut positions, mut normals, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for wire in wires {
        let points = samples(wire, MESH_SEGMENTS);
        let first = positions.len() as u32;
        for (i, &p) in points.iter().enumerate() {
            let tangent = (points[(i + 1).min(points.len() - 1)] - points[i.saturating_sub(1)])
                .normalize_or(Vec3::X);
            // Many wires are vertical, where the cross product with Y vanishes.
            let u = tangent
                .cross(Vec3::Y)
                .try_normalize()
                .unwrap_or_else(|| tangent.cross(Vec3::X).normalize());
            let v = tangent.cross(u);
            for (a, b) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
                let radial = a * u + b * v;
                positions.push(p + radial * WIRE_RADIUS);
                normals.push(radial.normalize());
            }
        }
        // shortcut: open tube ends, invisible at 4.5 cm; cap them if close-ups show holes
        for ring in 0..points.len() as u32 - 1 {
            let (a, b) = (first + ring * 4, first + ring * 4 + 4);
            for i in 0..4 {
                let j = (i + 1) % 4;
                indices.extend([a + i, a + j, b + j, a + i, b + j, b + i]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn positions(mesh: &Mesh) -> Vec<Vec3> {
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap()
            .iter()
            .map(|&p| Vec3::from(p))
            .collect()
    }

    #[test]
    fn wire_mesh_rings() {
        let straight = Wire {
            from: Vec3::ZERO,
            to: Vec3::new(4.0, 0.0, 0.0),
            sag: 0.0,
        };
        let sagging = Wire {
            from: Vec3::new(0.0, 3.0, 0.0),
            to: Vec3::new(4.0, 3.0, 0.0),
            sag: 0.5,
        };
        let mesh = wire_mesh(&[straight, sagging]);
        let p = positions(&mesh);
        assert_eq!(p.len(), (1 + 1) * 4 + (12 + 1) * 4);
        assert_eq!(mesh.indices().unwrap().len(), (1 + 12) * 4 * 6);
        let lowest = p[8..].iter().map(|v| v.y).fold(f32::MAX, f32::min);
        assert!((lowest - (3.0 - 0.5 - WIRE_RADIUS)).abs() < 1e-4);
    }

    #[test]
    fn vertical_wires_build() {
        for sag in [0.0, 0.3] {
            let wire = Wire {
                from: Vec3::ZERO,
                to: Vec3::new(0.0, 3.0, 0.0),
                sag,
            };
            let p = positions(&wire_mesh(&[wire]));
            assert!(p.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn faces_point_outwards() {
        let wire = Wire {
            from: Vec3::new(0.0, 3.0, 0.0),
            to: Vec3::new(4.0, 3.5, 1.0),
            sag: 0.4,
        };
        let mesh = wire_mesh(&[wire]);
        let p = positions(&mesh);
        let Indices::U32(idx) = mesh.indices().unwrap() else {
            panic!()
        };
        let axis = samples(&wire, MESH_SEGMENTS);
        for t in idx.chunks(3) {
            let [a, b, c] = [p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]];
            let centroid = (a + b + c) / 3.0;
            // Rings are 4 vertices each, so the triangle's ring is the first vertex's index / 4.
            let out = centroid - axis[t[0] as usize / 4];
            assert!((b - a).cross(c - a).dot(out) > 0.0);
        }
    }
}
