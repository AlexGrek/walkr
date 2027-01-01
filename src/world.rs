//! Demo map: floor, perimeter walls and a seeded scatter of static and dynamic cubes.

use std::f32::consts::{FRAC_PI_2, SQRT_2};

use avian3d::prelude::*;
use bevy::prelude::*;
use rand::{RngExt, SeedableRng, rngs::StdRng};

const ARENA_SIZE: f32 = 60.0;
const FLOOR_THICKNESS: f32 = 1.0;
const WALL_HEIGHT: f32 = 3.0;
const WALL_THICKNESS: f32 = 1.0;

const SEED: u64 = 0x5EED;
const CUBE_COUNT: usize = 80;
const STATIC_COUNT: usize = CUBE_COUNT * 2 / 5;
const SPAWN_CLEAR_RADIUS: f32 = 4.0;
const MIN_EDGE: f32 = 0.5;
const PLATFORM_MAX_EDGE: f32 = 1.2;
const MAX_EDGE: f32 = 2.5;
const PLATFORM_CHANCE: f64 = 0.8;
const MIN_DROP: f32 = 0.2;
const MAX_DROP: f32 = 4.0;
const DYNAMIC_DENSITY: f32 = 40.0;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (spawn_arena, spawn_cubes));
    }
}

fn spawn_arena(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(Cuboid::default());
    let floor = materials.add(Color::srgb(0.35, 0.37, 0.4));
    let wall = materials.add(Color::srgb(0.5, 0.47, 0.43));

    let mut spawn_block = |name: &'static str, material: &Handle<StandardMaterial>, transform| {
        commands.spawn((
            Name::new(name),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            // avian scales the unit collider by the Transform scale.
            transform,
            RigidBody::Static,
            Collider::cuboid(1.0, 1.0, 1.0),
        ));
    };

    spawn_block(
        "Floor",
        &floor,
        Transform::from_xyz(0.0, -FLOOR_THICKNESS / 2.0, 0.0).with_scale(Vec3::new(
            ARENA_SIZE,
            FLOOR_THICKNESS,
            ARENA_SIZE,
        )),
    );

    // Walls sit just outside the floor edge; the extra length closes the corners.
    let offset = (ARENA_SIZE + WALL_THICKNESS) / 2.0;
    let size = Vec3::new(
        ARENA_SIZE + 2.0 * WALL_THICKNESS,
        WALL_HEIGHT,
        WALL_THICKNESS,
    );
    for quarter in 0..4 {
        let rotation = Quat::from_rotation_y(quarter as f32 * FRAC_PI_2);
        spawn_block(
            "Wall",
            &wall,
            Transform {
                translation: rotation * Vec3::new(0.0, WALL_HEIGHT / 2.0, offset),
                rotation,
                scale: size,
            },
        );
    }
}

fn spawn_cubes(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(Cuboid::default());

    for (index, cube) in layout(SEED).into_iter().enumerate() {
        let mut entity = commands.spawn((
            Name::new(format!("Cube {index}")),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(materials.add(Color::hsl(cube.hue, 0.65, 0.55))),
            Transform::from_translation(cube.position)
                .with_rotation(Quat::from_rotation_y(cube.yaw))
                .with_scale(Vec3::splat(cube.edge)),
            Collider::cuboid(1.0, 1.0, 1.0),
        ));
        if cube.dynamic {
            entity.insert((
                RigidBody::Dynamic,
                ColliderDensity(DYNAMIC_DENSITY),
                TransformInterpolation,
            ));
        } else {
            entity.insert(RigidBody::Static);
        }
    }
}

struct CubeSpec {
    position: Vec3,
    edge: f32,
    yaw: f32,
    hue: f32,
    dynamic: bool,
}

impl CubeSpec {
    /// Horizontal bounding radius, valid for any yaw.
    fn radius(&self) -> f32 {
        self.edge * SQRT_2 / 2.0
    }

    fn overlaps(&self, other: &Self) -> bool {
        let gap = self.position - other.position;
        gap.xz().length() < self.radius() + other.radius()
            && gap.y.abs() < (self.edge + other.edge) / 2.0
    }
}

/// Static cubes come first, resting on the floor; dynamic ones start in the air.
/// No two overlap, so the solver never has to blast them apart.
fn layout(seed: u64) -> Vec<CubeSpec> {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut cubes: Vec<CubeSpec> = Vec::with_capacity(CUBE_COUNT);

    while cubes.len() < CUBE_COUNT {
        let dynamic = cubes.len() >= STATIC_COUNT;
        let edge = if dynamic {
            rng.random_range(MIN_EDGE..MAX_EDGE)
        } else if rng.random_bool(PLATFORM_CHANCE) {
            rng.random_range(MIN_EDGE..PLATFORM_MAX_EDGE)
        } else {
            rng.random_range(PLATFORM_MAX_EDGE..MAX_EDGE)
        };
        let drop = if dynamic {
            rng.random_range(MIN_DROP..MAX_DROP)
        } else {
            0.0
        };
        let reach = ARENA_SIZE / 2.0 - edge * SQRT_2 / 2.0;
        let cube = CubeSpec {
            position: Vec3::new(
                rng.random_range(-reach..reach),
                edge / 2.0 + drop,
                rng.random_range(-reach..reach),
            ),
            edge,
            yaw: rng.random_range(0.0..FRAC_PI_2),
            hue: rng.random_range(0.0..360.0),
            dynamic,
        };

        let blocks_spawn = cube.position.xz().length() - cube.radius() < SPAWN_CLEAR_RADIUS;
        if !blocks_spawn && !cubes.iter().any(|other| cube.overlaps(other)) {
            cubes.push(cube);
        }
    }

    cubes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_keeps_spawn_clear_and_stays_inside_walls() {
        let cubes = layout(SEED);
        assert_eq!(cubes.len(), CUBE_COUNT);

        for (i, cube) in cubes.iter().enumerate() {
            let (position, radius) = (cube.position, cube.radius());
            assert!(position.xz().length() - radius >= SPAWN_CLEAR_RADIUS);
            assert!(position.x.abs().max(position.z.abs()) + radius <= ARENA_SIZE / 2.0);
            assert!(position.y >= cube.edge / 2.0);
            assert!(!cubes[i + 1..].iter().any(|other| cube.overlaps(other)));
        }
    }
}
