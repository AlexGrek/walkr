use super::*;
use crate::world::{
    Mode, WorldConfig, WorldPlugin,
    doors::DoorsPlugin,
    generator::build,
    pipes::{PipeMap, PipesPlugin},
    power::{PowerMap, PowerPlugin},
    props::PropsPlugin,
};

const DOOR_ROOM: &str = include_str!("../../../tools/debug_maps/door_room.toml");

fn sorted(map: &HyperMap) -> Vec<(IVec2, Tile)> {
    let mut tiles: Vec<_> = map.tiles().collect();
    tiles.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));
    tiles
}

#[test]
fn a_whole_city_survives_being_written_and_read() {
    for mode in Mode::ALL {
        let (map, _) = build(3, mode);
        let text = toml::to_string(&MapPart::from(&map)).unwrap();
        let read = MapPart::from_toml(&text).unwrap().map().unwrap();
        assert_eq!(sorted(&read), sorted(&map), "{mode:?}");
        assert_eq!(read.doors, map.doors, "{mode:?}");
        assert_eq!(read.furniture, map.furniture, "{mode:?}");
        assert_eq!(read.lifts, map.lifts, "{mode:?}");
        assert_eq!(read.hoists, map.hoists, "{mode:?}");
    }
}

#[test]
fn mistakes_are_reported() {
    let floor = "[[tiles]]\nat = [0, 0]\nsize = [2, 1]\nground = \"Paving\"\n";
    let door = "[[doors]]\nat = [0, 0]\nside = \"-y\"\n";
    let check = |text: String| MapPart::from_toml(&text)?.map().map(|_| ());
    assert_eq!(
        check(format!("{floor}{door}model = \"door_glass\"")),
        Ok(())
    );
    for (wrong, message) in [
        (format!("{floor}{door}model = \"gate\""), "no door model"),
        (format!("{door}model = \"door_glass\""), "flat floor"),
        (
            format!("{floor}walls = [\"-y\"]\n{door}model = \"door_glass\""),
            "no wall on its side",
        ),
        (floor.replace("[2, 1]", "[0, 1]"), "size"),
        (floor.replace("[2, 1]", "[9999, 1]"), "size"),
        (floor.replace("Paving", "Lava"), "Lava"),
        (format!("{floor}hight = 3"), "hight"),
        ("extras = [\"rain\"]".into(), "rain"),
    ] {
        let error = check(wrong).unwrap_err();
        assert!(error.contains(message), "{error}");
    }
}

#[test]
fn arguments_name_the_files() {
    let load = |args: &[&str]| MapPart::from_args(args.iter().map(OsString::from));
    let path = "tools/debug_maps/door_room.toml";
    assert_eq!(load(&["--seed", "1"]), Ok(None));
    let one = load(&["--map", path, "--seed", "1"]).unwrap().unwrap();
    assert_eq!(Ok(&one), MapPart::from_toml(DOOR_ROOM).as_ref());
    let two = load(&["--map", path, path]).unwrap().unwrap();
    assert_eq!(two.tiles.len(), 2 * one.tiles.len());
    assert!(load(&["--map", "--seed"]).is_err());
    assert!(load(&["--map", "missing.toml"]).is_err());
}

/// The world of the example with these extras; returns its pipes, fixtures and props.
fn play(extras: Vec<Extra>) -> [usize; 3] {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::state::app::StatesPlugin,
        TransformPlugin,
        AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
        bevy::scene::ScenePlugin,
        avian3d::prelude::PhysicsPlugins::default(),
        (
            WorldPlugin,
            PipesPlugin,
            PowerPlugin,
            PropsPlugin,
            DoorsPlugin,
        ),
    ))
    .init_asset::<StandardMaterial>()
    .init_asset::<Image>()
    .init_asset::<bevy::world_serialization::WorldAsset>()
    .add_message::<crate::interaction::Interact>()
    .insert_resource(WorldConfig {
        seed: 1,
        mode: Mode::Floating,
    })
    .insert_resource(MapPart {
        extras,
        ..MapPart::from_toml(DOOR_ROOM).unwrap()
    });
    app.finish();
    app.update();
    let world = app.world_mut();
    let mut doors = world.query::<&crate::world::doors::Door>();
    assert_eq!(doors.iter(world).count(), 1);
    let names = ["Chair", "Trash can", "Toilet", "Hydrant", "Table"];
    let mut named = world.query::<&Name>();
    let props = named
        .iter(world)
        .filter(|name| names.contains(&name.as_str()))
        .count();
    [
        world.resource::<PipeMap>().0.len(),
        world.resource::<PowerMap>().fixtures.len(),
        props,
    ]
}

#[test]
fn the_world_holds_the_parts_and_only_the_extras_they_list() {
    assert_eq!(play(Vec::new()), [0; 3]);
    let [pipes, fixtures, props] = play(vec![Extra::Pipes, Extra::Power, Extra::Props]);
    assert!(pipes > 0 && fixtures > 0 && props > 0);
    let [pipes, fixtures, props] = play(vec![Extra::Props]);
    assert!(pipes == 0 && fixtures == 0 && props > 0);
}
