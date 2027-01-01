//! Turns keyboard, mouse and gamepad state into one device-independent [`PlayerInput`].
//! Gameplay code reads only `PlayerInput`, never devices.

pub mod touch;

use bevy::{
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{CursorGrabMode, CursorOptions},
};

use crate::{
    core::session::{GamePhase, game_is_playing},
    core::settings::{Settings, SprintMode},
    debug::Script,
    player::LifeState,
    ui::pause::PauseState,
};

/// Radians per pixel of mouse motion.
const MOUSE_SENSITIVITY: f32 = 0.002;
/// Radians per second at full stick deflection.
const STICK_LOOK_SPEED: Vec2 = Vec2::new(3.5, 2.5);

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerInput>()
            .init_resource::<Settings>()
            .add_systems(
                OnEnter(PauseState::Running),
                // A debug run ignores the mouse, so it must leave the cursor to the user.
                capture_cursor
                    .run_if(not(resource_exists::<Script>))
                    .run_if(game_is_playing)
                    .run_if(in_state(LifeState::Alive)),
            )
            .add_systems(
                OnEnter(LifeState::Alive),
                capture_cursor
                    .run_if(not(resource_exists::<Script>))
                    .run_if(game_is_playing),
            )
            .add_systems(
                OnEnter(GamePhase::Playing),
                capture_cursor.run_if(not(resource_exists::<Script>)),
            )
            .add_systems(OnEnter(PauseState::Paused), (release_cursor, clear_input))
            .add_systems(OnEnter(LifeState::Dead), (release_cursor, clear_input))
            .configure_sets(
                RunFixedMainLoop,
                GatherInput
                    .run_if(game_is_playing)
                    .run_if(in_state(PauseState::Running))
                    .run_if(in_state(LifeState::Alive))
                    // Skips the frame of a switch: the press that resumed must not also jump.
                    .run_if(not(state_changed::<PauseState>))
                    .run_if(not(state_changed::<LifeState>))
                    .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
            )
            .add_systems(RunFixedMainLoop, gather_input.in_set(GatherInput))
            .add_systems(FixedLast, clear_pressed_actions)
            .add_systems(Last, clear_interact);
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
    /// Toggles crouching. Latched like `jump`.
    pub crouch: bool,
    /// Held, like `movement`. Gameplay asks [`PlayerInput::sprinting`].
    pub sprint: bool,
    /// Use what the player is looking at. Read in `Update`, so it lives until the end of the frame
    /// (cleared in `Last`), not until a fixed tick like `jump`.
    pub interact: bool,
}

impl PlayerInput {
    /// Sprinting only works forwards.
    pub fn sprinting(&self) -> bool {
        self.sprint && self.movement.y > 0.0
    }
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
    settings: Res<Settings>,
    mut sprint_on: Local<bool>,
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
    let mut crouch = keys.just_pressed(KeyCode::KeyC);
    let mut interact = keys.just_pressed(KeyCode::KeyF);
    let hold_to_sprint = settings.sprint == SprintMode::Hold;
    let mut toggle_sprint = !hold_to_sprint && keys.just_pressed(KeyCode::ShiftLeft);

    for gamepad in &gamepads {
        movement += gamepad.left_stick();
        look += gamepad.right_stick() * STICK_LOOK_SPEED * time.delta_secs();
        jump |= gamepad.just_pressed(GamepadButton::South);
        // B toggles crouching, as in Dishonored.
        crouch |= gamepad.just_pressed(GamepadButton::East);
        interact |= gamepad.just_pressed(GamepadButton::West);
        // A stick is awkward to hold down, so its click always toggles.
        toggle_sprint |= gamepad.just_pressed(GamepadButton::LeftThumb);
    }

    input.movement = movement.clamp_length_max(1.0);
    input.look = look;
    // A toggled sprint also ends when the player stops or crouches.
    *sprint_on = (*sprint_on ^ toggle_sprint) && movement.y > 0.0 && !crouch;
    input.sprint = *sprint_on || (hold_to_sprint && keys.pressed(KeyCode::ShiftLeft));
    input.jump |= jump;
    input.crouch |= crouch;
    input.interact |= interact;
}

pub(crate) fn clear_interact(mut input: ResMut<PlayerInput>) {
    input.interact = false;
}

fn clear_pressed_actions(mut input: ResMut<PlayerInput>) {
    input.jump = false;
    input.crouch = false;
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
        world.init_resource::<Settings>();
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
    fn gamepad_moves_looks_jumps_and_crouches() {
        let mut world = world();
        let mut gamepad = Gamepad::default();
        gamepad.analog_mut().set(GamepadAxis::LeftStickY, 0.5);
        gamepad.analog_mut().set(GamepadAxis::RightStickX, 1.0);
        gamepad.digital_mut().press(GamepadButton::South);
        gamepad.digital_mut().press(GamepadButton::East);
        world.spawn(gamepad);
        world
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(100));
        world.run_system_once(gather_input).unwrap();
        let input = world.resource::<PlayerInput>();
        assert_eq!(input.movement, Vec2::new(0.0, 0.5));
        assert!((input.look.x - STICK_LOOK_SPEED.x * 0.1).abs() < 1e-5);
        assert!(input.jump);
        assert!(input.crouch);
    }

    #[test]
    fn stick_click_sprints_until_the_stick_is_released() {
        let mut world = world();
        let gather = world.register_system(gather_input);
        let mut gamepad = Gamepad::default();
        gamepad.analog_mut().set(GamepadAxis::LeftStickY, 1.0);
        gamepad.digital_mut().press(GamepadButton::LeftThumb);
        let gamepad = world.spawn(gamepad).id();
        let mut sprints_with = |stick: f32| {
            world.run_system(gather).unwrap();
            let sprinting = world.resource::<PlayerInput>().sprinting();
            let mut gamepad = world.get_mut::<Gamepad>(gamepad).unwrap();
            gamepad.digital_mut().reset_all();
            gamepad.analog_mut().set(GamepadAxis::LeftStickY, stick);
            sprinting
        };
        assert!(sprints_with(1.0));
        assert!(sprints_with(0.0));
        assert!(!sprints_with(1.0));
        assert!(!sprints_with(1.0));
    }

    /// Whether the player sprints in each frame with these keys held.
    fn sprints(mode: SprintMode, frames: &[&[KeyCode]]) -> Vec<bool> {
        let mut world = world();
        world.resource_mut::<Settings>().sprint = mode;
        let gather = world.register_system(gather_input);
        let frame = |held: &&[KeyCode]| {
            let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
            keys.clear();
            for key in [KeyCode::KeyW, KeyCode::ShiftLeft, KeyCode::KeyC] {
                if held.contains(&key) {
                    keys.press(key);
                } else {
                    keys.release(key);
                }
            }
            world.run_system(gather).unwrap();
            world.resource::<PlayerInput>().sprinting()
        };
        frames.iter().map(frame).collect()
    }

    #[test]
    fn sprint_key_holds_or_toggles() {
        use KeyCode::{KeyC, KeyW, ShiftLeft};
        let frames: [&[KeyCode]; 5] = [
            &[KeyW, ShiftLeft],
            &[KeyW, ShiftLeft],
            &[KeyW],
            &[KeyW, ShiftLeft],
            &[KeyW],
        ];
        let held = sprints(SprintMode::Hold, &frames);
        assert_eq!(held, [true, true, false, true, false]);
        let toggled = sprints(SprintMode::Toggle, &frames);
        assert_eq!(toggled, [true, true, true, false, false]);

        // Stopping or crouching ends a toggled sprint.
        for end in [&[][..], &[KeyW, KeyC]] {
            let toggled = sprints(SprintMode::Toggle, &[&[KeyW, ShiftLeft], end, &[KeyW]]);
            assert_eq!(toggled, [true, false, false]);
        }
    }

    #[test]
    fn f_and_west_interact() {
        let mut world = world();
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyF);
        world.run_system_once(gather_input).unwrap();
        assert!(world.resource::<PlayerInput>().interact);
        world.run_system_once(clear_interact).unwrap();
        assert!(!world.resource::<PlayerInput>().interact);

        world.resource_mut::<ButtonInput<KeyCode>>().clear();
        let mut gamepad = Gamepad::default();
        gamepad.digital_mut().press(GamepadButton::West);
        world.spawn(gamepad);
        world.run_system_once(gather_input).unwrap();
        assert!(world.resource::<PlayerInput>().interact);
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
