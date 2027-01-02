//! Pixelated blood runs down from the top edge, then the death menu appears.

use bevy::{
    input_focus::{FocusCause, InputFocus},
    prelude::*,
    time::Stopwatch,
    ui_widgets::Activate,
};
use rand::RngExt;

use crate::{
    core::session::{GamePhase, game_is_playing},
    player::LifeState,
    ui::{
        main_menu::return_to_main_menu,
        pause::{BUTTON, BUTTON_FOCUSED, PauseState, focus_hovered_button, menu_button},
    },
};

const COLUMNS: usize = 48;
const ROWS: usize = 27;
/// Seconds until every column is full and the buttons appear.
const DURATION: f32 = 1.0;
const MAX_DELAY: f32 = 0.4;

pub struct DeathScreenPlugin;

impl Plugin for DeathScreenPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(LifeState::Dead), spawn_screen)
            .add_systems(
                Update,
                (
                    animate_blood,
                    navigate_buttons.run_if(in_state(PauseState::Running)),
                )
                    .chain()
                    .run_if(in_state(LifeState::Dead))
                    .run_if(game_is_playing),
            );
    }
}

/// Time since death, on the overlay root. Virtual time, so it stops while paused.
#[derive(Component, Default)]
struct Blood(Stopwatch);

/// A column part that follows the blood: the body, or the brighter one-cell tip below it.
#[derive(Component)]
struct Drip {
    delay: f32,
    tip: bool,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum DeathAction {
    Restart,
    MainMenu,
}

fn spawn_screen(mut commands: Commands, phase: Option<Res<State<GamePhase>>>) {
    let root = commands
        .spawn((
            Name::new("Death screen"),
            DespawnOnExit(LifeState::Dead),
            GlobalZIndex(50),
            Blood::default(),
            Node {
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(16),
                ..default()
            },
        ))
        .id();

    let mut rng = rand::rng();
    for i in 0..COLUMNS {
        let delay = rng.random_range(0.0..=MAX_DELAY);
        let shade = rng.random_range(0.35..0.6);
        let column = Node {
            position_type: PositionType::Absolute,
            left: percent(100.0 * i as f32 / COLUMNS as f32),
            top: px(0),
            // A little wider than a column, so that no seam shows between columns.
            width: percent(100.0 / COLUMNS as f32 + 0.2),
            height: percent(0),
            ..default()
        };
        commands.spawn((
            ChildOf(root),
            Drip { delay, tip: false },
            BackgroundColor(Color::srgb(shade, 0.0, 0.02)),
            column.clone(),
        ));
        commands.spawn((
            ChildOf(root),
            Drip { delay, tip: true },
            BackgroundColor(Color::srgb(shade + 0.3, 0.05, 0.05)),
            Node {
                height: percent(100.0 / ROWS as f32),
                ..column
            },
        ));
    }

    commands
        .spawn((
            ChildOf(root),
            DeathAction::Restart,
            Visibility::Hidden,
            menu_button("Restart"),
        ))
        .observe(focus_hovered_button)
        .observe(restart);
    if phase.is_some() {
        commands
            .spawn((
                ChildOf(root),
                DeathAction::MainMenu,
                Visibility::Hidden,
                menu_button("Main Menu"),
            ))
            .observe(focus_hovered_button)
            .observe(return_to_main_menu);
    }
}

fn animate_blood(
    time: Res<Time>,
    mut blood: Single<&mut Blood>,
    mut drips: Query<(&Drip, &mut Node)>,
    mut buttons: Query<&mut Visibility, With<DeathAction>>,
) {
    blood.0.tick(time.delta());
    let t = blood.0.elapsed_secs();
    for (drip, mut node) in &mut drips {
        let f = EaseFunction::QuadraticIn
            .sample_clamped(((t - drip.delay) / (DURATION - drip.delay)).clamp(0.0, 1.0));
        // Whole cells, rounded up: this is what makes the blood pixelated.
        let body = (f * ROWS as f32).ceil() / ROWS as f32 * 100.0;
        if drip.tip {
            node.top = percent(body);
        } else {
            node.height = percent(body);
        }
    }
    if t >= DURATION {
        for mut visibility in &mut buttons {
            visibility.set_if_neq(Visibility::Inherited);
        }
    }
}

/// Arrows or D-pad move focus. The widget handles clicks, Enter and Space.
fn navigate_buttons(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut buttons: Query<(Entity, &DeathAction, &Visibility, &mut BackgroundColor)>,
    mut focus: ResMut<InputFocus>,
) {
    let visible = |action| {
        buttons.iter().find_map(|(entity, button, visibility, _)| {
            (*button == action && *visibility != Visibility::Hidden).then_some(entity)
        })
    };
    let Some(restart) = visible(DeathAction::Restart) else {
        return;
    };
    let main_menu = visible(DeathAction::MainMenu);
    let current = focus
        .get()
        .filter(|entity| *entity == restart || Some(*entity) == main_menu);
    let gamepad_pressed = |button| gamepads.iter().any(|gamepad| gamepad.just_pressed(button));
    let up = keys.just_pressed(KeyCode::ArrowUp) || gamepad_pressed(GamepadButton::DPadUp);
    let down = keys.just_pressed(KeyCode::ArrowDown) || gamepad_pressed(GamepadButton::DPadDown);
    let selected = match current {
        Some(entity) if up == down => entity,
        Some(entity) if entity == restart => main_menu.unwrap_or(restart),
        _ => restart,
    };
    if focus.get() != Some(selected) {
        focus.set(selected, FocusCause::Navigated);
    }
    for (entity, _, _, mut color) in &mut buttons {
        color.set_if_neq(BackgroundColor(if selected == entity {
            BUTTON_FOCUSED
        } else {
            BUTTON
        }));
    }

    if up == down
        && gamepads
            .iter()
            .any(|gamepad| gamepad.any_just_pressed([GamepadButton::South, GamepadButton::West]))
    {
        commands.trigger(Activate { entity: selected });
    }
}

fn restart(_: On<Activate>, mut next: ResMut<NextState<LifeState>>) {
    next.set(LifeState::Respawning);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::{state::app::StatesPlugin, time::TimeUpdateStrategy};

    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, DeathScreenPlugin))
            .init_state::<LifeState>()
            .init_state::<PauseState>()
            .init_resource::<InputFocus>()
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                100,
            )));
        // Bevy starts with the window focused.
        let window = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(window, FocusCause::Navigated);
        app.update();
        app
    }

    fn die(app: &mut App) {
        app.world_mut()
            .resource_mut::<NextState<LifeState>>()
            .set(LifeState::Dead);
        app.update();
        app.update();
    }

    fn body_heights(app: &mut App) -> Vec<Val> {
        app.world_mut()
            .query::<(&Drip, &Node)>()
            .iter(app.world())
            .filter(|(drip, _)| !drip.tip)
            .map(|(_, node)| node.height)
            .collect()
    }

    fn button(app: &mut App, action: DeathAction) -> Entity {
        app.world_mut()
            .query::<(Entity, &DeathAction)>()
            .iter(app.world())
            .find_map(|(entity, button)| (*button == action).then_some(entity))
            .unwrap()
    }

    #[test]
    fn blood_covers_the_screen_then_shows_the_button() {
        let mut app = app();
        die(&mut app);
        let restart = button(&mut app, DeathAction::Restart);
        for _ in 0..3 {
            app.update();
        }
        let heights = body_heights(&mut app);
        assert_eq!(heights.len(), COLUMNS);
        assert!(heights.iter().any(|h| *h != percent(100)));
        assert_eq!(
            app.world().get::<Visibility>(restart),
            Some(&Visibility::Hidden)
        );

        for _ in 0..10 {
            app.update();
        }
        assert!(body_heights(&mut app).iter().all(|h| *h == percent(100)));
        assert_eq!(
            app.world().get::<Visibility>(restart),
            Some(&Visibility::Inherited)
        );
    }

    #[test]
    fn restart_respawns_and_clears_the_screen() {
        let mut app = app();
        die(&mut app);
        for _ in 0..12 {
            app.update();
        }
        let button = button(&mut app, DeathAction::Restart);
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(button));

        let mut gamepad = Gamepad::default();
        gamepad.digital_mut().press(GamepadButton::West);
        app.world_mut().spawn(gamepad);
        // The press triggers the button in one frame, and the state changes in the next.
        app.update();
        app.update();
        assert_eq!(
            *app.world().resource::<State<LifeState>>().get(),
            LifeState::Respawning
        );
        assert_eq!(
            app.world_mut().query::<&Drip>().iter(app.world()).count(),
            0
        );
    }

    #[test]
    fn gamepad_returns_to_main_menu_after_the_blood_animation() {
        let mut app = app();
        app.init_state::<GamePhase>();
        die(&mut app);

        let restart = button(&mut app, DeathAction::Restart);
        let main_menu = button(&mut app, DeathAction::MainMenu);
        assert_eq!(
            app.world().get::<Visibility>(main_menu),
            Some(&Visibility::Hidden)
        );
        for _ in 0..12 {
            app.update();
        }
        assert_eq!(
            app.world().get::<Visibility>(main_menu),
            Some(&Visibility::Inherited)
        );
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(restart));

        let mut gamepad = Gamepad::default();
        gamepad.digital_mut().press(GamepadButton::DPadDown);
        let gamepad = app.world_mut().spawn(gamepad).id();
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(main_menu));

        let mut input = app.world_mut().get_mut::<Gamepad>(gamepad).unwrap();
        input.digital_mut().clear();
        input.digital_mut().press(GamepadButton::South);
        app.update();
        app.update();
        assert_eq!(
            *app.world().resource::<State<GamePhase>>().get(),
            GamePhase::Menu
        );
        assert_eq!(
            *app.world().resource::<State<LifeState>>().get(),
            LifeState::Alive
        );
        assert!(app.world().get_entity(main_menu).is_err());
    }
}
