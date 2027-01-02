use std::time::Duration;

use bevy::{
    input::{InputPlugin as DevicePlugin, touch::TouchPhase},
    input_focus::InputFocus,
    state::app::StatesPlugin,
    time::TimeUpdateStrategy,
    window::{CursorOptions, WindowFocused},
};

use super::{controls::TouchControls, *};
use crate::{input::InputPlugin, player::LifeState, ui::pause::PausePlugin};

const WINDOW: Vec2 = Vec2::new(1000.0, 500.0);
const STICK: Vec2 = Vec2::new(150.0, 350.0);
const LOOK: Vec2 = Vec2::new(600.0, 100.0);

#[derive(Resource, Default)]
struct Interacted(bool);

#[derive(Resource, Default)]
struct Scanned(bool);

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
    // `interact` is cleared in `Last`, so the tests read it in between.
    .init_resource::<Interacted>()
    .add_systems(
        Update,
        |input: Res<PlayerInput>, mut seen: ResMut<Interacted>| {
            seen.0 = input.interact;
        },
    )
    .init_resource::<Scanned>()
    .add_systems(
        Update,
        |input: Res<PlayerInput>, mut seen: ResMut<Scanned>| {
            seen.0 = input.scan;
        },
    )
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

#[test]
fn use_button_interacts_and_shows_only_with_focus() {
    fn use_visibility(app: &mut App) -> Visibility {
        let mut query = app.world_mut().query::<(&Role, &Visibility)>();
        *query
            .iter(app.world())
            .find_map(|(role, visibility)| (*role == Role::Use).then_some(visibility))
            .unwrap()
    }

    let mut app = app();
    touch(&mut app, 1, TouchPhase::Started, use_center(WINDOW));
    app.update();
    assert!(app.world().resource::<Interacted>().0);
    assert!(!input(&app).interact, "cleared at the end of the frame");
    assert!(!input(&app).jump);
    assert_eq!(use_visibility(&mut app), Visibility::Hidden);

    let entity = app.world_mut().spawn_empty().id();
    app.world_mut().resource_mut::<Focus>().0 = Some(entity);
    app.update();
    assert_eq!(use_visibility(&mut app), Visibility::Inherited);
}

#[test]
fn throw_button_throws_and_shows_only_while_carrying() {
    let mut app = app();
    touch(&mut app, 1, TouchPhase::Started, throw_center(WINDOW));
    app.update();
    assert!(input(&app).throw && !input(&app).jump);
    assert!(!app.world().resource::<Interacted>().0);
    app.world_mut().spawn(crate::player::Carry::default());
    app.update();
    let mut buttons = app.world_mut().query::<(&Role, &Visibility)>();
    for (role, visibility) in buttons.iter(app.world()) {
        let hidden = matches!(role, Role::Use | Role::Throw);
        assert_eq!(*visibility == Visibility::Hidden, hidden, "{role:?}");
    }
}

#[test]
fn scan_button_scans() {
    let mut app = app();
    touch(&mut app, 1, TouchPhase::Started, scan_center(WINDOW));
    app.update();
    assert!(app.world().resource::<Scanned>().0);
    assert!(!input(&app).scan, "cleared at the end of the frame");
    assert!(!app.world().resource::<Interacted>().0);
}

#[test]
fn holding_the_use_button_sets_using() {
    let mut app = app();
    touch(&mut app, 1, TouchPhase::Started, use_center(WINDOW));
    app.update();
    app.update();
    assert!(input(&app).using, "held, not just pressed");

    touch(&mut app, 1, TouchPhase::Ended, use_center(WINDOW));
    app.update();
    assert!(!input(&app).using);
}

#[test]
fn a_touch_makes_touch_the_device() {
    use crate::input::InputDevice;

    let mut app = app();
    assert_eq!(
        *app.world().resource::<InputDevice>(),
        InputDevice::Keyboard
    );
    touch(&mut app, 1, TouchPhase::Started, LOOK);
    app.update();
    assert_eq!(*app.world().resource::<InputDevice>(), InputDevice::Touch);
}
