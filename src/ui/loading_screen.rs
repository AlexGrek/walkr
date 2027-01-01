//! A progress bar shown while the city is built.

use bevy::prelude::*;

use crate::core::session::{GamePhase, LoadProgress};

pub(crate) struct LoadingScreenPlugin;

impl Plugin for LoadingScreenPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GamePhase::Loading), spawn)
            .add_systems(Update, update.run_if(in_state(GamePhase::Loading)));
    }
}

#[derive(Component)]
struct BarFill;

#[derive(Component)]
struct StatusText;

fn spawn(mut commands: Commands) {
    commands.spawn((
        Name::new("Loading camera"),
        Camera2d,
        IsDefaultUiCamera,
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb(0.035, 0.045, 0.075)),
            ..default()
        },
        DespawnOnExit(GamePhase::Loading),
    ));
    commands.spawn((
        Name::new("Loading screen"),
        DespawnOnExit(GamePhase::Loading),
        Node {
            width: percent(100),
            height: percent(100),
            padding: UiRect::all(px(18)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        children![(
            Node {
                width: percent(100),
                max_width: px(560),
                flex_direction: FlexDirection::Column,
                row_gap: px(10),
                ..default()
            },
            children![
                (Text::new("walkr"), TextFont::from_font_size(54.0)),
                (
                    StatusText,
                    Text::new("Building city… 0%"),
                    TextFont::from_font_size(24.0)
                ),
                (
                    Node {
                        width: percent(100),
                        height: px(10),
                        border_radius: BorderRadius::all(px(6)),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.09, 0.11, 0.16)),
                    children![(
                        BarFill,
                        Node {
                            width: percent(0),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.55, 0.85, 0.95)),
                    )],
                ),
            ],
        )],
    ));
}

fn update(
    progress: Option<Res<LoadProgress>>,
    mut fill: Query<&mut Node, With<BarFill>>,
    mut text: Query<&mut Text, With<StatusText>>,
) {
    let fraction = progress.map_or(0.0, |p| p.fraction());
    for mut node in &mut fill {
        node.width = percent(fraction * 100.0);
    }
    for mut text in &mut text {
        text.0 = format!("Building city… {}%", (fraction * 100.0).round());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::state::app::StatesPlugin;

    #[test]
    fn bar_follows_progress() {
        let progress = LoadProgress::default();
        progress.set_total(4);
        progress.step();
        progress.step();

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .insert_state(GamePhase::Loading)
            .insert_resource(progress)
            .add_plugins(LoadingScreenPlugin);
        app.update();
        app.update();

        let world = app.world_mut();
        let node = world
            .query_filtered::<&Node, With<BarFill>>()
            .single(world)
            .unwrap();
        assert_eq!(node.width, Val::Percent(50.0));
        let text = world
            .query_filtered::<&Text, With<StatusText>>()
            .single(world)
            .unwrap();
        assert_eq!(text.0, "Building city… 50%");
    }
}
