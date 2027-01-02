//! What happens when the wave touches the server: a splash at the server, seen through everything,
//! and an arrow around the crosshair that points to it for as long as its outline shows.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::{SERVER, SERVER_COLOR, Scan, ScanGizmos, outline_alpha, server_feet, since_reached};
use crate::{
    core::session::game_start,
    interaction::active,
    player::{LookAngles, Player},
    ui::hud::arrow::{aim, chevron, paint},
    world::stations::Stations,
};

/// Farther out than the enemy arrow, so that the two never overlap.
const ARROW_RADIUS_PX: f32 = 62.0;
const RINGS: usize = 3;
const DROPS: usize = 12;
/// Seconds from one ring of the splash to the next, and how long each spreads.
const RING_DELAY: f32 = 0.18;
const RING_SECONDS: f32 = 0.9;
/// The size of the splash as a fraction of its distance, so that it looks as big from afar.
const SPREAD: f32 = 0.12;
/// Its smallest radius in metres, for a server close by.
const MIN_RADIUS: f32 = 2.0;

pub(super) struct ServerHitPlugin;

impl Plugin for ServerHitPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(start, spawn_arrow).add_systems(
            Update,
            (draw_splash, active.pipe(update_arrow))
                .after(super::start_scan)
                .run_if(resource_exists::<Stations>),
        );
    }
}

#[derive(Component)]
struct ServerArrow;

fn spawn_arrow(mut commands: Commands) {
    commands.spawn((
        Name::new("Server direction arrow"),
        ServerArrow,
        chevron(SERVER_COLOR),
    ));
}

fn update_arrow(
    active: In<bool>,
    time: Res<Time>,
    scan: Res<Scan>,
    stations: Res<Stations>,
    player: Single<(&Transform, &LookAngles), With<Player>>,
    arrow: Single<(&mut Visibility, &mut UiTransform, &Children), With<ServerArrow>>,
    mut colors: Query<&mut BackgroundColor>,
) {
    let (mut visibility, mut transform, arms) = arrow.into_inner();
    let target = scan.0.zip(server_feet(&stations)).filter(|_| active.0);
    let alpha = target.map_or(0.0, |((at, origin), feet)| {
        outline_alpha(time.elapsed() - at, feet.distance(origin))
    });
    let Some((_, feet)) = target.filter(|_| alpha > 0.0) else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    let (player, look) = *player;
    transform.set_if_neq(aim(look, feet - player.translation, ARROW_RADIUS_PX));
    paint(arms, SERVER_COLOR.with_alpha(alpha), &mut colors);
    visibility.set_if_neq(Visibility::Inherited);
}

/// How far a ring has spread, from 0 to 1, or `None` while it is not there.
fn ring_spread(since_hit: f32, ring: usize) -> Option<f32> {
    let progress = (since_hit - ring as f32 * RING_DELAY) / RING_SECONDS;
    // Fast at first, then slowing down.
    (0.0..1.0)
        .contains(&progress)
        .then(|| 1.0 - (1.0 - progress).powi(2))
}

fn draw_splash(
    time: Res<Time>,
    scan: Res<Scan>,
    stations: Res<Stations>,
    player: Single<&Transform, With<Player>>,
    mut gizmos: Gizmos<ScanGizmos>,
) {
    let Some(((at, origin), feet)) = scan.0.zip(server_feet(&stations)) else {
        return;
    };
    let Some(since_hit) = since_reached(time.elapsed() - at, feet.distance(origin)) else {
        return;
    };
    let middle = feet + Vec3::Y * SERVER.y / 2.0;
    let to_player = player.translation - middle;
    let size = (SPREAD * to_player.length()).max(MIN_RADIUS);
    let facing = Quat::from_rotation_arc(Vec3::Z, to_player.normalize_or(Vec3::Z));
    for ring in 0..RINGS {
        let Some(spread) = ring_spread(since_hit, ring) else {
            continue;
        };
        let color = SERVER_COLOR.with_alpha(1.0 - spread);
        gizmos.circle(Isometry3d::new(middle, facing), size * spread, color);
        // The first ring throws drops ahead of it.
        if ring == 0 {
            for drop in 0..DROPS {
                let out = Vec2::from_angle(TAU * drop as f32 / DROPS as f32).extend(0.0);
                let [from, to] =
                    [1.1, 1.4].map(|reach| middle + facing * out * size * spread * reach);
                gizmos.line(from, to, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::{state::app::StatesPlugin, time::TimeUpdateStrategy};

    use super::*;
    use crate::{player::LifeState, ui::pause::PauseState};

    #[test]
    fn arrow_points_to_the_server_once_the_wave_reaches_it() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .init_state::<LifeState>()
            .init_state::<PauseState>()
            .insert_resource(Scan(Some((Duration::ZERO, Vec3::ZERO))))
            // 40 m to the right, which the wave reaches after a second.
            .insert_resource(Stations {
                list: Vec::new(),
                server: Some((IVec2::new(44, 0), 0)),
            })
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                250,
            )))
            .add_systems(Startup, spawn_arrow)
            .add_systems(Update, active.pipe(update_arrow));
        app.world_mut()
            .spawn((Player, Transform::default(), LookAngles::default()));
        let mut arrow = |updates| {
            for _ in 0..updates {
                app.update();
            }
            let mut arrows = app
                .world_mut()
                .query_filtered::<(&Visibility, &UiTransform), With<ServerArrow>>();
            let (visibility, transform) = arrows.single(app.world()).unwrap();
            (*visibility, *transform)
        };
        assert_eq!(arrow(4).0, Visibility::Hidden, "the wave is on its way");
        let (visibility, transform) = arrow(3);
        assert_eq!(visibility, Visibility::Inherited);
        let Val::Px(right) = transform.translation.x else {
            panic!("{transform:?}");
        };
        assert!((right - ARROW_RADIUS_PX).abs() < 1.0, "{right}");
        assert_eq!(arrow(8).0, Visibility::Hidden, "the outline has faded");
    }

    #[test]
    fn rings_start_one_after_another_and_end() {
        assert_eq!(ring_spread(0.0, 0), Some(0.0));
        assert_eq!(ring_spread(0.1, 1), None);
        assert!(ring_spread(0.5, 0) > ring_spread(0.5, 1));
        assert_eq!(ring_spread(2.0, RINGS - 1), None);
    }
}
