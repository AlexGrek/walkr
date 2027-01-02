//! Spawns the giant wall and the members, each a static body with one box or cylinder collider.

use std::f32::consts::FRAC_PI_2;

use avian3d::prelude::*;
use bevy::prelude::*;
use rand::{RngExt, SeedableRng, rngs::StdRng};

use super::{COLUMN_WIDTH, GIANT_WALL, Kind, Member, Structure};
use crate::{
    core::session::GamePhase,
    rendering::palette::CityPalette,
    world::{
        Mode, WorldConfig,
        map::{SUBHEIGHT_SIZE, TILE_SIZE},
    },
};

/// Half the giant wall's width and height, in metres. Farther than the camera sees, and than anyone
/// can fall before dying.
const WALL_REACH: f32 = 1200.0;
const WALL_DEPTH: f32 = 4.0;
/// Panels of the giant wall, in metres, and how far around the city they are drawn one by one.
const PANEL: Vec2 = Vec2::new(5.4, 3.6);
const PANELLED: Vec2 = Vec2::new(300.0, 150.0);
const PANEL_RELIEF: f32 = 0.03;
/// Width of a lattice's bars, in metres.
const BAR: f32 = 0.09;

pub fn spawn_structure(
    mut commands: Commands,
    structure: Res<Structure>,
    config: Res<WorldConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let concrete = materials.add(StandardMaterial {
        base_color: Color::srgb(0.5, 0.5, 0.53),
        perceptual_roughness: 0.95,
        ..default()
    });
    // Not metallic: without an environment map, metal is black at night.
    let steel = materials.add(StandardMaterial {
        base_color: Color::srgb(0.42, 0.3, 0.26),
        perceptual_roughness: 0.6,
        ..default()
    });
    for member in &structure.members {
        let size = member.size();
        let (collider, material) = match member.kind {
            Kind::Column => (Collider::cylinder(size.x / 2.0, size.y), &concrete),
            Kind::Pillar => (Collider::cuboid(size.x, size.y, size.z), &concrete),
            // A lattice is solid: nobody fits through, and its top can be walked on.
            _ => (Collider::cuboid(size.x, size.y, size.z), &steel),
        };
        commands.spawn((
            Name::new(format!("{:?}", member.kind)),
            DespawnOnExit(GamePhase::Playing),
            Transform::from_translation(member.centre()),
            Mesh3d(meshes.add(mesh(member.kind, size))),
            MeshMaterial3d(material.clone()),
            RigidBody::Static,
            collider,
        ));
    }
    if config.mode == Mode::Wall {
        let face = GIANT_WALL as f32 * TILE_SIZE;
        let size = Vec3::new(2.0 * WALL_REACH, 2.0 * WALL_REACH, WALL_DEPTH);
        commands.spawn((
            Name::new("Giant wall"),
            DespawnOnExit(GamePhase::Playing),
            Transform::from_xyz(0.0, 0.0, face - WALL_DEPTH / 2.0),
            RigidBody::Static,
            Collider::cuboid(size.x, size.y, size.z),
            Visibility::default(),
            children![
                (
                    // Behind the panels, so that it shows as the dark joints between them.
                    Transform::from_xyz(0.0, 0.0, -PANEL_RELIEF),
                    Mesh3d(meshes.add(Cuboid::from_size(size))),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: Color::srgb(0.16, 0.16, 0.19),
                        perceptual_roughness: 1.0,
                        ..default()
                    })),
                ),
                (
                    Transform::from_xyz(0.0, 0.0, WALL_DEPTH / 2.0),
                    Mesh3d(meshes.add(panels())),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: CityPalette::from_seed(config.seed).surface_tint(),
                        perceptual_roughness: 0.95,
                        ..default()
                    })),
                ),
            ],
        ));
    }
}

impl Member {
    fn centre(&self) -> Vec3 {
        let middle = (self.from + self.to + 1).as_vec2() / 2.0 * TILE_SIZE;
        let height = (self.low + self.high) as f32 / 2.0 * SUBHEIGHT_SIZE;
        Vec3::new(middle.x, height, middle.y)
    }

    fn size(&self) -> Vec3 {
        let width = match self.kind {
            Kind::Girder | Kind::Truss => TILE_SIZE,
            Kind::Pillar | Kind::Mast => COLUMN_WIDTH,
            Kind::Column => 0.54,
        };
        let length = (self.to.y - self.from.y) as f32 * TILE_SIZE + width;
        let height = (self.high - self.low) as f32 * SUBHEIGHT_SIZE;
        Vec3::new(width, height, length)
    }
}

/// Model of a member, centred, filling its collider.
fn mesh(kind: Kind, size: Vec3) -> Mesh {
    // A girder is exactly a tile wide, so at full size it would flicker against walls.
    let inset = 0.005;
    let size = if kind == Kind::Girder {
        size + Vec3::new(-2.0 * inset, 0.0, 2.0 * inset)
    } else {
        size
    };
    let boxed = |size: Vec3, at: Vec3| Mesh::from(Cuboid::from_size(size)).translated_by(at);
    let plate = |height: f32, y: f32| boxed(Vec3::new(size.x, height, size.z), Vec3::Y * y);
    let parts = match kind {
        Kind::Column | Kind::Pillar => {
            // Thicker at both ends would stick out of the collider, so the shaft is slimmer.
            let (base, slim) = (0.27, 0.8);
            let ends = [-1.0, 1.0].map(|end| end * (size.y - base) / 2.0);
            if kind == Kind::Column {
                let drum = |radius: f32, height: f32, y: f32| {
                    Mesh::from(Cylinder::new(radius, height)).translated_by(Vec3::Y * y)
                };
                let radius = size.x / 2.0;
                vec![
                    drum(radius * slim, size.y, 0.0),
                    drum(radius, base, ends[0]),
                    drum(radius, base, ends[1]),
                ]
            } else {
                let shaft = Vec3::new(size.x * slim, size.y, size.z * slim);
                vec![
                    boxed(shaft, Vec3::ZERO),
                    plate(base, ends[0]),
                    plate(base, ends[1]),
                ]
            }
        }
        Kind::Girder => {
            let flange = 0.09;
            let y = (size.y - flange) / 2.0;
            let web = Vec3::new(size.x * 0.7, size.y - flange, size.z);
            vec![
                boxed(web, Vec3::ZERO),
                plate(flange, y),
                plate(flange, inset - y),
            ]
        }
        Kind::Truss => {
            let mut parts = lattice(size.xyz(), Quat::IDENTITY);
            parts.push(plate(0.045, size.y / 2.0 - 0.0225));
            parts
        }
        // The same lattice, stood on end.
        Kind::Mast => lattice(size.xzy(), Quat::from_rotation_x(-FRAC_PI_2)),
    };
    parts
        .into_iter()
        .reduce(|mut all, part| {
            all.merge(&part).expect("all parts are plain primitives");
            all
        })
        .expect("every kind has parts")
}

/// Four chords along z with struts and diagonals on every side, turned by `turn`.
fn lattice(size: Vec3, turn: Quat) -> Vec<Mesh> {
    let mut parts = Vec::new();
    let mut bar = |from: Vec3, to: Vec3| {
        let along = to - from;
        let rotation = Quat::from_rotation_arc(Vec3::Z, along.normalize());
        parts.push(
            Mesh::from(Cuboid::new(BAR, BAR, along.length())).transformed_by(
                Transform::from_translation(turn * ((from + to) / 2.0))
                    .with_rotation(turn * rotation),
            ),
        );
    };
    let half = (size - Vec3::new(BAR, BAR, 0.0)) / 2.0;
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .map(|(x, y)| Vec2::new(x * half.x, y * half.y));
    for corner in corners {
        bar(corner.extend(-half.z), corner.extend(half.z));
    }
    let bays = (size.z / TILE_SIZE).round().max(1.0) as usize;
    let step = (size.z - BAR) / bays as f32;
    let z = |bay: usize| (BAR - size.z) / 2.0 + bay as f32 * step;
    for side in 0..4 {
        let (a, b) = (corners[side], corners[(side + 1) % 4]);
        for bay in 0..=bays {
            bar(a.extend(z(bay)), b.extend(z(bay)));
        }
        for bay in 0..bays {
            // Zigzag.
            let (a, b) = if bay % 2 == 0 { (a, b) } else { (b, a) };
            bar(a.extend(z(bay)), b.extend(z(bay + 1)));
        }
    }
    parts
}

/// Panels of slightly different greys around the city, facing +z.
fn panels() -> Mesh {
    let mut rng = StdRng::seed_from_u64(0);
    let mut mesh = Mesh::from(Rectangle::from_size(Vec2::ZERO))
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0; 4]; 4]);
    let count = (PANELLED / PANEL).ceil().as_ivec2();
    for y in -count.y..count.y {
        for x in -count.x..count.x {
            let grey = rng.random_range(0.05..0.1);
            let at = (IVec2::new(x, y).as_vec2() + 0.5) * PANEL;
            let panel = Mesh::from(Rectangle::from_size(PANEL - 0.12))
                .translated_by(at.extend(0.0))
                .with_inserted_attribute(
                    Mesh::ATTRIBUTE_COLOR,
                    vec![[grey, grey, grey * 1.15, 1.0]; 4],
                );
            mesh.merge(&panel).expect("all panels have the same layout");
        }
    }
    mesh
}
