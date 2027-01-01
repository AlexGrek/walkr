use std::f32::consts::TAU;

use bevy::{
    light::{CascadeShadowConfigBuilder, NotShadowCaster},
    prelude::*,
};

const DAY_LENGTH_SECS: f32 = 120.0;
/// Fraction of a day: 0 is midnight, 0.5 is noon.
const START_TIME_OF_DAY: f32 = 0.375;
const SUN_ILLUMINANCE: f32 = light_consts::lux::AMBIENT_DAYLIGHT;
/// Keeps the noon sun off the zenith, so shadows stay visible.
const SUN_TILT: f32 = 0.5;
const SUN_NOON_COLOR: Color = Color::srgb(1.0, 0.97, 0.92);
const SUN_HORIZON_COLOR: Color = Color::srgb(1.0, 0.5, 0.2);
const AMBIENT_NIGHT: f32 = 200.0;
const AMBIENT_DAY: f32 = 400.0;
const AMBIENT_NIGHT_COLOR: Color = Color::srgb(0.45, 0.55, 1.0);
const SKY_NIGHT: Color = Color::srgb(0.01, 0.015, 0.04);
const SKY_HORIZON: Color = Color::srgb(0.55, 0.3, 0.25);
const SKY_DAY: Color = Color::srgb(0.45, 0.65, 0.9);
/// Covers the diagonal of the 60 x 60 m arena.
const SHADOW_DISTANCE: f32 = 90.0;
const FIRST_CASCADE_FAR_BOUND: f32 = 8.0;

const LAMP_INTENSITY: f32 = 1_000_000.0;
const LAMP_RANGE: f32 = 25.0;
const LAMP_BULB_RADIUS: f32 = 0.15;
const LAMP_GLOW: f32 = 8.0;
/// (colour, orbit radius m, height m, angular speed rad/s)
const LAMPS: [(Color, f32, f32, f32); 4] = [
    (Color::srgb(1.0, 0.15, 0.1), 6.0, 2.0, 0.6),
    (Color::srgb(0.1, 1.0, 0.2), 10.0, 3.5, -0.4),
    (Color::srgb(0.15, 0.3, 1.0), 15.0, 5.0, 0.3),
    (Color::srgb(1.0, 0.2, 0.9), 20.0, 2.8, -0.2),
];

pub struct LightingPlugin;

impl Plugin for LightingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (spawn_sun, spawn_lamps))
            .add_systems(Update, (update_day_cycle, orbit_lamps));
    }
}

#[derive(Component)]
struct Sun;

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

struct SkyState {
    to_sun: Vec3,
    sun_illuminance: f32,
    sun_color: Color,
    ambient_brightness: f32,
    ambient_color: Color,
    clear_color: Color,
}

fn sky_state(time_of_day: f32) -> SkyState {
    let (sin, cos) = ((time_of_day - 0.25) * TAU).sin_cos();
    let to_sun = Vec3::new(cos, sin * SUN_TILT.cos(), sin * SUN_TILT.sin());
    let height = to_sun.y;
    let daylight = (height / 0.4).clamp(0.0, 1.0);
    // Starts slightly below the horizon so dawn and dusk glow before the sun is up.
    let twilight = ((height + 0.2) / 0.3).clamp(0.0, 1.0);
    SkyState {
        to_sun,
        sun_illuminance: SUN_ILLUMINANCE * (height / 0.25).clamp(0.0, 1.0),
        sun_color: SUN_HORIZON_COLOR.mix(&SUN_NOON_COLOR, daylight),
        ambient_brightness: AMBIENT_NIGHT.lerp(AMBIENT_DAY, daylight),
        ambient_color: AMBIENT_NIGHT_COLOR.mix(&Color::WHITE, daylight),
        clear_color: SKY_NIGHT
            .mix(&SKY_HORIZON, twilight)
            .mix(&SKY_DAY, daylight),
    }
}

fn spawn_sun(mut commands: Commands) {
    commands.spawn((
        Name::new("Sun"),
        Sun,
        DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        },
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
    for (i, (color, radius, height, speed)) in LAMPS.into_iter().enumerate() {
        let orbit = Orbit {
            radius,
            height,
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

fn update_day_cycle(
    time: Res<Time>,
    mut sun: Single<(&mut DirectionalLight, &mut Transform), With<Sun>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut clear_color: ResMut<ClearColor>,
) {
    let days = time.elapsed_secs_f64() / f64::from(DAY_LENGTH_SECS);
    let sky = sky_state((days + f64::from(START_TIME_OF_DAY)).fract() as f32);
    let (light, transform) = &mut *sun;
    light.illuminance = sky.sun_illuminance;
    light.color = sky.sun_color;
    transform.look_to(-sky.to_sun, Vec3::Y);
    ambient.brightness = sky.ambient_brightness;
    ambient.color = sky.ambient_color;
    clear_color.0 = sky.clear_color;
}

fn orbit_lamps(time: Res<Time>, mut lamps: Query<(&mut Orbit, &mut Transform)>) {
    for (mut orbit, mut transform) in &mut lamps {
        orbit.angle = (orbit.angle + orbit.speed * time.delta_secs()) % TAU;
        transform.translation = orbit.position();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noon_is_bright_and_midnight_is_dark() {
        let noon = sky_state(0.5);
        assert_eq!(noon.sun_illuminance, SUN_ILLUMINANCE);
        assert!(noon.to_sun.y > 0.8);
        assert_eq!(sky_state(0.0).sun_illuminance, 0.0);
    }
}
