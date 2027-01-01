//! Select a seed before the gameplay plugins build the city.

mod history;

use bevy::{
    input_focus::{AutoFocus, InputFocus},
    picking::hover::Hovered,
    prelude::*,
    text::{EditableText, EditableTextFilter, TextCursorStyle, TextEditChange},
    ui_widgets::{Activate, Button, TextInput},
};

use crate::{
    core::session::GamePhase,
    world::{Mode, WorldConfig},
};

use super::{
    fps::{FpsDisplay, toggle_fps},
    pause::{BUTTON, BUTTON_FOCUSED, menu_button},
};
use history::SeedHistory;

const MAX_SEED_DIGITS: usize = 20;

pub(crate) struct MainMenuPlugin {
    pub mode: Option<Mode>,
}

impl Plugin for MainMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FpsDisplay>()
            .insert_resource(MenuMode(self.mode))
            .insert_resource(SeedHistory::load())
            .add_systems(OnEnter(GamePhase::Menu), spawn)
            .add_systems(OnExit(GamePhase::Menu), clear_focus)
            .add_observer(start_world)
            .add_systems(
                Update,
                (submit_seed, highlight_buttons).run_if(in_state(GamePhase::Menu)),
            );
    }
}

pub(crate) fn remember_seed(seed: u64) {
    SeedHistory::load().remember(seed);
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
struct FpsButton;

fn spawn(mut commands: Commands, history: Res<SeedHistory>, fps: Res<FpsDisplay>) {
    commands.spawn((
        Name::new("Main menu camera"),
        Camera2d,
        IsDefaultUiCamera,
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb(0.035, 0.045, 0.075)),
            ..default()
        },
        DespawnOnExit(GamePhase::Menu),
    ));

    let panel = commands
        .spawn((
            Name::new("Main menu"),
            DespawnOnExit(GamePhase::Menu),
            Node {
                width: percent(100),
                height: percent(100),
                padding: UiRect::all(px(18)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .id();
    let content = commands
        .spawn((
            ChildOf(panel),
            Node {
                width: percent(100),
                max_width: px(560),
                flex_direction: FlexDirection::Column,
                row_gap: px(10),
                ..default()
            },
            children![
                (Text::new("walkr"), TextFont::from_font_size(54.0)),
                (Text::new("New world"), TextFont::from_font_size(24.0)),
                Text::new("World seed"),
            ],
        ))
        .id();

    let mut entry = EditableText::new("");
    entry.max_characters = Some(MAX_SEED_DIGITS);
    commands
        .spawn((
            ChildOf(content),
            SeedText,
            TextInput,
            AutoFocus,
            entry,
            EditableTextFilter::new(|character| character.is_ascii_digit()),
            TextCursorStyle::default(),
            TextLayout::no_wrap(),
            TextColor(Color::srgb(0.85, 0.9, 0.98)),
            BackgroundColor(Color::srgb(0.09, 0.11, 0.16)),
            Node {
                min_height: px(44),
                padding: UiRect::axes(px(14), px(11)),
                border_radius: BorderRadius::all(px(6)),
                ..default()
            },
        ))
        .observe(clear_seed_error);
    commands.spawn((
        ChildOf(content),
        SeedError,
        Text::default(),
        TextColor(Color::srgb(1.0, 0.65, 0.55)),
    ));

    let actions = commands.spawn((ChildOf(content), button_row())).id();
    spawn_button(&mut commands, actions, Action::Random, "Random world");
    spawn_button(&mut commands, actions, Action::Entered, "Start with seed");

    commands
        .spawn((
            ChildOf(content),
            FpsButton,
            Hovered::default(),
            menu_button(fps.label()),
        ))
        .observe(toggle_fps);

    if !history.seeds().is_empty() {
        commands.spawn((ChildOf(content), Text::new("Recent seeds")));
        let recent = commands.spawn((ChildOf(content), button_row())).id();
        for &seed in history.seeds() {
            spawn_button(
                &mut commands,
                recent,
                Action::Recent(seed),
                &seed.to_string(),
            );
        }
    }
}

fn button_row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        row_gap: px(8),
        column_gap: px(8),
        ..default()
    }
}

fn spawn_button(commands: &mut Commands, parent: Entity, action: Action, label: &str) {
    commands
        .spawn((
            ChildOf(parent),
            action,
            Hovered::default(),
            menu_button(label),
        ))
        .observe(activate_button);
}

fn highlight_buttons(mut buttons: Query<(&Hovered, &mut BackgroundColor), With<Button>>) {
    for (hovered, mut color) in &mut buttons {
        let background = if hovered.get() {
            BUTTON_FOCUSED
        } else {
            BUTTON
        };
        color.set_if_neq(BackgroundColor(background));
    }
}

fn submit_seed(
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<InputFocus>,
    seed: Single<Entity, With<SeedText>>,
    mut commands: Commands,
) {
    if focus.get() == Some(*seed) && keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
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
    entry: Single<&EditableText, With<SeedText>>,
    mut error: Single<&mut Text, With<SeedError>>,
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
        Action::Entered => match entry.value().into_iter().collect::<String>().parse() {
            Ok(seed) => seed,
            Err(_) => {
                error.0 = format!("Enter a whole number from 0 to {}", u64::MAX);
                return;
            }
        },
    };
    history.remember(seed);
    commands.insert_resource(WorldConfig {
        seed,
        mode: mode.0.unwrap_or_else(|| Mode::from_seed(seed)),
    });
    next.set(GamePhase::Loading);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        rendering::palette::{CityPalette, CityPalettePlugin},
        world::{WorldPlugin, map::HyperMap},
    };
    use bevy::state::app::StatesPlugin;

    #[test]
    fn invalid_seed_keeps_the_menu_open_and_a_recent_seed_starts_the_city() {
        let history_path = history::test_history_path();
        let mut history = SeedHistory::read(history_path.clone());
        history.remember(u64::MAX);

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<InputFocus>()
            .insert_state(GamePhase::Menu)
            .add_plugins((
                MainMenuPlugin {
                    mode: Some(Mode::Floating),
                },
                WorldPlugin,
                CityPalettePlugin,
            ))
            .insert_resource(history);
        app.update();

        let world = app.world_mut();
        assert!(!world.contains_resource::<HyperMap>());
        let mut fps_button = world.query_filtered::<Entity, With<FpsButton>>();
        let fps_button = fps_button.single(world).unwrap();
        assert_eq!(world.resource::<FpsDisplay>().label(), "FPS counter: On");
        world.trigger(Activate { entity: fps_button });
        assert_eq!(world.resource::<FpsDisplay>().label(), "FPS counter: Off");
        let mut buttons = world.query::<(Entity, &Action)>();
        let entered = buttons
            .iter(world)
            .find_map(|(entity, action)| matches!(action, Action::Entered).then_some(entity))
            .unwrap();
        let recent = buttons
            .iter(world)
            .find_map(|(entity, action)| {
                matches!(action, Action::Recent(u64::MAX)).then_some(entity)
            })
            .unwrap();
        world.trigger(Activate { entity: entered });
        app.update();

        let world = app.world_mut();
        assert_eq!(*world.resource::<State<GamePhase>>().get(), GamePhase::Menu);
        assert!(!world.contains_resource::<WorldConfig>());
        assert!(
            !world
                .query_filtered::<&Text, With<SeedError>>()
                .single(world)
                .unwrap()
                .0
                .is_empty()
        );
        world.trigger(Activate { entity: recent });
        app.update();
        assert_eq!(
            *app.world().resource::<State<GamePhase>>().get(),
            GamePhase::Loading
        );
        // The city builds on another thread.
        for _ in 0..600 {
            if *app.world().resource::<State<GamePhase>>().get() == GamePhase::Playing {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            app.update();
        }

        let world = app.world();
        assert_eq!(
            *world.resource::<State<GamePhase>>().get(),
            GamePhase::Playing
        );
        assert_eq!(world.resource::<WorldConfig>().seed, u64::MAX);
        assert_eq!(
            world.resource::<ClearColor>().0,
            CityPalette::from_seed(u64::MAX).sky()
        );
        assert!(world.contains_resource::<HyperMap>());
        assert!(world.get_entity(recent).is_err());
        std::fs::remove_file(history_path).unwrap();
    }
}
