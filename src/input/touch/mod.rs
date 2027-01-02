//! Touchscreen controls: a floating joystick, jump, crouch, use, throw, scan and menu buttons, and dragging anywhere else to look.
//! A finger keeps the role of the spot where it landed, wherever it moves afterwards.

use bevy::{input::touch::Touch, prelude::*, window::PrimaryWindow};

use crate::{
    core::session::game_start,
    input::{GatherInput, PlayerInput, gather_input},
    interaction::Focus,
    ui::pause::PauseState,
};

mod controls;

use controls::{show_controls, spawn_controls, update_controls};

// All sizes are in logical pixels.
const STICK_RADIUS: f32 = 70.0;
/// Pushing the finger this far forward, well past the joystick's edge, sprints.
const SPRINT_DISTANCE: f32 = STICK_RADIUS * 1.5;
/// The joystick appears wherever a finger lands in this bottom-left fraction of the window.
const STICK_ZONE: Vec2 = Vec2::new(0.4, 0.6);
const JUMP_RADIUS: f32 = 50.0;
const CROUCH_RADIUS: f32 = 40.0;
const MENU_RADIUS: f32 = 35.0;
const USE_RADIUS: f32 = 35.0;
const THROW_RADIUS: f32 = 35.0;
const SCAN_RADIUS: f32 = 35.0;
/// Gap between the window edges and the idle controls.
const MARGIN: f32 = 50.0;
/// Radians per pixel of finger motion.
const LOOK_SENSITIVITY: f32 = 0.005;

pub struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.init_resource::<Focus>()
            .add_systems(start, spawn_controls)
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
    Use,
    Throw,
    Scan,
    Menu,
    Look,
}

fn role(touch: &Touch, window: Vec2) -> Role {
    let start = touch.start_position();
    if start.distance(jump_center(window)) <= JUMP_RADIUS {
        Role::Jump
    } else if start.distance(crouch_center(window)) <= CROUCH_RADIUS {
        Role::Crouch
    } else if start.distance(use_center(window)) <= USE_RADIUS {
        Role::Use
    } else if start.distance(throw_center(window)) <= THROW_RADIUS {
        Role::Throw
    } else if start.distance(scan_center(window)) <= SCAN_RADIUS {
        Role::Scan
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

/// Above the jump button, in the same column.
fn use_center(window: Vec2) -> Vec2 {
    let jump = jump_center(window);
    Vec2::new(jump.x, jump.y - JUMP_RADIUS - MARGIN / 2.0 - USE_RADIUS)
}

/// Above the use button, in the same column.
fn throw_center(window: Vec2) -> Vec2 {
    let used = use_center(window);
    Vec2::new(used.x, used.y - USE_RADIUS - MARGIN / 2.0 - THROW_RADIUS)
}

/// Above the crouch button, on the same row as the use button.
fn scan_center(window: Vec2) -> Vec2 {
    Vec2::new(crouch_center(window).x, use_center(window).y)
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

    input.interact |= touches
        .iter_just_pressed()
        .any(|touch| role(touch, window) == Role::Use);

    input.throw |= touches
        .iter_just_pressed()
        .any(|touch| role(touch, window) == Role::Throw);

    input.using |= touches.iter().any(|touch| role(touch, window) == Role::Use);

    input.scan |= touches
        .iter_just_pressed()
        .any(|touch| role(touch, window) == Role::Scan);

    if touches
        .iter_just_pressed()
        .any(|touch| role(touch, window) == Role::Menu)
    {
        pause.set(PauseState::Paused);
    }
}

#[cfg(test)]
mod tests;
