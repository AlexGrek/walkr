//! Player switches: F toggles a fixture in the [`Grid`], and the scene follows the grid.

use bevy::prelude::*;

use super::grid::Grid;
use crate::interaction::{Interact, Interactable};

/// Index of the fixture in `PowerMap::fixtures` and the [`Grid`].
#[derive(Component, Clone, Copy)]
pub struct FixtureId(pub usize);

/// Status light of a fixture. `Leds` holds its materials: dark, green (live), red (powered but
/// switched off).
#[derive(Component)]
pub struct Led(pub usize);

#[derive(Resource, Default)]
pub struct Leds(pub [Handle<StandardMaterial>; 3]);

/// The glowing part of a lamp.
#[derive(Component)]
pub struct Bulb {
    pub fixture: usize,
    pub lit: Handle<StandardMaterial>,
    pub dark: Handle<StandardMaterial>,
}

/// The light a lamp throws, visible only while live.
#[derive(Component)]
pub struct LampLight(pub usize);

/// Only fixtures with an `Interactable` (everything but plain poles) can be switched.
pub fn toggle(
    mut interacts: MessageReader<Interact>,
    fixtures: Query<&FixtureId, With<Interactable>>,
    mut grid: ResMut<Grid>,
) {
    for Interact(entity) in interacts.read() {
        if let Ok(&FixtureId(f)) = fixtures.get(*entity) {
            let on = grid.is_on(f);
            grid.set_on(f, !on);
        }
    }
}

/// Runs when the grid changes (and once after spawn, when it is first added).
pub fn sync(
    grid: Res<Grid>,
    leds: Res<Leds>,
    mut prompts: Query<(&FixtureId, &mut Interactable)>,
    mut led_materials: Query<(&Led, &mut MeshMaterial3d<StandardMaterial>)>,
    mut bulbs: Query<(&Bulb, &mut MeshMaterial3d<StandardMaterial>), Without<Led>>,
    mut lights: Query<(&LampLight, &mut Visibility)>,
) {
    for (&FixtureId(f), mut interactable) in &mut prompts {
        interactable.prompt = format!(
            "Switch {} {}{}",
            if grid.is_on(f) { "off" } else { "on" },
            grid.kind(f).spec().name.to_lowercase(),
            if grid.energized(f) { "" } else { " (no power)" },
        );
    }
    for (&Led(f), mut material) in &mut led_materials {
        let state = if grid.live(f) {
            1
        } else if grid.energized(f) {
            2
        } else {
            0
        };
        material.0 = leds.0[state].clone();
    }
    for (bulb, mut material) in &mut bulbs {
        material.0 = if grid.live(bulb.fixture) {
            &bulb.lit
        } else {
            &bulb.dark
        }
        .clone();
    }
    for (light, mut visibility) in &mut lights {
        *visibility = if grid.live(light.0) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::power::{Fixture, Kind, PowerMap, Wire};

    fn fixture(kind: Kind, terminal: Vec3) -> Fixture {
        Fixture {
            kind,
            at: IVec2::ZERO,
            height: 0,
            transform: Transform::default(),
            terminals: vec![terminal],
            area: None,
        }
    }

    #[test]
    fn switching_the_transformer_off_hides_the_lamp_light() {
        let (a, b) = (Vec3::ZERO, Vec3::X);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<Interact>()
            .insert_resource(Grid::new(&PowerMap {
                fixtures: vec![
                    fixture(Kind::TransformerPole, a),
                    fixture(Kind::LampPost, b),
                ],
                wires: vec![Wire {
                    from: a,
                    to: b,
                    sag: 0.0,
                }],
                ..default()
            }))
            .init_resource::<Leds>()
            .add_systems(
                Update,
                (toggle, sync.run_if(resource_changed::<Grid>)).chain(),
            );
        let interactable = || Interactable {
            prompt: String::new(),
            centre: Vec3::ZERO,
            half_size: Vec3::ONE,
        };
        let transformer = app.world_mut().spawn((FixtureId(0), interactable())).id();
        let lamp = app
            .world_mut()
            .spawn((LampLight(1), Visibility::Hidden))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(lamp),
            Some(&Visibility::Inherited)
        );
        app.world_mut().write_message(Interact(transformer));
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(lamp),
            Some(&Visibility::Hidden)
        );
        let prompt = &app.world().get::<Interactable>(transformer).unwrap().prompt;
        assert_eq!(prompt, "Switch on transformer pole");
    }
}
