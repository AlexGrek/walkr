//! Main-menu lifecycle and the transition from seed selection to city generation.

mod glitch;
mod history;
mod pages;

use bevy::{
    input_focus::InputFocus,
    prelude::*,
    text::{EditableText, TextEditChange},
    ui_widgets::Activate,
};

use crate::{
    core::{session::GamePhase, settings::Settings},
    player::LifeState,
    world::{MapPart, Mode, WorldConfig},
};

use super::{fps::FpsDisplay, pause::PauseState};
pub(crate) use glitch::MenuGlitchPlugin;
use history::SeedHistory;
use pages::{MenuPage, highlight_controls, navigate_page, render_page, spawn_shell};

pub(crate) struct MainMenuPlugin {
    pub mode: Option<Mode>,
}

impl Plugin for MainMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FpsDisplay>()
            .init_resource::<Settings>()
            .init_resource::<MenuPage>()
            .insert_resource(MenuMode(self.mode))
            .insert_resource(SeedHistory::load())
            .add_systems(OnEnter(GamePhase::Menu), spawn_shell)
            .add_systems(OnExit(GamePhase::Menu), clear_focus)
            .add_observer(start_world)
            .add_systems(
                Update,
                (
                    navigate_page,
                    submit_seed,
                    render_page.run_if(resource_changed::<MenuPage>),
                    highlight_controls,
                )
                    .chain()
                    .run_if(in_state(GamePhase::Menu)),
            );
    }
}

pub(crate) fn remember_seed(seed: u64) {
    SeedHistory::load().remember(seed);
}

pub(super) fn return_to_main_menu(
    _: On<Activate>,
    mut phase: ResMut<NextState<GamePhase>>,
    mut pause: ResMut<NextState<PauseState>>,
    mut life: ResMut<NextState<LifeState>>,
    mut focus: ResMut<InputFocus>,
    mut commands: Commands,
) {
    focus.clear();
    commands.remove_resource::<MapPart>();
    pause.set(PauseState::Running);
    life.set(LifeState::Alive);
    phase.set(GamePhase::Menu);
}

#[derive(Resource)]
struct MenuMode(Option<Mode>);

#[derive(Component, Clone, Copy)]
enum Action {
    Random,
    Entered,
    Recent(u64),
}

#[derive(Component)]
struct SeedText;

#[derive(Component)]
struct SeedError;

#[derive(Component)]
struct DifficultyButton;

#[derive(Component)]
struct FpsButton;

fn cycle_difficulty(
    activate: On<Activate>,
    mut settings: ResMut<Settings>,
    children: Query<&Children>,
    mut labels: Query<&mut Text>,
) -> Result {
    let label = children.get(activate.entity)?[0];
    let mut label = labels.get_mut(label)?;
    settings.difficulty = settings.difficulty.next();
    label.0 = settings.difficulty.label().into();
    Ok(())
}

fn submit_seed(
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<InputFocus>,
    page: Res<MenuPage>,
    seed: Option<Single<Entity, With<SeedText>>>,
    mut commands: Commands,
) {
    if *page == MenuPage::Seed
        && let Some(seed) = seed
        && focus.get() == Some(*seed)
        && keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter])
    {
        commands.trigger(StartWorld(Action::Entered));
    }
}

fn clear_focus(mut focus: ResMut<InputFocus>) {
    focus.clear();
}

fn clear_seed_error(_: On<TextEditChange>, mut error: Single<&mut Text, With<SeedError>>) {
    error.0.clear();
}

#[derive(Event)]
struct StartWorld(Action);

fn activate_button(
    activate: On<Activate>,
    actions: Query<&Action>,
    mut commands: Commands,
) -> Result {
    commands.trigger(StartWorld(*actions.get(activate.entity)?));
    Ok(())
}

fn start_world(
    start: On<StartWorld>,
    entry: Option<Single<&EditableText, With<SeedText>>>,
    error: Option<Single<&mut Text, With<SeedError>>>,
    mut history: ResMut<SeedHistory>,
    mode: Res<MenuMode>,
    mut next: ResMut<NextState<GamePhase>>,
    mut commands: Commands,
) {
    if matches!(*next, NextState::Pending(GamePhase::Loading)) {
        return;
    }
    let seed = match start.0 {
        Action::Random => rand::random(),
        Action::Recent(seed) => seed,
        Action::Entered => {
            let (Some(entry), Some(mut error)) = (entry, error) else {
                return;
            };
            match entry.value().into_iter().collect::<String>().parse() {
                Ok(seed) => seed,
                Err(_) => {
                    error.0 = format!("Enter a whole number from 0 to {}", u64::MAX);
                    return;
                }
            }
        }
    };
    begin_world(seed, &mut history, &mode, &mut next, &mut commands);
}

fn begin_world(
    seed: u64,
    history: &mut SeedHistory,
    mode: &MenuMode,
    next: &mut NextState<GamePhase>,
    commands: &mut Commands,
) {
    history.remember(seed);
    commands.insert_resource(WorldConfig {
        seed,
        mode: mode.0.unwrap_or_else(|| Mode::from_seed(seed)),
    });
    next.set(GamePhase::Loading);
}

/// Starts a city with a fresh random seed from outside the menu, as its random button does.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct NewWorld<'w, 's> {
    history: ResMut<'w, SeedHistory>,
    mode: Res<'w, MenuMode>,
    next: ResMut<'w, NextState<GamePhase>>,
    commands: Commands<'w, 's>,
}

impl NewWorld<'_, '_> {
    pub(crate) fn start_random(&mut self) {
        begin_world(
            rand::random(),
            &mut self.history,
            &self.mode,
            &mut self.next,
            &mut self.commands,
        );
    }
}

/// Points the menu's history at a temporary file, so tests do not touch the real one.
#[cfg(test)]
pub(crate) fn use_temp_history(app: &mut App) -> std::path::PathBuf {
    let path = history::test_history_path();
    app.insert_resource(SeedHistory::read(path.clone()));
    path
}

#[cfg(test)]
mod tests;
