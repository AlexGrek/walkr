//! Wall-clock frame timing and its top-right HUD readout.

use std::{collections::VecDeque, time::Instant};

use bevy::prelude::*;
use bevy::ui::UiSystems;
use bevy::ui_widgets::Activate;

use super::pause::PauseState;
use crate::core::session::{GamePhase, game_start};

const WINDOW_SECONDS: f64 = 2.0;
const REFRESH_SECONDS: f64 = 0.25;
const STUTTER_SECONDS: f64 = 0.05;

pub(crate) struct FpsPlugin;

impl Plugin for FpsPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.init_resource::<FpsDisplay>()
            .add_systems(start, spawn_overlay)
            .add_systems(PostUpdate, update_overlay.before(UiSystems::Prepare));
    }
}

#[derive(Resource)]
pub(super) struct FpsDisplay(bool);

impl Default for FpsDisplay {
    fn default() -> Self {
        Self(true)
    }
}

impl FpsDisplay {
    pub(super) fn label(&self) -> &'static str {
        if self.0 {
            "FPS counter: On"
        } else {
            "FPS counter: Off"
        }
    }
}

pub(super) fn toggle_fps(
    activate: On<Activate>,
    mut display: ResMut<FpsDisplay>,
    children: Query<&Children>,
    mut labels: Query<&mut Text>,
) -> Result {
    let label = children.get(activate.entity)?[0];
    let mut label = labels.get_mut(label)?;
    display.0 = !display.0;
    label.0 = display.label().into();
    Ok(())
}

#[derive(Component)]
struct FpsOverlay;

fn spawn_overlay(mut commands: Commands) {
    commands.spawn((
        Name::new("FPS overlay"),
        DespawnOnExit(GamePhase::Playing),
        FpsOverlay,
        FrameTimes::default(),
        Text::new("FPS --  1% low --  Stutters 0"),
        TextFont::from_font_size(13.0),
        TextColor(Color::srgb(0.65, 0.92, 0.72)),
        TextLayout::no_wrap(),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
        Pickable::IGNORE,
        GlobalZIndex(110),
        Node {
            position_type: PositionType::Absolute,
            top: px(8),
            right: px(10),
            padding: UiRect::axes(px(6), px(3)),
            ..default()
        },
        Visibility::Hidden,
    ));
}

#[derive(Component, Default)]
struct FrameTimes {
    last_frame: Option<Instant>,
    frames: VecDeque<f64>,
    elapsed: f64,
    since_refresh: f64,
    stutters: u64,
    sorted: Vec<f64>,
}

impl FrameTimes {
    fn record(&mut self, seconds: f64) {
        if seconds <= 0.0 {
            return;
        }

        if seconds >= STUTTER_SECONDS
            && !self.frames.is_empty()
            && seconds >= 2.0 * self.elapsed / self.frames.len() as f64
        {
            self.stutters += 1;
        }

        self.frames.push_back(seconds);
        self.elapsed += seconds;
        while let Some(&oldest) = self.frames.front()
            && self.elapsed - oldest >= WINDOW_SECONDS
        {
            self.frames.pop_front();
            self.elapsed -= oldest;
        }
        self.since_refresh += seconds;
    }

    fn rates(&mut self) -> (f64, f64) {
        let count = self.frames.len();
        let slow_count = count.div_ceil(100);
        self.sorted.clear();
        self.sorted.extend(self.frames.iter().copied());
        self.sorted.sort_unstable_by(f64::total_cmp);
        let slow_seconds: f64 = self.sorted.iter().rev().take(slow_count).sum();
        (
            count as f64 / self.elapsed,
            slow_count as f64 / slow_seconds,
        )
    }
}

fn update_overlay(
    display: Res<FpsDisplay>,
    pause: Res<State<PauseState>>,
    overlay: Single<(&mut Text, &mut Visibility, &mut FrameTimes), With<FpsOverlay>>,
) {
    let (mut text, mut visibility, mut times) = overlay.into_inner();
    visibility.set_if_neq(if display.0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });

    if *pause.get() == PauseState::Paused {
        if times.last_frame.take().is_some() {
            times.frames.clear();
            times.elapsed = 0.0;
            times.since_refresh = 0.0;
        }
        return;
    }

    // Debug scripts advance Bevy's clocks by a fixed duration per frame.
    let now = Instant::now();
    if let Some(previous) = times.last_frame.replace(now) {
        times.record(now.duration_since(previous).as_secs_f64());
    }
    if display.0 && times.since_refresh >= REFRESH_SECONDS {
        times.since_refresh = 0.0;
        let (fps, low) = times.rates();
        text.0 = format!("FPS {fps:.0}  1% low {low:.0}  Stutters {}", times.stutters);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_frames_and_stutters_use_separate_rules() {
        let mut times = FrameTimes::default();
        for _ in 0..100 {
            times.record(0.01);
        }
        times.record(0.04);
        assert_eq!(times.stutters, 0);
        times.record(0.06);
        assert_eq!(times.stutters, 1);
        let (fps, low) = times.rates();
        assert!((fps - 102.0 / 1.1).abs() < 0.001);
        assert!((low - 20.0).abs() < 0.001);

        for _ in 0..40 {
            times.record(0.1);
        }
        let (fps, low) = times.rates();
        assert!((fps - 10.0).abs() < 0.001);
        assert!((low - 10.0).abs() < 0.001);
    }
}
