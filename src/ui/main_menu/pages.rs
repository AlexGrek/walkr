//! Main-menu layout, page changes, and focus navigation.

use bevy::{
    input_focus::{FocusCause, InputFocus},
    picking::hover::Hovered,
    prelude::*,
    text::{EditableText, EditableTextFilter, TextCursorStyle},
    ui_widgets::{Activate, Button, TextInput},
};

use crate::core::{session::GamePhase, settings::Settings};
use crate::ui::{
    fps::{FpsDisplay, toggle_fps},
    pause::quit,
};

use super::{
    Action, DifficultyButton, FpsButton, SeedError, SeedHistory, SeedText, activate_button,
    clear_seed_error, cycle_difficulty,
    glitch::{GlitchPulse, spawn_title},
};

const MAX_SEED_DIGITS: usize = 20;
const PANEL: Color = Color::srgb(0.042, 0.065, 0.103);
const CONTROL: Color = Color::srgb(0.068, 0.1, 0.15);
const HOVERED: Color = Color::srgb(0.09, 0.145, 0.205);
const BORDER: Color = Color::srgb(0.15, 0.23, 0.31);
const ACCENT: Color = Color::srgb(0.37, 0.78, 0.85);
const TEXT: Color = Color::srgb(0.88, 0.93, 0.97);
const MUTED: Color = Color::srgb(0.62, 0.71, 0.8);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum MenuPage {
    #[default]
    Home,
    Play,
    Seed,
    Recent,
    Settings,
}

impl MenuPage {
    fn parent(self) -> Option<Self> {
        match self {
            Self::Home => None,
            Self::Play | Self::Settings => Some(Self::Home),
            Self::Seed | Self::Recent => Some(Self::Play),
        }
    }
}

#[derive(Component)]
pub(super) struct OpenPage(pub(super) MenuPage);

#[derive(Component)]
pub(super) struct QuitButton;

#[derive(Component, Default)]
pub(super) struct PageContent(Vec<Entity>);

#[derive(Component)]
pub(super) struct MenuControl;

pub(super) fn spawn_shell(mut commands: Commands, mut page: ResMut<MenuPage>) {
    *page = MenuPage::Home;
    commands.spawn((
        Name::new("Main menu camera"),
        Camera2d,
        IsDefaultUiCamera,
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb(0.02, 0.032, 0.054)),
            ..default()
        },
        DespawnOnExit(GamePhase::Menu),
    ));

    let root = commands
        .spawn((
            Name::new("Main menu"),
            DespawnOnExit(GamePhase::Menu),
            Node {
                width: percent(100),
                height: percent(100),
                padding: UiRect::all(px(16)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .id();
    let panel = commands
        .spawn((
            ChildOf(root),
            BackgroundColor(PANEL),
            BorderColor::all(BORDER),
            Node {
                width: percent(100),
                max_width: px(480),
                min_height: px(410),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(10)),
                padding: UiRect::all(px(22)),
                flex_direction: FlexDirection::Column,
                row_gap: px(18),
                ..default()
            },
        ))
        .id();
    spawn_title(&mut commands, panel);
    commands.spawn((
        ChildOf(panel),
        PageContent::default(),
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(8),
            ..default()
        },
    ));
}

pub(super) fn render_page(
    mut commands: Commands,
    page: Res<MenuPage>,
    content: Single<(Entity, &mut PageContent)>,
    mut focus: ResMut<InputFocus>,
    history: Res<SeedHistory>,
    (settings, fps): (Res<Settings>, Res<FpsDisplay>),
    glitch: Option<ResMut<GlitchPulse>>,
) {
    let (parent, mut content) = content.into_inner();
    commands.entity(parent).despawn_children();
    let items = &mut content.0;
    items.clear();

    match *page {
        MenuPage::Home => {
            items.push(page_button(&mut commands, parent, "Play", MenuPage::Play));
            items.push(page_button(
                &mut commands,
                parent,
                "Settings",
                MenuPage::Settings,
            ));
            items.push(
                commands
                    .spawn((ChildOf(parent), QuitButton, button("Quit")))
                    .observe(quit)
                    .id(),
            );
        }
        MenuPage::Play => {
            heading(&mut commands, parent, "Play");
            items.push(start_button(
                &mut commands,
                parent,
                "Random City",
                Action::Random,
            ));
            items.push(page_button(
                &mut commands,
                parent,
                "Enter Seed",
                MenuPage::Seed,
            ));
            items.push(page_button(
                &mut commands,
                parent,
                "Recent Cities",
                MenuPage::Recent,
            ));
        }
        MenuPage::Seed => {
            heading(&mut commands, parent, "Enter Seed");
            items.push(seed_input(&mut commands, parent));
            items.push(start_button(
                &mut commands,
                parent,
                "Start City",
                Action::Entered,
            ));
        }
        MenuPage::Recent => {
            heading(&mut commands, parent, "Recent Cities");
            if history.seeds().is_empty() {
                commands.spawn((
                    ChildOf(parent),
                    Text::new("No recent cities"),
                    TextColor(MUTED),
                ));
            } else {
                let grid = commands
                    .spawn((
                        ChildOf(parent),
                        Node {
                            display: Display::Grid,
                            grid_template_columns: vec![RepeatedGridTrack::minmax(
                                GridTrackRepetition::AutoFit,
                                MinTrackSizingFunction::Px(212.0),
                                MaxTrackSizingFunction::Fraction(1.0),
                            )],
                            column_gap: px(8),
                            row_gap: px(8),
                            ..default()
                        },
                    ))
                    .id();
                for &seed in history.seeds() {
                    items.push(start_button(
                        &mut commands,
                        grid,
                        &seed.to_string(),
                        Action::Recent(seed),
                    ));
                }
            }
        }
        MenuPage::Settings => {
            heading(&mut commands, parent, "Settings");
            items.push(
                commands
                    .spawn((
                        ChildOf(parent),
                        DifficultyButton,
                        button(settings.difficulty.label()),
                    ))
                    .observe(cycle_difficulty)
                    .id(),
            );
            items.push(
                commands
                    .spawn((ChildOf(parent), FpsButton, button(fps.label())))
                    .observe(toggle_fps)
                    .id(),
            );
        }
    }

    if let Some(back) = page.parent() {
        items.push(page_button(&mut commands, parent, "Back", back));
    }
    focus.set(items[0], FocusCause::Navigated);
    if let Some(mut glitch) = glitch {
        glitch.trigger();
    }
}

fn heading(commands: &mut Commands, parent: Entity, label: &str) {
    commands.spawn((
        ChildOf(parent),
        Text::new(label),
        TextFont::from_font_size(22.0),
        TextColor(TEXT),
    ));
}

fn button(label: &str) -> impl Bundle {
    (
        Button,
        MenuControl,
        Hovered::default(),
        BackgroundColor(CONTROL),
        BorderColor::all(BORDER),
        Node {
            width: percent(100),
            min_height: px(44),
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(8)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(5)),
            ..default()
        },
        children![(
            Text::new(label),
            TextFont::from_font_size(16.0),
            TextColor(TEXT)
        )],
    )
}

fn start_button(commands: &mut Commands, parent: Entity, label: &str, action: Action) -> Entity {
    commands
        .spawn((ChildOf(parent), action, button(label)))
        .observe(activate_button)
        .id()
}

fn page_button(commands: &mut Commands, parent: Entity, label: &str, page: MenuPage) -> Entity {
    commands
        .spawn((ChildOf(parent), OpenPage(page), button(label)))
        .observe(open_page)
        .id()
}

fn open_page(activate: On<Activate>, targets: Query<&OpenPage>, mut page: ResMut<MenuPage>) {
    if let Ok(target) = targets.get(activate.entity) {
        page.set_if_neq(target.0);
    }
}

fn seed_input(commands: &mut Commands, parent: Entity) -> Entity {
    let mut entry = EditableText::new("");
    entry.max_characters = Some(MAX_SEED_DIGITS);
    let field = commands
        .spawn((
            ChildOf(parent),
            SeedText,
            MenuControl,
            Hovered::default(),
            TextInput,
            entry,
            EditableTextFilter::new(|character| character.is_ascii_digit()),
            TextCursorStyle::default(),
            TextLayout::no_wrap(),
            TextColor(TEXT),
            BackgroundColor(CONTROL),
            BorderColor::all(BORDER),
            Node {
                min_height: px(44),
                padding: UiRect::axes(px(12), px(10)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(5)),
                ..default()
            },
        ))
        .observe(clear_seed_error)
        .id();
    commands.spawn((
        ChildOf(parent),
        SeedError,
        Text::default(),
        TextColor(Color::srgb(1.0, 0.65, 0.55)),
        Node {
            min_height: px(20),
            ..default()
        },
    ));
    field
}

pub(super) fn navigate_page(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    buttons: Query<(), With<Button>>,
    content: Single<&PageContent>,
    mut page: ResMut<MenuPage>,
    mut focus: ResMut<InputFocus>,
) {
    let pressed = |button| gamepads.iter().any(|pad| pad.just_pressed(button));
    if (keys.just_pressed(KeyCode::Escape) || pressed(GamepadButton::East))
        && let Some(back) = page.parent()
    {
        page.set_if_neq(back);
        return;
    }

    let items = &content.0;
    if items.is_empty() {
        return;
    }
    let focused = items.iter().position(|&item| focus.get() == Some(item));
    let down = keys.just_pressed(KeyCode::ArrowDown) || pressed(GamepadButton::DPadDown);
    let up = keys.just_pressed(KeyCode::ArrowUp) || pressed(GamepadButton::DPadUp);
    if down != up {
        let target = match focused {
            Some(index) if down => (index + 1) % items.len(),
            Some(index) => (index + items.len() - 1) % items.len(),
            None => 0,
        };
        focus.set(items[target], FocusCause::Navigated);
    } else if let Some(index) = focused
        && pressed(GamepadButton::South)
        && buttons.contains(items[index])
    {
        commands.trigger(Activate {
            entity: items[index],
        });
    }
}

pub(super) fn highlight_controls(
    focus: Res<InputFocus>,
    mut controls: Query<
        (Entity, &Hovered, &mut BackgroundColor, &mut BorderColor),
        With<MenuControl>,
    >,
) {
    for (entity, hovered, mut background, mut border) in &mut controls {
        let focused = focus.get() == Some(entity);
        background.set_if_neq(BackgroundColor(if focused || hovered.get() {
            HOVERED
        } else {
            CONTROL
        }));
        border.set_if_neq(BorderColor::all(if focused { ACCENT } else { BORDER }));
    }
}
