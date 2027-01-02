//! The mark under the crosshair that fills while the scan recharges.

use bevy::prelude::*;

use super::Scan;
use crate::{
    core::session::{GamePhase, game_start},
    interaction::active,
};

pub(super) struct MarkPlugin;

impl Plugin for MarkPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(start, spawn_mark)
            .add_systems(Update, active.pipe(update_mark).after(super::start_scan));
    }
}

/// The dark track of the mark.
#[derive(Component)]
struct MarkTrack;

/// The cyan fill inside [`MarkTrack`].
#[derive(Component)]
struct MarkFill;

fn spawn_mark(mut commands: Commands) {
    commands.spawn((
        Name::new("Scan recharge"),
        DespawnOnExit(GamePhase::Playing),
        MarkTrack,
        Visibility::Hidden,
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            left: percent(50),
            top: percent(50),
            width: px(28),
            height: px(3),
            margin: UiRect {
                left: px(-14),
                top: px(14),
                ..default()
            },
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
        children![(
            MarkFill,
            Pickable::IGNORE,
            Node {
                width: percent(0),
                height: percent(100),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(Color::srgba(0.35, 0.9, 1.0, 0.8)),
        )],
    ));
}

fn update_mark(
    active: In<bool>,
    time: Res<Time>,
    scan: Res<Scan>,
    mut track: Single<&mut Visibility, With<MarkTrack>>,
    mut fill: Single<&mut Node, With<MarkFill>>,
) {
    let recharged = scan.recharged(time.elapsed());
    let recharging = recharged < 1.0;
    track.set_if_neq(if active.0 && recharging {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if recharging {
        fill.width = percent(recharged * 100.0);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::{state::app::StatesPlugin, time::TimeUpdateStrategy};

    use super::*;
    use crate::{player::LifeState, ui::pause::PauseState};

    fn run(app: &mut App, updates: usize) {
        for _ in 0..updates {
            app.update();
        }
    }

    fn visible(app: &mut App) -> bool {
        let mut query = app
            .world_mut()
            .query_filtered::<&Visibility, With<MarkTrack>>();
        *query.single(app.world()).unwrap() == Visibility::Inherited
    }

    fn scan_now(app: &mut App) {
        let now = app.world().resource::<Time>().elapsed();
        app.world_mut().resource_mut::<Scan>().0 = Some((now, Vec3::ZERO));
    }

    #[test]
    fn shows_only_while_recharging_in_play() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, MarkPlugin))
            .init_state::<LifeState>()
            .init_state::<PauseState>()
            .init_resource::<Scan>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                250,
            )));
        run(&mut app, 2);
        assert!(!visible(&mut app), "no scan yet");

        scan_now(&mut app);
        run(&mut app, 8);
        assert!(visible(&mut app));
        let mut query = app.world_mut().query_filtered::<&Node, With<MarkFill>>();
        assert_eq!(query.single(app.world()).unwrap().width, percent(50.0));

        run(&mut app, 8);
        assert!(!visible(&mut app), "recharged");

        scan_now(&mut app);
        run(&mut app, 1);
        assert!(visible(&mut app));
        app.world_mut()
            .resource_mut::<NextState<PauseState>>()
            .set(PauseState::Paused);
        run(&mut app, 2);
        assert!(!visible(&mut app), "paused");
    }
}
