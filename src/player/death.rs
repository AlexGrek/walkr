use avian3d::interpolation::TransformEasingSystems;
use bevy::prelude::*;

use super::{Health, Player, SpawnPoint, Stats, initial_state};
use crate::{core::session::game_is_playing, world::DeathHeight};

pub(super) fn plugin(app: &mut App) {
    app.init_state::<LifeState>().add_systems(
        FixedFirst,
        die_or_respawn
            .run_if(game_is_playing)
            // Interpolation of this tick then starts at the spawn point, not in the void.
            .after(TransformEasingSystems::Reset)
            .before(TransformEasingSystems::UpdateStart),
    );
}

/// Running out of [`Health`] or falling below [`DeathHeight`] makes the player `Dead`. Whoever
/// sets `Respawning` brings them back: the next fixed tick resets the player and makes them
/// `Alive`.
#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum LifeState {
    #[default]
    Alive,
    Dead,
    Respawning,
}

/// Exclusive, so the reset lands before interpolation starts, not at the next command flush.
fn die_or_respawn(world: &mut World) {
    let death_height = world.get_resource::<DeathHeight>().map(|d| d.0);
    let mut player = world.query_filtered::<(Entity, &Transform), With<Player>>();
    let (player, transform) = player.single(world).unwrap();
    let position = transform.translation;
    let next = match *world.resource::<State<LifeState>>().get() {
        LifeState::Alive if death_height.is_some_and(|y| position.y < y) => {
            info!("Player fell to their death at {position}");
            world.get_mut::<Health>(player).unwrap().current = 0.0;
            LifeState::Dead
        }
        LifeState::Respawning => {
            let spawn = world
                .get_resource::<SpawnPoint>()
                .copied()
                .unwrap_or_default();
            let stats = *world.resource::<Stats>();
            world
                .entity_mut(player)
                .insert(initial_state(spawn, &stats));
            LifeState::Alive
        }
        _ => return,
    };
    world.resource_mut::<NextState<LifeState>>().set(next);
}
