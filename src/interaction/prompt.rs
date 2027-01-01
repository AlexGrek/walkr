//! The aiming aid: a crosshair dot and the prompt of the focused [`Interactable`].

use bevy::prelude::*;

use super::{Focus, Interactable, active};
use crate::core::session::game_start;

pub(super) struct PromptPlugin;

impl Plugin for PromptPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(start, spawn_prompt)
            .add_systems(Update, active.pipe(update_prompt));
    }
}

#[derive(Component)]
struct Crosshair;

#[derive(Component)]
struct PromptBox;

#[derive(Component)]
struct PromptText;

fn spawn_prompt(mut commands: Commands) {
    commands.spawn((
        Name::new("Crosshair"),
        Crosshair,
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            left: percent(50),
            top: percent(50),
            width: px(4),
            height: px(4),
            margin: UiRect::all(px(-2)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.5)),
    ));
    commands.spawn((
        Name::new("Interaction prompt"),
        PromptBox,
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            top: percent(56),
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![(
            Node {
                padding: UiRect::axes(px(12), px(6)),
                border_radius: BorderRadius::all(px(4)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
            children![(PromptText, Text::new(""), TextFont::from_font_size(20.0))],
        )],
    ));
}

/// Shows the crosshair while playing and the prompt while something is in focus. Runs every frame
/// because the owner of an interactable rewrites its prompt when its state changes.
fn update_prompt(
    active: In<bool>,
    focus: Res<Focus>,
    interactables: Query<&Interactable>,
    mut crosshair: Single<&mut Visibility, (With<Crosshair>, Without<PromptBox>)>,
    mut prompt: Single<&mut Visibility, (With<PromptBox>, Without<Crosshair>)>,
    mut text: Single<&mut Text, With<PromptText>>,
) {
    let target = focus
        .0
        .and_then(|entity| interactables.get(entity).ok())
        .filter(|_| active.0);
    let show = |on: bool| {
        if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    crosshair.set_if_neq(show(active.0));
    prompt.set_if_neq(show(target.is_some()));
    if let Some(interactable) = target {
        let line = format!("[F] {}", interactable.prompt);
        if text.0 != line {
            text.0 = line;
        }
    }
}
