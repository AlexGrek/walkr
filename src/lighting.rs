use std::f32::consts::TAU;

use bevy::{
    light::{CascadeShadowConfigBuilder, NotShadowCaster},
    prelude::*,
};

use crate::world::map::{LEVEL, SUBHEIGHT_SIZE};

// It is always night.
const SKY_COLOR: Color = Color::srgb(0.015, 0.008, 0.035);
const AMBIENT_COLOR: Color = Color::srgb(0.5, 0.45, 1.0);
/// High enough that platforms under other platforms stay readable.
const AMBIENT_BRIGHTNESS: f32 = 250.0;
const MOON_COLOR: Color = Color::srgb(0.6, 0.7, 1.0);
const MOON_ILLUMINANCE: f32 = 600.0;
/// Radians off vertical, so that edges read.
const MOON_TILT: f32 = 0.35;
/// Covers the diagonal of the 99 x 99 m city.
const SHADOW_DISTANCE: f32 = 140.0;
const FIRST_CASCADE_FAR_BOUND: f32 = 8.0;

const LAMP_INTENSITY: f32 = 1_000_000.0;
const LAMP_RANGE: f32 = 25.0;
const LAMP_BULB_RADIUS: f32 = 0.15;
const LAMP_GLOW: f32 = 8.0;
const LEVEL_HEIGHT: f32 = LEVEL as f32 * SUBHEIGHT_SIZE;
/// Metres a lamp flies above its platform level.
const LAMP_CLEARANCE: f32 = 2.0;
/// (colour, orbit radius m, platform level, angular speed rad/s)
const LAMPS: [(Color, f32, i8, f32); 5] = [
    (Color::srgb(1.0, 0.1, 0.8), 6.0, 0, 0.6),
    (Color::srgb(0.1, 0.9, 1.0), 10.0, 1, -0.4),
    (Color::srgb(0.55, 0.2, 1.0), 15.0, -1, 0.3),
    (Color::srgb(1.0, 0.35, 0.05), 20.0, 2, -0.2),
    (Color::srgb(0.1, 1.0, 0.45), 18.0, -2, 0.25),
];

pub struct LightingPlugin;

impl Plugin for LightingPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(SKY_COLOR))
            .insert_resource(GlobalAmbientLight {
                color: AMBIENT_COLOR,
                brightness: AMBIENT_BRIGHTNESS,
                ..default()
            })
            .add_systems(Startup, (spawn_moon, spawn_lamps))
            .add_systems(Update, orbit_lamps);
    }
}

#[derive(Component)]
struct Orbit {
    radius: f32,
    height: f32,
    speed: f32,
    angle: f32,
}

impl Orbit {
    fn position(&self) -> Vec3 {
        let (sin, cos) = self.angle.sin_cos();
        Vec3::new(cos * self.radius, self.height, sin * self.radius)
    }
}

fn spawn_moon(mut commands: Commands) {
    commands.spawn((
        Name::new("Moon"),
        DirectionalLight {
            color: MOON_COLOR,
            illuminance: MOON_ILLUMINANCE,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(
            EulerRot::YXZ,
            MOON_TILT,
            MOON_TILT - TAU / 4.0,
            0.0,
        )),
        CascadeShadowConfigBuilder {
            first_cascade_far_bound: FIRST_CASCADE_FAR_BOUND,
            maximum_distance: SHADOW_DISTANCE,
            ..default()
        }
        .build(),
    ));
}

fn spawn_lamps(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let bulb = meshes.add(Sphere::new(LAMP_BULB_RADIUS));
    for (i, (color, radius, level, speed)) in LAMPS.into_iter().enumerate() {
        let orbit = Orbit {
            radius,
            height: f32::from(level) * LEVEL_HEIGHT + LAMP_CLEARANCE,
            speed,
            angle: i as f32 * TAU / LAMPS.len() as f32,
        };
        commands.spawn((
            Name::new(format!("Lamp {i}")),
            PointLight {
                color,
                intensity: LAMP_INTENSITY,
                range: LAMP_RANGE,
                shadow_maps_enabled: true,
                ..default()
            },
            Transform::from_translation(orbit.position()),
            orbit,
            children![(
                Name::new(format!("Lamp {i} bulb")),
                Mesh3d(bulb.clone()),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: color,
                    emissive: color.to_linear() * LAMP_GLOW,
                    ..default()
                })),
                NotShadowCaster,
            )],
        ));
    }
}

fn orbit_lamps(time: Res<Time>, mut lamps: Query<(&mut Orbit, &mut Transform)>) {
    for (mut orbit, mut transform) in &mut lamps {
        orbit.angle = (orbit.angle + orbit.speed * time.delta_secs()) % TAU;
        transform.translation = orbit.position();
    }
}
