//! The aiming aid: a crosshair dot and the prompt of the focused [`Interactable`].

use bevy::prelude::*;

use super::{Focus, HoldProgress, Interactable, active};
use crate::{
    core::session::{GamePhase, game_start},
    input::InputDevice,
};

pub(super) struct PromptPlugin;

impl Plugin for PromptPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(start, spawn_prompt).add_systems(
            Update,
            (active.pipe(update_prompt), active.pipe(update_hold_bar)),
        );
    }
}

#[derive(Component)]
struct Crosshair;

#[derive(Component)]
struct PromptBox;

#[derive(Component)]
struct PromptText;

/// The dark track of the hold bar.
#[derive(Component)]
struct HoldTrack;

/// The white fill inside [`HoldTrack`].
#[derive(Component)]
struct HoldFill;

fn spawn_prompt(mut commands: Commands) {
    commands.spawn((
        Name::new("Crosshair"),
        DespawnOnExit(GamePhase::Playing),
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
        DespawnOnExit(GamePhase::Playing),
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
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                padding: UiRect::axes(px(12), px(6)),
                border_radius: BorderRadius::all(px(4)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
            children![
                (PromptText, Text::new(""), TextFont::from_font_size(20.0)),
                (
                    HoldTrack,
                    Visibility::Hidden,
                    Node {
                        width: px(160),
                        height: px(4),
                        margin: UiRect::top(px(4)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
                    children![(
                        HoldFill,
                        Node {
                            width: percent(0),
                            height: percent(100),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(Color::WHITE),
                    )],
                ),
            ],
        )],
    ));
}

/// Shows the crosshair while playing and the prompt while something is in focus. Runs every frame
/// because the owner of an interactable rewrites its prompt when its state changes.
fn update_prompt(
    active: In<bool>,
    focus: Res<Focus>,
    device: Res<InputDevice>,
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
    // Rebuilt every frame, so the label follows the device even when the prompt stays the same.
    if let Some(interactable) = target {
        let line = format!("[{}] {}", device.use_label(), interactable.prompt);
        if text.0 != line {
            text.0 = line;
        }
    }
}

/// Draws the focused entity's [`HoldProgress`] under the prompt; hidden while it is 0 or absent.
fn update_hold_bar(
    active: In<bool>,
    focus: Res<Focus>,
    holds: Query<&HoldProgress>,
    mut track: Single<&mut Visibility, With<HoldTrack>>,
    mut fill: Single<&mut Node, With<HoldFill>>,
) {
    let hold = focus
        .0
        .filter(|_| active.0)
        .and_then(|entity| holds.get(entity).ok())
        .map_or(0.0, |hold| hold.0.clamp(0.0, 1.0));
    track.set_if_neq(if hold > 0.0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    let width = percent(hold * 100.0);
    if fill.width != width {
        fill.width = width;
    }
}

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;

    use super::*;
    use crate::{input::GamepadLabels, player::LifeState, ui::pause::PauseState};

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, PromptPlugin))
            .init_state::<PauseState>()
            .init_state::<LifeState>()
            .init_resource::<InputDevice>();
        let target = app
            .world_mut()
            .spawn(Interactable {
                prompt: "Open".into(),
                centre: Vec3::ZERO,
                half_size: Vec3::ONE,
            })
            .id();
        app.insert_resource(Focus(Some(target)));
        app.update();
        (app, target)
    }

    fn text(app: &mut App) -> String {
        let mut query = app.world_mut().query::<&Text>();
        // The crosshair has no text, so the only one is the prompt's.
        query.single(app.world()).unwrap().0.clone()
    }

    fn track_visible(app: &mut App) -> bool {
        let mut query = app
            .world_mut()
            .query_filtered::<&Visibility, With<HoldTrack>>();
        *query.single(app.world()).unwrap() == Visibility::Inherited
    }

    #[test]
    fn label_follows_the_device() {
        let (mut app, _) = app();
        assert_eq!(text(&mut app), "[F] Open");
        for (device, line) in [
            (InputDevice::Gamepad(GamepadLabels::Xbox), "[X] Open"),
            (
                InputDevice::Gamepad(GamepadLabels::PlayStation),
                "[Square] Open",
            ),
            (InputDevice::Touch, "[Use] Open"),
        ] {
            app.insert_resource(device);
            app.update();
            assert_eq!(text(&mut app), line);
        }
    }

    #[test]
    fn hold_bar_shows_only_with_progress() {
        let (mut app, target) = app();
        app.update();
        assert!(!track_visible(&mut app), "no HoldProgress");

        app.world_mut().entity_mut(target).insert(HoldProgress(0.0));
        app.update();
        assert!(!track_visible(&mut app), "nothing held yet");

        app.world_mut().entity_mut(target).insert(HoldProgress(0.5));
        app.update();
        assert!(track_visible(&mut app));
        let mut query = app.world_mut().query_filtered::<&Node, With<HoldFill>>();
        assert_eq!(query.single(app.world()).unwrap().width, percent(50.0));
    }
}
