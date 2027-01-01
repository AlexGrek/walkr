//! The death screen: pixelated blood runs down from the top edge, then a Restart button appears.

use bevy::{
    input_focus::{FocusCause, InputFocus},
    prelude::*,
    time::Stopwatch,
    ui_widgets::Activate,
};
use rand::RngExt;

use crate::{
    player::LifeState,
    ui::pause::{BUTTON, BUTTON_FOCUSED, PauseState, menu_button},
};

const COLUMNS: usize = 48;
const ROWS: usize = 27;
/// Seconds until every column is full and the button shows.
const DURATION: f32 = 1.0;
const MAX_DELAY: f32 = 0.4;

pub struct DeathScreenPlugin;

impl Plugin for DeathScreenPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(LifeState::Dead), spawn_screen)
            .add_systems(
                Update,
                (animate_blood, focus_restart, activate_restart_from_gamepad)
                    .chain()
                    .run_if(in_state(LifeState::Dead)),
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

#[derive(Component)]
struct RestartButton;

fn spawn_screen(mut commands: Commands) {
    let root = commands
        .spawn((
            Name::new("Death screen"),
            DespawnOnExit(LifeState::Dead),
            GlobalZIndex(50),
            Blood::default(),
            Node {
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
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
            RestartButton,
            Visibility::Hidden,
            menu_button("Restart"),
        ))
        .observe(restart);
}

fn animate_blood(
    time: Res<Time>,
    mut blood: Single<&mut Blood>,
    mut drips: Query<(&Drip, &mut Node)>,
    mut button: Single<&mut Visibility, With<RestartButton>>,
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
        button.set_if_neq(Visibility::Inherited);
    }
}

/// The only thing to focus, unless the pause menu is open. Bevy starts with the window focused,
/// and the pause menu clears the focus when it closes.
fn focus_restart(
    button: Single<(Entity, &Visibility, &mut BackgroundColor), With<RestartButton>>,
    pause: Res<State<PauseState>>,
    mut focus: ResMut<InputFocus>,
) {
    let (entity, visibility, mut color) = button.into_inner();
    if *visibility == Visibility::Hidden {
        return;
    }
    if *pause.get() == PauseState::Running && focus.get() != Some(entity) {
        focus.set(entity, FocusCause::Navigated);
    }
    color.set_if_neq(BackgroundColor(if focus.get() == Some(entity) {
        BUTTON_FOCUSED
    } else {
        BUTTON
    }));
}

/// A (Cross) or X (Square). The `Button` widget itself handles clicks, Enter and Space.
fn activate_restart_from_gamepad(
    mut commands: Commands,
    gamepads: Query<&Gamepad>,
    button: Single<Entity, With<RestartButton>>,
    focus: Res<InputFocus>,
) {
    if focus.get() == Some(*button)
        && gamepads
            .iter()
            .any(|gamepad| gamepad.any_just_pressed([GamepadButton::South, GamepadButton::West]))
    {
        commands.trigger(Activate { entity: *button });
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

    fn button_visible(app: &mut App) -> bool {
        let mut query = app.world_mut().query::<(&RestartButton, &Visibility)>();
        *query.single(app.world()).unwrap().1 != Visibility::Hidden
    }

    #[test]
    fn blood_covers_the_screen_then_shows_the_button() {
        let mut app = app();
        die(&mut app);
        for _ in 0..3 {
            app.update();
        }
        let heights = body_heights(&mut app);
        assert_eq!(heights.len(), COLUMNS);
        assert!(heights.iter().any(|h| *h != percent(100)));
        assert!(!button_visible(&mut app));

        for _ in 0..10 {
            app.update();
        }
        assert!(body_heights(&mut app).iter().all(|h| *h == percent(100)));
        assert!(button_visible(&mut app));
    }

    #[test]
    fn restart_respawns_and_clears_the_screen() {
        let mut app = app();
        die(&mut app);
        for _ in 0..12 {
            app.update();
        }
        let button = app
            .world_mut()
            .query_filtered::<Entity, With<RestartButton>>()
            .single(app.world())
            .unwrap();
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
}
