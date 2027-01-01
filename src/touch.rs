//! Touchscreen controls: a floating joystick, jump, crouch and menu buttons, and dragging anywhere else to look.
//! A finger keeps the role of the spot where it landed, wherever it moves afterwards.

use bevy::{input::touch::Touch, prelude::*, window::PrimaryWindow};

use crate::{
    input::{GatherInput, PlayerInput, gather_input},
    pause::PauseState,
    player::LifeState,
};

// All sizes are in logical pixels.
const STICK_RADIUS: f32 = 70.0;
const KNOB_RADIUS: f32 = 30.0;
/// Pushing the finger this far forward, well past the joystick's edge, sprints.
const SPRINT_DISTANCE: f32 = STICK_RADIUS * 1.5;
/// The joystick appears wherever a finger lands in this bottom-left fraction of the window.
const STICK_ZONE: Vec2 = Vec2::new(0.4, 0.6);
const JUMP_RADIUS: f32 = 50.0;
const CROUCH_RADIUS: f32 = 40.0;
const MENU_RADIUS: f32 = 35.0;
/// Gap between the window edges and the idle controls.
const MARGIN: f32 = 50.0;
/// Radians per pixel of finger motion.
const LOOK_SENSITIVITY: f32 = 0.005;

const IDLE_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.15);
const ACTIVE_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.45);

pub struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_controls)
            .add_systems(
                RunFixedMainLoop,
                gather_touch.in_set(GatherInput).after(gather_input),
            )
            .add_systems(Update, (show_controls, update_controls));
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Stick,
    Jump,
    Crouch,
    Menu,
    Look,
}

fn role(touch: &Touch, window: Vec2) -> Role {
    let start = touch.start_position();
    if start.distance(jump_center(window)) <= JUMP_RADIUS {
        Role::Jump
    } else if start.distance(crouch_center(window)) <= CROUCH_RADIUS {
        Role::Crouch
    } else if start.distance(menu_center(window)) <= MENU_RADIUS {
        Role::Menu
    } else if start.x < window.x * STICK_ZONE.x && start.y > window.y * (1.0 - STICK_ZONE.y) {
        Role::Stick
    } else {
        Role::Look
    }
}

fn jump_center(window: Vec2) -> Vec2 {
    window - Vec2::splat(MARGIN + JUMP_RADIUS)
}

/// Left of the jump button, on the same row.
fn crouch_center(window: Vec2) -> Vec2 {
    let jump = jump_center(window);
    Vec2::new(jump.x - JUMP_RADIUS - MARGIN / 2.0 - CROUCH_RADIUS, jump.y)
}

fn menu_center(window: Vec2) -> Vec2 {
    let inset = MARGIN + MENU_RADIUS;
    Vec2::new(window.x - inset, inset)
}

/// The finger on the joystick. If there are several, the lowest id wins, so it cannot flicker.
fn stick_touch(touches: &Touches, window: Vec2) -> Option<&Touch> {
    touches
        .iter()
        .filter(|touch| role(touch, window) == Role::Stick)
        .min_by_key(|touch| touch.id())
}

/// Knob offset from the joystick center, in window coordinates (Y is down).
fn knob_offset(touch: &Touch) -> Vec2 {
    touch.distance().clamp_length_max(STICK_RADIUS)
}

fn gather_touch(
    mut input: ResMut<PlayerInput>,
    touches: Res<Touches>,
    mut events: MessageReader<TouchInput>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut pause: ResMut<NextState<PauseState>>,
) {
    let window = window.size();

    if let Some(touch) = stick_touch(&touches, window) {
        let stick = knob_offset(touch) / STICK_RADIUS * Vec2::new(1.0, -1.0);
        input.movement = (input.movement + stick).clamp_length_max(1.0);
        input.sprint |= -touch.distance().y > SPRINT_DISTANCE;
    }

    // `Touch::delta` keeps its last value until the next touch event from any finger.
    if events.read().count() > 0 {
        let drag: Vec2 = touches
            .iter()
            .filter(|touch| role(touch, window) == Role::Look)
            .map(Touch::delta)
            .sum();
        input.look += drag * Vec2::new(1.0, -1.0) * LOOK_SENSITIVITY;
    }

    input.jump |= touches
        .iter_just_pressed()
        .any(|touch| role(touch, window) == Role::Jump);

    input.crouch |= touches
        .iter_just_pressed()
        .any(|touch| role(touch, window) == Role::Crouch);

    if touches
        .iter_just_pressed()
        .any(|touch| role(touch, window) == Role::Menu)
    {
        pause.set(PauseState::Paused);
    }
}

#[derive(Component)]
struct TouchControls;

#[derive(Component)]
struct StickBase;

#[derive(Component)]
struct StickKnob;

fn circle(radius: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        width: px(radius * 2.0),
        height: px(radius * 2.0),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        border_radius: BorderRadius::MAX,
        ..default()
    }
}

fn spawn_controls(mut commands: Commands) {
    commands.spawn((
        Name::new("Touch controls"),
        TouchControls,
        Visibility::Hidden,
        Node {
            width: percent(100),
            height: percent(100),
            ..default()
        },
        children![
            (
                StickBase,
                circle(STICK_RADIUS),
                BackgroundColor(IDLE_COLOR),
                children![(
                    StickKnob,
                    circle(KNOB_RADIUS),
                    BackgroundColor(ACTIVE_COLOR)
                )],
            ),
            (
                Role::Jump,
                Node {
                    right: px(MARGIN),
                    bottom: px(MARGIN),
                    ..circle(JUMP_RADIUS)
                },
                BackgroundColor(IDLE_COLOR),
                children![Text::new("Jump")],
            ),
            (
                Role::Crouch,
                Node {
                    right: px(MARGIN * 1.5 + JUMP_RADIUS * 2.0),
                    bottom: px(MARGIN + JUMP_RADIUS - CROUCH_RADIUS),
                    ..circle(CROUCH_RADIUS)
                },
                BackgroundColor(IDLE_COLOR),
                children![Text::new("Crouch")],
            ),
            (
                Node {
                    right: px(MARGIN),
                    top: px(MARGIN),
                    ..circle(MENU_RADIUS)
                },
                BackgroundColor(IDLE_COLOR),
                children![Text::new("Menu")],
            ),
        ],
    ));
}

/// Shown from the first touch on, so players without a touchscreen never see them.
fn show_controls(
    touches: Res<Touches>,
    pause: Res<State<PauseState>>,
    life: Res<State<LifeState>>,
    mut touched: Local<bool>,
    mut visibility: Single<&mut Visibility, With<TouchControls>>,
) {
    *touched |= touches.any_just_pressed();
    let playing = *pause.get() == PauseState::Running && *life.get() == LifeState::Alive;
    visibility.set_if_neq(if *touched && playing {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
}

fn update_controls(
    touches: Res<Touches>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut base: Single<&mut Node, (With<StickBase>, Without<StickKnob>)>,
    mut knob: Single<&mut Node, With<StickKnob>>,
    mut buttons: Query<(&Role, &mut BackgroundColor)>,
) {
    let window = window.size();
    let (center, offset) = match stick_touch(&touches, window) {
        Some(touch) => (touch.start_position(), knob_offset(touch)),
        None => {
            let inset = MARGIN + STICK_RADIUS;
            (Vec2::new(inset, window.y - inset), Vec2::ZERO)
        }
    };
    base.left = px(center.x - STICK_RADIUS);
    base.top = px(center.y - STICK_RADIUS);
    knob.left = px(STICK_RADIUS - KNOB_RADIUS + offset.x);
    knob.top = px(STICK_RADIUS - KNOB_RADIUS + offset.y);

    for (button, mut color) in &mut buttons {
        let held = touches.iter().any(|touch| role(touch, window) == *button);
        color.set_if_neq(BackgroundColor(if held {
            ACTIVE_COLOR
        } else {
            IDLE_COLOR
        }));
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::{
        input::{InputPlugin as DevicePlugin, touch::TouchPhase},
        input_focus::InputFocus,
        state::app::StatesPlugin,
        time::TimeUpdateStrategy,
        window::{CursorOptions, WindowFocused},
    };

    use super::*;
    use crate::{input::InputPlugin, pause::PausePlugin};

    const WINDOW: Vec2 = Vec2::new(1000.0, 500.0);
    const STICK: Vec2 = Vec2::new(150.0, 350.0);
    const LOOK: Vec2 = Vec2::new(600.0, 100.0);

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            DevicePlugin,
            PausePlugin,
            InputPlugin,
            TouchPlugin,
        ))
        // No fixed tick may run, however slow the machine: it would clear the latched presses.
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO))
        .add_message::<WindowFocused>()
        .init_resource::<InputFocus>()
        .init_state::<LifeState>();
        app.world_mut().spawn((
            Window {
                resolution: WINDOW.as_uvec2().into(),
                ..default()
            },
            CursorOptions::default(),
            PrimaryWindow,
        ));
        app.update();
        app.update();
        app
    }

    fn touch(app: &mut App, id: u64, phase: TouchPhase, position: Vec2) {
        app.world_mut().write_message(TouchInput {
            phase,
            position,
            window: Entity::PLACEHOLDER,
            force: None,
            id,
        });
    }

    fn input(app: &App) -> &PlayerInput {
        app.world().resource::<PlayerInput>()
    }

    #[test]
    fn stick_moves_and_releases() {
        let mut app = app();
        touch(&mut app, 1, TouchPhase::Started, STICK);
        app.update();
        assert_eq!(input(&app).movement, Vec2::ZERO);

        // Up on the screen is forward; half the radius is half speed.
        let half = Vec2::new(0.0, -STICK_RADIUS / 2.0);
        touch(&mut app, 1, TouchPhase::Moved, STICK + half);
        app.update();
        assert!(input(&app).movement.distance(Vec2::new(0.0, 0.5)) < 1e-5);

        // Far outside the joystick it still steers, at full speed.
        touch(&mut app, 1, TouchPhase::Moved, STICK + Vec2::X * 700.0);
        app.update();
        assert!(input(&app).movement.distance(Vec2::X) < 1e-5);
        assert_eq!(input(&app).look, Vec2::ZERO);

        touch(&mut app, 1, TouchPhase::Ended, STICK);
        app.update();
        assert_eq!(input(&app).movement, Vec2::ZERO);
    }

    #[test]
    fn pushing_the_stick_past_its_edge_sprints() {
        let mut app = app();
        touch(&mut app, 1, TouchPhase::Started, STICK);
        app.update();
        for (distance, sprints) in [(1.0, false), (1.6, true), (1.0, false)] {
            let position = STICK - Vec2::Y * STICK_RADIUS * distance;
            touch(&mut app, 1, TouchPhase::Moved, position);
            app.update();
            assert_eq!(input(&app).sprinting(), sprints, "{distance}");
        }
    }

    #[test]
    fn resting_finger_does_not_keep_turning() {
        let mut app = app();
        touch(&mut app, 1, TouchPhase::Started, LOOK);
        app.update();
        touch(&mut app, 1, TouchPhase::Moved, LOOK + Vec2::new(20.0, 10.0));
        app.update();
        let look = input(&app).look;
        assert!(look.distance(Vec2::new(20.0, -10.0) * LOOK_SENSITIVITY) < 1e-5);
        assert_eq!(input(&app).movement, Vec2::ZERO);

        app.update();
        assert_eq!(input(&app).look, Vec2::ZERO);
    }

    #[test]
    fn moves_looks_and_jumps_at_once() {
        let mut app = app();
        touch(&mut app, 1, TouchPhase::Started, STICK);
        touch(&mut app, 2, TouchPhase::Started, LOOK);
        app.update();
        touch(&mut app, 1, TouchPhase::Moved, STICK - Vec2::Y * 70.0);
        touch(&mut app, 2, TouchPhase::Moved, LOOK + Vec2::X * 10.0);
        touch(&mut app, 3, TouchPhase::Started, jump_center(WINDOW));
        app.update();
        let input = input(&app);
        assert!(input.movement.y > 0.99);
        assert!(input.look.x > 0.0);
        assert!(input.jump);
    }

    #[test]
    fn crouch_button_crouches() {
        let mut app = app();
        touch(&mut app, 1, TouchPhase::Started, crouch_center(WINDOW));
        app.update();
        assert!(input(&app).crouch);
        assert!(!input(&app).jump);
    }

    #[test]
    fn menu_button_pauses_once() {
        fn state(app: &App) -> PauseState {
            *app.world().resource::<State<PauseState>>().get()
        }

        let mut app = app();
        touch(&mut app, 1, TouchPhase::Started, menu_center(WINDOW));
        app.update();
        app.update();
        assert_eq!(state(&app), PauseState::Paused);
        let input = input(&app);
        assert_eq!((input.movement, input.look), (Vec2::ZERO, Vec2::ZERO));
        assert!(!input.jump);

        app.world_mut()
            .resource_mut::<NextState<PauseState>>()
            .set(PauseState::Running);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(state(&app), PauseState::Running);
    }

    #[test]
    fn controls_appear_on_first_touch_and_hide_while_paused() {
        fn visibility(app: &mut App) -> Visibility {
            let mut query = app
                .world_mut()
                .query_filtered::<&Visibility, With<TouchControls>>();
            *query.single(app.world()).unwrap()
        }

        let mut app = app();
        assert_eq!(visibility(&mut app), Visibility::Hidden);
        touch(&mut app, 1, TouchPhase::Started, STICK);
        app.update();
        assert_eq!(visibility(&mut app), Visibility::Inherited);

        app.world_mut()
            .resource_mut::<NextState<PauseState>>()
            .set(PauseState::Paused);
        app.update();
        assert_eq!(visibility(&mut app), Visibility::Hidden);
    }
}
