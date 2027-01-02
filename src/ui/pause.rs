//! Pausing and the pause menu. Other modules react to [`PauseState`].

use bevy::{
    input_focus::{FocusCause, InputFocus},
    prelude::*,
    ui_widgets::{Activate, Button},
    window::WindowFocused,
};

use crate::{
    core::session::{GamePhase, game_is_playing},
    debug::Script,
    player::Stats,
};

use super::{
    fps::{FpsDisplay, toggle_fps},
    main_menu::return_to_main_menu,
};

const BACKDROP: Color = Color::srgba(0.0, 0.0, 0.0, 0.6);
const MUTED: Color = Color::srgb(0.65, 0.68, 0.75);
pub(crate) const BUTTON: Color = Color::srgb(0.15, 0.16, 0.2);
pub(crate) const BUTTON_FOCUSED: Color = Color::srgb(0.2, 0.4, 0.75);

pub struct PausePlugin;

impl Plugin for PausePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<PauseState>()
            .init_resource::<FpsDisplay>()
            .init_resource::<Stats>()
            .add_systems(OnEnter(PauseState::Paused), (pause_time, spawn_menu))
            .add_systems(OnExit(PauseState::Paused), (unpause_time, clear_focus))
            .add_systems(
                Update,
                (
                    toggle_pause,
                    // A debug run must not depend on who has the focus.
                    pause_on_focus_loss.run_if(not(resource_exists::<Script>)),
                    (navigate_menu, highlight_focused_button)
                        .chain()
                        .run_if(in_state(PauseState::Paused)),
                )
                    .run_if(game_is_playing),
            );
    }
}

#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PauseState {
    #[default]
    Running,
    Paused,
}

/// What a menu button does. Buttons appear in the order of `ALL`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MenuAction {
    Resume,
    ToggleFps,
    MainMenu,
    Quit,
}

impl MenuAction {
    const ALL: [Self; 4] = [Self::Resume, Self::ToggleFps, Self::MainMenu, Self::Quit];
}

fn toggle_pause(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    state: Res<State<PauseState>>,
    mut next: ResMut<NextState<PauseState>>,
) {
    if keys.just_pressed(KeyCode::Escape)
        || gamepads
            .iter()
            .any(|gamepad| gamepad.just_pressed(GamepadButton::Start))
    {
        next.set(match state.get() {
            PauseState::Running => PauseState::Paused,
            PauseState::Paused => PauseState::Running,
        });
    }
}

/// Alt-tabbing away must not leave the game running or the cursor captured.
fn pause_on_focus_loss(
    mut events: MessageReader<WindowFocused>,
    mut next: ResMut<NextState<PauseState>>,
) {
    if events.read().any(|event| !event.focused) {
        next.set(PauseState::Paused);
    }
}

fn pause_time(mut time: ResMut<Time<Virtual>>) {
    time.pause();
}

fn unpause_time(mut time: ResMut<Time<Virtual>>) {
    time.unpause();
}

fn clear_focus(mut focus: ResMut<InputFocus>) {
    focus.clear();
}

fn spawn_menu(
    mut commands: Commands,
    mut focus: ResMut<InputFocus>,
    fps: Res<FpsDisplay>,
    stats: Res<Stats>,
    phase: Option<Res<State<GamePhase>>>,
) {
    let menu = commands
        .spawn((
            Name::new("Pause menu"),
            DespawnOnExit(PauseState::Paused),
            GlobalZIndex(100),
            BackgroundColor(BACKDROP),
            Node {
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(16),
                ..default()
            },
            children![(
                Text::new("Paused"),
                TextFont {
                    font_size: FontSize::Px(48.0),
                    ..default()
                },
            )],
        ))
        .id();

    commands.spawn((ChildOf(menu), stats_panel(*stats)));

    for action in MenuAction::ALL
        .into_iter()
        .filter(|action| *action != MenuAction::MainMenu || phase.is_some())
    {
        let label = match action {
            MenuAction::Resume => "Resume",
            MenuAction::ToggleFps => fps.label(),
            MenuAction::MainMenu => "Main Menu",
            MenuAction::Quit => "Quit",
        };
        let mut button = commands.spawn((action, ChildOf(menu), menu_button(label)));
        button.observe(focus_hovered_button);
        match action {
            MenuAction::Resume => {
                button.observe(resume);
                focus.set(button.id(), FocusCause::Navigated);
            }
            MenuAction::ToggleFps => {
                button.observe(toggle_fps);
            }
            MenuAction::MainMenu => {
                button.observe(return_to_main_menu);
            }
            MenuAction::Quit => {
                button.observe(quit);
            }
        }
    }
}

/// One row per stat: its name, its value and what it does.
fn stats_panel(stats: Stats) -> impl Bundle {
    let row = |name: &str, value: u8, effect: &str| {
        let cell = |text: String, width: f32, color: Color| {
            (
                Text::new(text),
                TextFont::from_font_size(18.0),
                TextColor(color),
                Node {
                    width: px(width),
                    ..default()
                },
            )
        };
        (
            Node {
                column_gap: px(12),
                ..default()
            },
            children![
                cell(name.to_string(), 100.0, Color::WHITE),
                cell(format!("{value} / {}", Stats::MAX), 80.0, Color::WHITE),
                cell(effect.to_string(), 340.0, MUTED),
            ],
        )
    };
    (
        Name::new("Stats"),
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(6),
            padding: UiRect::axes(px(20), px(14)),
            border_radius: BorderRadius::all(px(8)),
            ..default()
        },
        BackgroundColor(BACKDROP),
        children![
            row("Agility", stats.agility, "Jump height and edge reach"),
            row("Strength", stats.strength, "Throwing force"),
            row("Speed", stats.speed, "Sprinting and crouching speed"),
        ],
    )
}

/// A menu button: the `Button` widget, the shared look and a label.
pub(crate) fn menu_button(label: &str) -> impl Bundle {
    (
        Button,
        BackgroundColor(BUTTON),
        Node {
            width: px(240),
            height: px(56),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: BorderRadius::all(px(8)),
            ..default()
        },
        children![Text::new(label.to_string())],
    )
}

fn resume(_: On<Activate>, mut next: ResMut<NextState<PauseState>>) {
    next.set(PauseState::Running);
}

pub(super) fn quit(_: On<Activate>, mut exit: MessageWriter<AppExit>) {
    exit.write(AppExit::Success);
}

/// Mouse, keyboard and gamepad share one highlight: the focused button.
pub(super) fn focus_hovered_button(over: On<PointerOver>, mut focus: ResMut<InputFocus>) {
    focus.set(over.observer(), FocusCause::Navigated);
}

/// Arrows or D-pad move the focus. Gamepad South activates it; the `Button` widget itself
/// handles clicks, Enter and Space.
fn navigate_menu(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    buttons: Query<(&MenuAction, Entity)>,
    mut focus: ResMut<InputFocus>,
) {
    let gamepad_pressed = |button| gamepads.iter().any(|gamepad| gamepad.just_pressed(button));
    let down = keys.just_pressed(KeyCode::ArrowDown) || gamepad_pressed(GamepadButton::DPadDown);
    let up = keys.just_pressed(KeyCode::ArrowUp) || gamepad_pressed(GamepadButton::DPadUp);

    let mut buttons: Vec<_> = buttons.iter().collect();
    buttons.sort();
    let focused = buttons
        .iter()
        .position(|(_, entity)| focus.get() == Some(*entity));

    if down != up {
        let count = buttons.len();
        let target = match focused {
            Some(index) if down => (index + 1) % count,
            Some(index) => (index + count - 1) % count,
            // A click on the backdrop clears the focus.
            None => 0,
        };
        focus.set(buttons[target].1, FocusCause::Navigated);
    } else if let Some(index) = focused
        && gamepad_pressed(GamepadButton::South)
    {
        commands.trigger(Activate {
            entity: buttons[index].1,
        });
    }
}

fn highlight_focused_button(
    focus: Res<InputFocus>,
    mut buttons: Query<(Entity, &mut BackgroundColor), With<MenuAction>>,
) {
    for (entity, mut color) in &mut buttons {
        color.set_if_neq(BackgroundColor(if focus.get() == Some(entity) {
            BUTTON_FOCUSED
        } else {
            BUTTON
        }));
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        input::mouse::AccumulatedMouseMotion,
        state::app::StatesPlugin,
        window::{CursorGrabMode, CursorOptions},
    };

    use super::*;
    use crate::input::{InputPlugin, PlayerInput};

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, PausePlugin, InputPlugin))
            .init_state::<crate::player::LifeState>()
            .add_message::<WindowFocused>()
            .init_resource::<InputFocus>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<AccumulatedMouseMotion>();
        app.world_mut().spawn(CursorOptions::default());
        app.world_mut().spawn(Gamepad::default());
        app.update();
        app
    }

    /// Runs the frame that sees the press, then the frame in which the state has changed.
    fn press_key(app: &mut App, key: KeyCode) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(key);
        keys.clear();
        app.update();
    }

    fn press_gamepad(app: &mut App, button: GamepadButton) {
        let mut gamepads = app.world_mut().query::<&mut Gamepad>();
        let mut gamepad = gamepads.single_mut(app.world_mut()).unwrap();
        gamepad.digital_mut().press(button);
        app.update();
        let mut gamepad = gamepads.single_mut(app.world_mut()).unwrap();
        gamepad.digital_mut().release(button);
        gamepad.digital_mut().clear();
        app.update();
    }

    #[track_caller]
    fn assert_paused(app: &mut App, paused: bool) {
        let cursor = app
            .world_mut()
            .query::<&CursorOptions>()
            .single(app.world())
            .unwrap();
        assert_eq!(cursor.visible, paused);
        assert_eq!(cursor.grab_mode == CursorGrabMode::None, paused);
        assert_eq!(app.world().resource::<Time<Virtual>>().is_paused(), paused);
        let buttons = app
            .world_mut()
            .query::<&MenuAction>()
            .iter(app.world())
            .count();
        let has_phase = app.world().contains_resource::<State<GamePhase>>();
        assert_eq!(
            buttons,
            if paused {
                MenuAction::ALL.len() - usize::from(!has_phase)
            } else {
                0
            }
        );
    }

    #[test]
    fn escape_and_start_toggle_pause() {
        let mut app = app();
        assert_paused(&mut app, false);
        press_key(&mut app, KeyCode::Escape);
        assert_paused(&mut app, true);
        press_gamepad(&mut app, GamepadButton::Start);
        assert_paused(&mut app, false);
        press_gamepad(&mut app, GamepadButton::Start);
        assert_paused(&mut app, true);
        press_key(&mut app, KeyCode::Escape);
        assert_paused(&mut app, false);
    }

    #[test]
    fn shows_the_stats() {
        let mut app = app();
        app.insert_resource(Stats {
            agility: 3,
            strength: 7,
            speed: 9,
        });
        press_key(&mut app, KeyCode::Escape);
        let mut texts = app.world_mut().query::<&Text>();
        let texts: Vec<_> = texts.iter(app.world()).map(|text| text.0.clone()).collect();
        for shown in ["Agility", "3 / 10", "Strength", "7 / 10", "Speed", "9 / 10"] {
            assert!(texts.iter().any(|text| text == shown), "{shown}: {texts:?}");
        }
    }

    #[test]
    fn losing_window_focus_pauses() {
        let mut app = app();
        app.world_mut().write_message(WindowFocused {
            window: Entity::PLACEHOLDER,
            focused: false,
        });
        app.update();
        app.update();
        assert_paused(&mut app, true);
    }

    #[test]
    fn gamepad_resumes_without_jumping() {
        let mut app = app();
        press_key(&mut app, KeyCode::Escape);
        press_gamepad(&mut app, GamepadButton::South);
        assert_paused(&mut app, false);
        assert!(!app.world().resource::<PlayerInput>().jump);
    }

    #[test]
    fn gamepad_navigates_to_quit() {
        let mut app = app();
        press_key(&mut app, KeyCode::Escape);
        press_gamepad(&mut app, GamepadButton::DPadDown);
        press_gamepad(&mut app, GamepadButton::South);
        assert_eq!(
            app.world().resource::<FpsDisplay>().label(),
            "FPS counter: Off"
        );
        assert_paused(&mut app, true);
        press_gamepad(&mut app, GamepadButton::DPadDown);
        press_gamepad(&mut app, GamepadButton::South);
        assert_eq!(app.should_exit(), Some(AppExit::Success));
    }

    #[test]
    fn gameplay_input_stops_while_paused() {
        let mut app = app();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::splat(10.0);
        app.update();
        let input = app.world().resource::<PlayerInput>();
        assert!(input.movement.y > 0.0 && input.look != Vec2::ZERO);

        press_key(&mut app, KeyCode::Escape);
        let input = app.world().resource::<PlayerInput>();
        assert_eq!(input.movement, Vec2::ZERO);
        assert_eq!(input.look, Vec2::ZERO);
    }
}
