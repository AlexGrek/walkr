use bevy::{
    input_focus::{FocusCause, InputFocus},
    prelude::*,
    state::app::StatesPlugin,
    text::EditableText,
    ui_widgets::Activate,
    window::WindowFocused,
};

use super::{
    Action, DifficultyButton, FpsButton, MainMenuPlugin, SeedError, SeedText,
    history::SeedHistory,
    pages::{MenuPage, OpenPage, QuitButton},
    use_temp_history,
};
use crate::{
    core::{
        session::GamePhase,
        settings::{Difficulty, Settings},
    },
    player::LifeState,
    rendering::palette::{CityPalette, CityPalettePlugin},
    ui::{
        fps::FpsDisplay,
        pause::{PausePlugin, PauseState},
    },
    world::{MapCollider, Mode, WorldConfig, WorldPlugin, map::HyperMap},
};

fn menu_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<InputFocus>()
        .add_message::<WindowFocused>()
        .init_state::<LifeState>()
        .insert_state(GamePhase::Menu)
        .add_plugins(MainMenuPlugin {
            mode: Some(Mode::Floating),
        });
    app
}

#[track_caller]
fn open_page(app: &mut App, page: MenuPage) {
    let world = app.world_mut();
    let entity = world
        .query::<(Entity, &OpenPage)>()
        .iter(world)
        .find_map(|(entity, destination)| (destination.0 == page).then_some(entity))
        .expect("navigation button should be on the current page");
    world.trigger(Activate { entity });
    app.update();
}

#[track_caller]
fn action_button(app: &mut App, matches_action: impl Fn(&Action) -> bool) -> Entity {
    let world = app.world_mut();
    world
        .query::<(Entity, &Action)>()
        .iter(world)
        .find_map(|(entity, action)| matches_action(action).then_some(entity))
        .expect("action button should be on the current page")
}

fn phase(app: &App) -> GamePhase {
    *app.world().resource::<State<GamePhase>>().get()
}

fn wait_for_city(app: &mut App) {
    for _ in 0..600 {
        if phase(app) == GamePhase::Playing {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        app.update();
    }
    panic!("city did not finish loading");
}

#[test]
fn recent_and_typed_seeds_start_cities_and_pause_returns_to_home() {
    let mut app = menu_app();
    app.add_plugins((WorldPlugin, CityPalettePlugin, PausePlugin));
    let history_path = use_temp_history(&mut app);
    app.world_mut()
        .resource_mut::<SeedHistory>()
        .remember(u64::MAX);
    app.update();
    assert!(!app.world().contains_resource::<HyperMap>());

    open_page(&mut app, MenuPage::Play);
    open_page(&mut app, MenuPage::Recent);
    let recent = action_button(&mut app, |action| {
        matches!(action, Action::Recent(u64::MAX))
    });
    app.world_mut().trigger(Activate { entity: recent });
    app.update();
    assert_eq!(phase(&app), GamePhase::Loading);
    wait_for_city(&mut app);

    let world = app.world();
    assert_eq!(world.resource::<WorldConfig>().seed, u64::MAX);
    assert_eq!(
        world.resource::<ClearColor>().0,
        CityPalette::from_seed(u64::MAX).sky()
    );
    assert!(world.contains_resource::<HyperMap>());
    assert!(world.get_entity(recent).is_err());

    let world = app.world_mut();
    let old_ground = world
        .query_filtered::<Entity, With<MapCollider>>()
        .single(world)
        .unwrap();
    world
        .resource_mut::<NextState<PauseState>>()
        .set(PauseState::Paused);
    app.update();
    let world = app.world_mut();
    let main_menu = world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .find_map(|(label, parent)| (label.0 == "Main Menu").then_some(parent.parent()))
        .unwrap();
    world.trigger(Activate { entity: main_menu });
    app.update();

    let world = app.world();
    assert_eq!(phase(&app), GamePhase::Menu);
    assert_eq!(
        *world.resource::<State<PauseState>>().get(),
        PauseState::Running
    );
    assert!(!world.resource::<Time<Virtual>>().is_paused());
    assert!(!world.contains_resource::<HyperMap>());
    assert!(world.get_entity(old_ground).is_err());
    assert!(world.get_entity(main_menu).is_err());

    open_page(&mut app, MenuPage::Play);
    open_page(&mut app, MenuPage::Seed);
    let entered = action_button(&mut app, |action| matches!(action, Action::Entered));
    app.world_mut().trigger(Activate { entity: entered });
    app.update();
    assert_eq!(phase(&app), GamePhase::Menu);
    assert!(!app.world().contains_resource::<WorldConfig>());
    let world = app.world_mut();
    assert!(
        !world
            .query_filtered::<&Text, With<SeedError>>()
            .single(world)
            .unwrap()
            .0
            .is_empty()
    );
    let mut entries = world.query_filtered::<(Entity, &mut EditableText), With<SeedText>>();
    let (entry, mut text) = entries.single_mut(world).unwrap();
    *text = EditableText::new("1");
    world
        .resource_mut::<InputFocus>()
        .set(entry, FocusCause::Navigated);
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Enter);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset(KeyCode::Enter);
    wait_for_city(&mut app);

    let world = app.world_mut();
    assert_eq!(world.resource::<WorldConfig>().seed, 1);
    assert!(
        world
            .query_filtered::<Entity, With<MapCollider>>()
            .single(world)
            .is_ok()
    );
    std::fs::remove_file(history_path).unwrap();
}

#[test]
fn settings_keep_their_values_after_back() {
    let mut app = menu_app();
    use_temp_history(&mut app);
    app.update();
    open_page(&mut app, MenuPage::Settings);

    let world = app.world_mut();
    let mut fps_button = world.query_filtered::<Entity, With<FpsButton>>();
    let fps_button = fps_button.single(world).unwrap();
    assert_eq!(world.resource::<FpsDisplay>().label(), "FPS counter: On");
    world.trigger(Activate { entity: fps_button });
    let mut difficulty_button = world.query_filtered::<Entity, With<DifficultyButton>>();
    let difficulty_button = difficulty_button.single(world).unwrap();
    world.trigger(Activate {
        entity: difficulty_button,
    });

    open_page(&mut app, MenuPage::Home);
    assert!(app.world().get_entity(difficulty_button).is_err());
    open_page(&mut app, MenuPage::Settings);

    let world = app.world_mut();
    let difficulty_button = world
        .query_filtered::<Entity, With<DifficultyButton>>()
        .single(world)
        .unwrap();
    let label = world.get::<Children>(difficulty_button).unwrap()[0];
    assert_eq!(world.resource::<Settings>().difficulty, Difficulty::Senior);
    assert_eq!(world.get::<Text>(label).unwrap().0, "Difficulty: Senior");
    let fps_button = world
        .query_filtered::<Entity, With<FpsButton>>()
        .single(world)
        .unwrap();
    let label = world.get::<Children>(fps_button).unwrap()[0];
    assert_eq!(world.resource::<FpsDisplay>().label(), "FPS counter: Off");
    assert_eq!(world.get::<Text>(label).unwrap().0, "FPS counter: Off");
}

#[test]
fn escape_returns_to_the_parent_page_and_quit_exits() {
    let mut app = menu_app();
    use_temp_history(&mut app);
    app.update();
    open_page(&mut app, MenuPage::Play);
    open_page(&mut app, MenuPage::Seed);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset(KeyCode::Escape);
    app.update();

    let world = app.world_mut();
    assert_eq!(
        world
            .query_filtered::<Entity, With<SeedText>>()
            .iter(world)
            .count(),
        0
    );
    // Both Seed and Recent are accessible from Play.
    open_page(&mut app, MenuPage::Recent);
    open_page(&mut app, MenuPage::Play);
    open_page(&mut app, MenuPage::Home);
    assert_eq!(app.should_exit(), None);
    let world = app.world_mut();
    let quit = world
        .query_filtered::<Entity, With<QuitButton>>()
        .single(world)
        .unwrap();
    world.trigger(Activate { entity: quit });
    app.update();
    assert_eq!(app.should_exit(), Some(AppExit::Success));
}

#[test]
fn random_city_starts_without_a_seed_form() {
    let mut app = menu_app();
    let history_path = use_temp_history(&mut app);
    app.update();
    open_page(&mut app, MenuPage::Play);
    let random = action_button(&mut app, |action| matches!(action, Action::Random));
    app.world_mut().trigger(Activate { entity: random });
    app.update();
    assert_eq!(phase(&app), GamePhase::Loading);
    let seed = app.world().resource::<WorldConfig>().seed;
    assert_eq!(SeedHistory::read(history_path.clone()).seeds(), [seed]);
    std::fs::remove_file(history_path).unwrap();
}
