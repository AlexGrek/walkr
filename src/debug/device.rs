use bevy::{
    ecs::message::Message,
    input::{
        ButtonState,
        gamepad::GamepadConnectionEvent,
        keyboard::{Key, KeyboardFocusLost, KeyboardInput, NativeKey},
        mouse::MouseMotion,
        touch::TouchPhase,
    },
    prelude::*,
    window::{PrimaryWindow, WindowEvent},
};

/// Real devices must not disturb the script. A gamepad is ignored by never being connected.
pub(super) fn drop_real_input(world: &mut World) {
    fn drop_messages<M: Message>(world: &mut World) {
        world.resource_mut::<Messages<M>>().clear();
    }
    drop_messages::<KeyboardInput>(world);
    drop_messages::<KeyboardFocusLost>(world);
    drop_messages::<MouseMotion>(world);
    drop_messages::<TouchInput>(world);
    drop_messages::<GamepadConnectionEvent>(world);
    // Clicks and touches on the menu.
    drop_messages::<WindowEvent>(world);
}

pub(super) fn send_key(world: &mut World, key_code: KeyCode, state: ButtonState) {
    world.write_message(KeyboardInput {
        key_code,
        logical_key: Key::Unidentified(NativeKey::Unidentified),
        state,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
}

pub(super) fn send_touch(world: &mut World, point: Vec2, phase: TouchPhase) {
    let mut window = world.query_filtered::<(Entity, &Window), With<PrimaryWindow>>();
    let (entity, window) = window.single(world).unwrap();
    let touch = TouchInput {
        phase,
        position: point * window.size(),
        window: entity,
        force: None,
        id: 0,
    };
    world.write_message(touch);
    // Menu buttons get their touches from here.
    world.write_message(WindowEvent::from(touch));
}
