//! Brief signal disturbances around the main-menu title.

use bevy::{prelude::*, ui::UiSystems};

use crate::core::session::GamePhase;

const IDLE_INTERVAL: f32 = 6.4;
const PULSE_DURATION: f32 = 0.28;
const CYAN: Color = Color::srgb(0.35, 0.93, 1.0);
const MAGENTA: Color = Color::srgb(0.94, 0.40, 0.68);

pub(crate) struct MenuGlitchPlugin;

impl Plugin for MenuGlitchPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GlitchPulse>()
            .add_systems(OnExit(GamePhase::Menu), reset)
            .add_systems(
                PostUpdate,
                animate
                    .before(UiSystems::Prepare)
                    .run_if(in_state(GamePhase::Menu)),
            );
    }
}

#[derive(Resource, Default)]
pub(super) struct GlitchPulse {
    elapsed: f32,
    transition_remaining: f32,
}

impl GlitchPulse {
    pub(super) fn trigger(&mut self) {
        self.transition_remaining = PULSE_DURATION;
    }
}

#[derive(Component)]
struct SignalTitle;

#[derive(Component)]
struct SignalLine {
    color: Color,
    phase: f32,
}

pub(super) fn spawn_title(commands: &mut Commands, parent: Entity) {
    let header = commands
        .spawn((
            ChildOf(parent),
            Pickable::IGNORE,
            Node {
                flex_direction: FlexDirection::Column,
                overflow: Overflow::clip(),
                ..default()
            },
        ))
        .id();
    commands.spawn((
        ChildOf(header),
        SignalTitle,
        Pickable::IGNORE,
        Text::new("walkr"),
        TextFont::from_font_size(62.0),
        TextLayout::no_wrap(),
        TextColor(Color::srgb(0.91, 0.96, 1.0)),
        TextShadow {
            offset: Vec2::ZERO,
            color: Color::NONE,
        },
    ));

    for (x, y, width, color, phase) in [
        (2, 27, 128, CYAN, 0.0),
        (38, 42, 84, MAGENTA, 2.0),
        (93, 54, 74, CYAN, 4.0),
    ] {
        commands.spawn((
            ChildOf(header),
            SignalLine { color, phase },
            Pickable::IGNORE,
            BackgroundColor(Color::NONE),
            Node {
                position_type: PositionType::Absolute,
                left: px(x),
                top: px(y),
                width: px(width),
                height: px(2),
                ..default()
            },
        ));
    }
}

fn reset(mut pulse: ResMut<GlitchPulse>) {
    *pulse = GlitchPulse::default();
}

fn animate(
    time: Res<Time>,
    mut pulse: ResMut<GlitchPulse>,
    mut titles: Query<&mut TextShadow, With<SignalTitle>>,
    mut lines: Query<(&SignalLine, &mut BackgroundColor, &mut UiTransform)>,
) {
    let dt = time.delta_secs();
    pulse.elapsed = (pulse.elapsed + dt) % IDLE_INTERVAL;
    pulse.transition_remaining = (pulse.transition_remaining - dt).max(0.0);
    let remaining = IDLE_INTERVAL - pulse.elapsed;
    let idle = if remaining < PULSE_DURATION {
        let progress = remaining / PULSE_DURATION;
        4.0 * progress * (1.0 - progress)
    } else {
        0.0
    };
    let strength = idle.max(pulse.transition_remaining / PULSE_DURATION);
    let phase = pulse.elapsed * 58.0;
    for mut shadow in &mut titles {
        shadow.set_if_neq(TextShadow {
            offset: Vec2::new(4.0 * strength * phase.sin(), 0.0),
            color: CYAN.with_alpha(0.42 * strength),
        });
    }
    for (line, mut color, mut transform) in &mut lines {
        let shift = (phase + line.phase).sin();
        color.set_if_neq(BackgroundColor(
            line.color.with_alpha(strength * (0.17 + 0.08 * shift)),
        ));
        transform.set_if_neq(UiTransform::from_translation(Val2::px(
            7.0 * strength * shift,
            0.0,
        )));
    }
}
