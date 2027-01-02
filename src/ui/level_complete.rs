//! The "Level completed" screen: shown once the player's cab has left, with a Next button.

use bevy::{
    input_focus::{FocusCause, InputFocus},
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::Activate,
};

use crate::{
    core::session::GamePhase,
    objective::LevelExited,
    ui::{
        main_menu::NewWorld,
        pause::{BUTTON_FOCUSED, focus_hovered_button, menu_button},
    },
};

pub struct LevelCompletePlugin;

impl Plugin for LevelCompletePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GamePhase::Completed), spawn)
            .add_systems(OnExit(GamePhase::Completed), clear_focus)
            .add_systems(
                Update,
                (
                    complete_level.run_if(in_state(GamePhase::Playing)),
                    press_next.run_if(in_state(GamePhase::Completed)),
                ),
            );
    }
}

#[derive(Component)]
struct NextButton;

/// The framed box that will list the level's statistics, one row per figure.
#[derive(Component)]
struct StatisticsPanel;

fn complete_level(mut exited: MessageReader<LevelExited>, mut next: ResMut<NextState<GamePhase>>) {
    if exited.read().count() > 0 {
        next.set(GamePhase::Completed);
    }
}

fn spawn(mut commands: Commands, mut focus: ResMut<InputFocus>) {
    // The gameplay cameras are gone by now, so the screen brings its own.
    commands.spawn((
        Name::new("Level completed camera"),
        Camera2d,
        IsDefaultUiCamera,
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb(0.035, 0.045, 0.075)),
            ..default()
        },
        DespawnOnExit(GamePhase::Completed),
    ));

    let root = commands
        .spawn((
            Name::new("Level completed"),
            DespawnOnExit(GamePhase::Completed),
            Node {
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(20),
                ..default()
            },
            BackgroundColor(Color::srgb(0.035, 0.045, 0.075)),
            children![(Text::new("Level completed"), TextFont::from_font_size(54.0))],
        ))
        .id();

    // shortcut: no statistics are collected yet, so the panel holds a placeholder line;
    // add one row per figure here once the game records them.
    commands.spawn((
        ChildOf(root),
        StatisticsPanel,
        Node {
            width: px(420),
            min_height: px(160),
            flex_direction: FlexDirection::Column,
            row_gap: px(10),
            padding: UiRect::all(px(16)),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(8)),
            ..default()
        },
        BorderColor::all(Color::srgb(0.25, 0.3, 0.42)),
        BackgroundColor(Color::srgb(0.07, 0.09, 0.14)),
        children![
            (Text::new("Statistics"), TextFont::from_font_size(24.0)),
            (
                Text::new("Statistics will appear here"),
                TextColor(Color::srgb(0.5, 0.55, 0.65)),
            ),
        ],
    ));

    let next = commands
        .spawn((
            ChildOf(root),
            NextButton,
            Hovered::default(),
            menu_button("Next"),
        ))
        .observe(focus_hovered_button)
        .observe(start_next)
        .id();
    // The only button is always the focused one.
    commands
        .entity(next)
        .insert(BackgroundColor(BUTTON_FOCUSED));
    focus.set(next, FocusCause::Navigated);
}

fn clear_focus(mut focus: ResMut<InputFocus>) {
    focus.clear();
}

/// The `Button` widget handles clicks, Enter and Space; the gamepad is handled here.
fn press_next(
    mut commands: Commands,
    gamepads: Query<&Gamepad>,
    next: Single<Entity, With<NextButton>>,
) {
    if gamepads
        .iter()
        .any(|gamepad| gamepad.any_just_pressed([GamepadButton::South, GamepadButton::West]))
    {
        commands.trigger(Activate { entity: *next });
    }
}

fn start_next(_: On<Activate>, mut world: NewWorld) {
    world.start_random();
}

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;

    use super::*;
    use crate::{
        ui::main_menu::{MainMenuPlugin, use_temp_history},
        world::WorldConfig,
    };

    fn app() -> (App, std::path::PathBuf) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .init_resource::<InputFocus>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<LevelExited>()
            .insert_state(GamePhase::Playing)
            .add_plugins((MainMenuPlugin { mode: None }, LevelCompletePlugin));
        let history = use_temp_history(&mut app);
        app.update();
        (app, history)
    }

    fn phase(app: &App) -> GamePhase {
        *app.world().resource::<State<GamePhase>>().get()
    }

    fn texts(app: &mut App) -> Vec<String> {
        let world = app.world_mut();
        world
            .query::<&Text>()
            .iter(world)
            .map(|text| text.0.clone())
            .collect()
    }

    #[test]
    fn exiting_the_level_shows_the_screen_and_next_starts_a_new_city() {
        let (mut app, history) = app();
        assert!(texts(&mut app).is_empty());

        app.world_mut().write_message(LevelExited);
        app.update();
        app.update();
        assert_eq!(phase(&app), GamePhase::Completed);
        let shown = texts(&mut app);
        for expected in [
            "Level completed",
            "Statistics",
            "Statistics will appear here",
            "Next",
        ] {
            assert!(shown.iter().any(|text| text == expected), "{expected}");
        }
        let world = app.world_mut();
        let next = world
            .query_filtered::<Entity, With<NextButton>>()
            .single(world)
            .unwrap();
        assert_eq!(world.resource::<InputFocus>().get(), Some(next));
        assert!(!world.contains_resource::<WorldConfig>());

        world.trigger(Activate { entity: next });
        app.update();
        app.update();
        assert_eq!(phase(&app), GamePhase::Loading);
        assert!(app.world().contains_resource::<WorldConfig>());
        assert!(texts(&mut app).is_empty());
        std::fs::remove_file(history).unwrap();
    }

    #[test]
    fn a_gamepad_press_activates_next() {
        let (mut app, history) = app();
        app.world_mut().write_message(LevelExited);
        app.update();
        app.update();
        let mut gamepad = Gamepad::default();
        gamepad.digital_mut().press(GamepadButton::South);
        app.world_mut().spawn(gamepad);
        app.update();
        app.update();
        assert_eq!(phase(&app), GamePhase::Loading);
        std::fs::remove_file(history).unwrap();
    }
}
