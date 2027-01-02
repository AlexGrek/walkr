//! The scan: a press sends out a wave that outlines the exits and the central server, through
//! everything, as it reaches them.

mod mark;
mod server;
mod wave;

use std::time::Duration;

use bevy::prelude::*;

use super::SERVER;
use crate::{
    core::session::game_start,
    input::PlayerInput,
    player::Player,
    world::{
        map::{LAYER_HEIGHT, SUBHEIGHT_SIZE, TILE_SIZE},
        stations::{CAB_DEPTH, CAB_WIDTH, Stations},
    },
};

/// From one scan to the next.
const COOLDOWN: Duration = Duration::from_secs(4);
/// How long an outline stays once the wave reaches it, fading over the second half.
const REVEAL: Duration = Duration::from_secs(2);
/// Metres the wave has spread after one second. It speeds up, so that it is slow enough to see
/// nearby and still crosses the city in about two seconds.
const WAVE_SPREAD: f32 = 40.0;
/// Of a cab, standing at its dock.
const EXIT: Vec3 = Vec3::new(
    CAB_WIDTH as f32 * TILE_SIZE,
    3.0 * LAYER_HEIGHT,
    CAB_DEPTH as f32 * TILE_SIZE,
);
const EXIT_COLOR: Color = Color::srgb(0.2, 1.0, 0.5);
const SERVER_COLOR: Color = Color::srgb(1.0, 0.7, 0.1);

/// When and where the last scan of this city started.
#[derive(Resource, Default)]
struct Scan(Option<(Duration, Vec3)>);

impl Scan {
    /// How far the next scan has recharged, from 0 to 1; 1 is ready.
    fn recharged(&self, now: Duration) -> f32 {
        self.0.map_or(1.0, |(at, _)| {
            (now - at).div_duration_f32(COOLDOWN).min(1.0)
        })
    }
}

#[derive(Default, Reflect, GizmoConfigGroup)]
struct ScanGizmos;

pub struct ScanPlugin;

impl Plugin for ScanPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_plugins((mark::MarkPlugin, server::ServerHitPlugin, wave::WavePlugin))
            .init_resource::<Scan>()
            .insert_gizmo_config(
                ScanGizmos,
                GizmoConfig {
                    // In front of everything, so walls do not hide the outlines.
                    depth_bias: -1.0,
                    line: GizmoLineConfig {
                        width: 3.0,
                        ..default()
                    },
                    ..default()
                },
            )
            .add_systems(start, |mut scan: ResMut<Scan>| scan.0 = None)
            .add_systems(
                Update,
                (
                    start_scan,
                    draw_outlines.run_if(resource_exists::<Stations>),
                )
                    .chain(),
            );
    }
}

fn distance_reached(age: Duration) -> f32 {
    WAVE_SPREAD * age.as_secs_f32().powi(2)
}

/// Seconds since the wave reached something this far from where the scan started.
fn since_reached(age: Duration, distance: f32) -> Option<f32> {
    let since = age.as_secs_f32() - (distance / WAVE_SPREAD).sqrt();
    (since >= 0.0).then_some(since)
}

/// The opacity of an outline this far from where the scan started.
fn outline_alpha(age: Duration, distance: f32) -> f32 {
    since_reached(age, distance).map_or(0.0, |since| {
        (2.0 * (1.0 - since / REVEAL.as_secs_f32())).clamp(0.0, 1.0)
    })
}

/// Where the server stands.
fn server_feet(stations: &Stations) -> Option<Vec3> {
    let (at, height) = stations.server?;
    let middle = (at.as_vec2() + 0.5) * TILE_SIZE;
    Some(Vec3::new(
        middle.x,
        height as f32 * SUBHEIGHT_SIZE,
        middle.y,
    ))
}

fn start_scan(
    time: Res<Time>,
    input: Res<PlayerInput>,
    player: Single<&Transform, With<Player>>,
    mut scan: ResMut<Scan>,
) {
    if input.scan && scan.recharged(time.elapsed()) >= 1.0 {
        scan.0 = Some((time.elapsed(), player.translation));
    }
}

fn draw_outlines(
    time: Res<Time>,
    scan: Res<Scan>,
    stations: Res<Stations>,
    mut gizmos: Gizmos<ScanGizmos>,
) {
    let Some((at, origin)) = scan.0 else {
        return;
    };
    let age = time.elapsed() - at;
    let mut outline = |feet: Transform, size: Vec3, color: Color| {
        let alpha = outline_alpha(age, feet.translation.distance(origin));
        if alpha > 0.0 {
            let middle = feet * Transform::from_xyz(0.0, size.y / 2.0, 0.0).with_scale(size);
            gizmos.cube(middle, color.with_alpha(alpha));
        }
    };
    for station in &stations.list {
        outline(station.dock(), EXIT, EXIT_COLOR);
    }
    if let Some(feet) = server_feet(&stations) {
        outline(Transform::from_translation(feet), SERVER, SERVER_COLOR);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use bevy::time::TimeUpdateStrategy;

    #[test]
    fn scans_again_only_after_the_cooldown() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<PlayerInput>()
            .init_resource::<Scan>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                250,
            )))
            .add_systems(Update, start_scan);
        app.world_mut().spawn((Player, Transform::default()));
        app.update();
        assert!(app.world().resource::<Scan>().0.is_none());

        // Pressing in every frame for 8 seconds starts a scan every 4 seconds.
        app.world_mut().resource_mut::<PlayerInput>().scan = true;
        let mut starts = Vec::new();
        for _ in 0..=32 {
            app.update();
            starts.push(app.world().resource::<Scan>().0.unwrap().0);
        }
        starts.dedup();
        let since_first: Vec<_> = starts.iter().map(|&at| at - starts[0]).collect();
        assert_eq!(since_first, [0, 4, 8].map(Duration::from_secs));
    }

    #[test]
    fn outlines_appear_when_the_wave_reaches_them_and_fade() {
        let alpha = |seconds, distance| outline_alpha(Duration::from_secs_f32(seconds), distance);
        // The wave is 40 m away after a second.
        assert_eq!(alpha(0.9, 40.0), 0.0);
        assert_eq!(alpha(1.1, 40.0), 1.0);
        assert!((0.1..0.9).contains(&alpha(2.5, 40.0)));
        assert_eq!(alpha(3.1, 40.0), 0.0);
    }
}
