use bevy::{prelude::*, window::PrimaryWindow};

use crate::{
    core::session::GamePhase,
    interaction::Focus,
    player::{Carry, LifeState},
    ui::pause::PauseState,
};

use super::{
    CROUCH_RADIUS, JUMP_RADIUS, MARGIN, MENU_RADIUS, Role, SCAN_RADIUS, STICK_RADIUS, THROW_RADIUS,
    USE_RADIUS, knob_offset, role, stick_touch,
};

const KNOB_RADIUS: f32 = 30.0;
const IDLE_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.15);
const ACTIVE_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.45);

#[derive(Component)]
pub(super) struct TouchControls;

#[derive(Component)]
pub(super) struct StickBase;

#[derive(Component)]
pub(super) struct StickKnob;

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

pub(super) fn spawn_controls(mut commands: Commands) {
    commands.spawn((
        Name::new("Touch controls"),
        DespawnOnExit(GamePhase::Playing),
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
                Role::Use,
                Node {
                    right: px(MARGIN + JUMP_RADIUS - USE_RADIUS),
                    bottom: px(MARGIN * 1.5 + JUMP_RADIUS * 2.0),
                    ..circle(USE_RADIUS)
                },
                BackgroundColor(IDLE_COLOR),
                children![Text::new("Use")],
            ),
            (
                Role::Throw,
                Visibility::Hidden,
                Node {
                    right: px(MARGIN + JUMP_RADIUS - THROW_RADIUS),
                    bottom: px(MARGIN * 2.0 + JUMP_RADIUS * 2.0 + USE_RADIUS * 2.0),
                    ..circle(THROW_RADIUS)
                },
                BackgroundColor(IDLE_COLOR),
                children![Text::new("Throw")],
            ),
            (
                Role::Scan,
                Node {
                    right: px(MARGIN * 1.5 + JUMP_RADIUS * 2.0 + CROUCH_RADIUS - SCAN_RADIUS),
                    bottom: px(MARGIN * 1.5 + JUMP_RADIUS * 2.0 + USE_RADIUS - SCAN_RADIUS),
                    ..circle(SCAN_RADIUS)
                },
                BackgroundColor(IDLE_COLOR),
                children![Text::new("Scan")],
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
pub(super) fn show_controls(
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

pub(super) fn update_controls(
    touches: Res<Touches>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut base: Single<&mut Node, (With<StickBase>, Without<StickKnob>)>,
    mut knob: Single<&mut Node, With<StickKnob>>,
    mut buttons: Query<(&Role, &mut BackgroundColor, &mut Visibility), Without<TouchControls>>,
    focus: Res<Focus>,
    carry: Option<Single<&Carry>>,
) {
    let carrying = carry.is_some_and(|carry| carry.is_holding());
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

    for (button, mut color, mut visibility) in &mut buttons {
        // These two only show while there is something to use, put down or throw.
        let shown = match button {
            Role::Use => focus.0.is_some() || carrying,
            Role::Throw => carrying,
            _ => true,
        };
        visibility.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let held = touches.iter().any(|touch| role(touch, window) == *button);
        color.set_if_neq(BackgroundColor(if held {
            ACTIVE_COLOR
        } else {
            IDLE_COLOR
        }));
    }
}
