//! Turns keyboard, mouse and gamepad state into one device-independent [`PlayerInput`].
//! Gameplay code reads only `PlayerInput`, never devices.

use bevy::{
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{CursorGrabMode, CursorOptions},
};

use crate::{debug::Script, pause::PauseState};

/// Radians per pixel of mouse motion.
const MOUSE_SENSITIVITY: f32 = 0.002;
/// Radians per second at full stick deflection.
const STICK_LOOK_SPEED: Vec2 = Vec2::new(3.5, 2.5);

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerInput>()
            .add_systems(
                OnEnter(PauseState::Running),
                // A debug run ignores the mouse, so it must leave the cursor to the user.
                capture_cursor.run_if(not(resource_exists::<Script>)),
            )
            .add_systems(OnEnter(PauseState::Paused), (release_cursor, clear_input))
            .configure_sets(
                RunFixedMainLoop,
                GatherInput
                    .run_if(in_state(PauseState::Running))
                    // Skips the frame of the switch: the press that resumed must not also jump.
                    .run_if(not(state_changed::<PauseState>))
                    .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
            )
            .add_systems(RunFixedMainLoop, gather_input.in_set(GatherInput))
            .add_systems(FixedLast, clear_pressed_actions);
    }
}

/// Systems that write [`PlayerInput`]. Order its per-frame readers after this set.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct GatherInput;

#[derive(Resource, Debug, Default)]
pub struct PlayerInput {
    /// X is right, Y is forward. Length is at most 1.
    pub movement: Vec2,
    /// Look rotation for this frame in radians. X is right, Y is up.
    pub look: Vec2,
    /// Stays set until a fixed tick has seen it, so presses between ticks are not lost.
    pub jump: bool,
}

fn capture_cursor(mut cursor: Single<&mut CursorOptions>) {
    cursor.visible = false;
    cursor.grab_mode = CursorGrabMode::Locked;
}

fn release_cursor(mut cursor: Single<&mut CursorOptions>) {
    cursor.visible = true;
    cursor.grab_mode = CursorGrabMode::None;
}

fn clear_input(mut input: ResMut<PlayerInput>) {
    *input = PlayerInput::default();
}

/// Starts each frame's input afresh. Other sources run after it and add to the result.
pub fn gather_input(
    mut input: ResMut<PlayerInput>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    gamepads: Query<&Gamepad>,
    time: Res<Time>,
) {
    let axis =
        |positive, negative| f32::from(keys.pressed(positive)) - f32::from(keys.pressed(negative));
    let mut movement = Vec2::new(
        axis(KeyCode::KeyD, KeyCode::KeyA),
        axis(KeyCode::KeyW, KeyCode::KeyS),
    );
    // Mouse motion is already a per-frame delta, so it is not scaled by time.
    let mut look = mouse_motion.delta * Vec2::new(1.0, -1.0) * MOUSE_SENSITIVITY;
    let mut jump = keys.just_pressed(KeyCode::Space);

    for gamepad in &gamepads {
        movement += gamepad.left_stick();
        look += gamepad.right_stick() * STICK_LOOK_SPEED * time.delta_secs();
        jump |= gamepad.just_pressed(GamepadButton::South);
    }

    input.movement = movement.clamp_length_max(1.0);
    input.look = look;
    input.jump |= jump;
}

fn clear_pressed_actions(mut input: ResMut<PlayerInput>) {
    input.jump = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn world() -> World {
        let mut world = World::new();
        world.init_resource::<PlayerInput>();
        world.init_resource::<ButtonInput<KeyCode>>();
        world.init_resource::<AccumulatedMouseMotion>();
        world.init_resource::<Time>();
        world
    }

    #[test]
    fn keyboard_diagonal_is_not_faster() {
        let mut world = world();
        let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::KeyW);
        keys.press(KeyCode::KeyD);
        world.run_system_once(gather_input).unwrap();
        let movement = world.resource::<PlayerInput>().movement;
        assert!((movement.length() - 1.0).abs() < 1e-5);
        assert!(movement.x > 0.0 && movement.y > 0.0);
    }

    #[test]
    fn gamepad_moves_looks_and_jumps() {
        let mut world = world();
        let mut gamepad = Gamepad::default();
        gamepad.analog_mut().set(GamepadAxis::LeftStickY, 0.5);
        gamepad.analog_mut().set(GamepadAxis::RightStickX, 1.0);
        gamepad.digital_mut().press(GamepadButton::South);
        world.spawn(gamepad);
        world
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(100));
        world.run_system_once(gather_input).unwrap();
        let input = world.resource::<PlayerInput>();
        assert_eq!(input.movement, Vec2::new(0.0, 0.5));
        assert!((input.look.x - STICK_LOOK_SPEED.x * 0.1).abs() < 1e-5);
        assert!(input.jump);
    }

    #[test]
    fn mouse_right_and_down_looks_right_and_down() {
        let mut world = world();
        world.resource_mut::<AccumulatedMouseMotion>().delta = Vec2::new(10.0, 10.0);
        world.run_system_once(gather_input).unwrap();
        let look = world.resource::<PlayerInput>().look;
        assert!(look.x > 0.0 && look.y < 0.0);
    }
}
