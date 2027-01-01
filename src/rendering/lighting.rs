use std::f32::consts::TAU;

use bevy::{
    light::{CascadeShadowConfigBuilder, NotShadowCaster},
    prelude::*,
};

use super::palette::CityPalette;
use crate::{
    core::session::game_start,
    world::{
        WorldConfig,
        map::{LEVEL, SUBHEIGHT_SIZE},
    },
};

/// High enough that platforms under other platforms stay readable.
const AMBIENT_BRIGHTNESS: f32 = 250.0;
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
/// (hue offset in degrees, orbit radius m, platform level from the middle one, speed rad/s)
const LAMPS: [(f32, f32, i8, f32); 5] = [
    (0.0, 6.0, 0, 0.6),
    (-15.0, 10.0, 1, -0.4),
    (22.0, 15.0, -1, 0.3),
    (44.0, 20.0, 2, -0.2),
    (155.0, 18.0, -2, 0.25),
];

pub struct LightingPlugin;

impl Plugin for LightingPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(start, (setup_night_light, spawn_lamps))
            .add_systems(Update, orbit_lamps);
    }
}

#[derive(Component)]
struct Orbit {
    centre: Vec3,
    radius: f32,
    speed: f32,
    angle: f32,
}

impl Orbit {
    fn position(&self) -> Vec3 {
        let (sin, cos) = self.angle.sin_cos();
        self.centre + Vec3::new(cos, 0.0, sin) * self.radius
    }
}

fn setup_night_light(mut commands: Commands, config: Res<WorldConfig>) {
    let palette = CityPalette::from_seed(config.seed);
    commands.insert_resource(GlobalAmbientLight {
        color: palette.ambient_light(),
        brightness: AMBIENT_BRIGHTNESS,
        ..default()
    });
    commands.spawn((
        Name::new("Moon"),
        DirectionalLight {
            color: palette.moonlight(),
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
    config: Res<WorldConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let palette = CityPalette::from_seed(config.seed);
    let bulb = meshes.add(Sphere::new(LAMP_BULB_RADIUS));
    for (i, (hue_offset, radius, level, speed)) in LAMPS.into_iter().enumerate() {
        let color = palette.neon(hue_offset);
        let orbit = Orbit {
            centre: config.mode.centre()
                + Vec3::Y * (f32::from(level) * LEVEL_HEIGHT + LAMP_CLEARANCE),
            radius,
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
