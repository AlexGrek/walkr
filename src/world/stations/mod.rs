//! Where the player arrives and leaves: elevators and monorail cabs docked at the rims of squares,
//! and the central server that the player must hack before leaving. The player arrives in the cab
//! of the first station and may leave by any of them.

pub(super) mod cab;
pub(super) mod generator;
pub(super) mod spawn;
#[cfg(test)]
mod tests;

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{
    WorldSetup,
    map::{SUBHEIGHT_SIZE, TILE_SIZE},
};
use crate::{core::session::game_start, player::LifeState};

pub struct StationsPlugin;

impl Plugin for StationsPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(
            start,
            spawn::spawn_stations
                .in_set(WorldSetup::Spawn)
                .run_if(resource_exists::<Stations>),
        )
        .add_systems(Update, (cab::use_stations, cab::update_prompts).chain())
        // After the player's movement in `FixedUpdate`, so that a ride overrides the velocity it
        // set, and before the physics step, which then moves cab and player alike.
        .add_systems(
            FixedPostUpdate,
            (
                cab::bring_player,
                cab::move_cabs,
                cab::move_doors,
                cab::carry_player,
            )
                .chain()
                .before(PhysicsSystems::First),
        )
        .add_systems(OnEnter(LifeState::Respawning), cab::dock_arrival);
    }
}

/// The cab's footprint in tiles: along the rim, and out from it.
pub const CAB_WIDTH: i32 = 3;
pub const CAB_DEPTH: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Runs up and down a shaft that reaches past the city's top and bottom.
    Elevator,
    /// Hangs from a rail along the rim. Only in floating cities, where nothing needs support.
    Monorail,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    pub kind: Kind,
    /// The rim tile in front of the middle of the cab's doorway.
    pub front: IVec2,
    /// One of `DIRECTIONS`: from the rim out towards the cab.
    pub out: IVec2,
    /// Of the rim's surface and the cab's floor, in subheights.
    pub height: i32,
    /// Where the cab waits out of sight, as an offset from the dock in metres: straight up or down
    /// for an elevator, along the rim for a monorail.
    pub away: Vec3,
    /// Bottom and top of an elevator's shaft, in subheights. Unused for a monorail.
    pub shaft: (i32, i32),
    /// Whether the cab waits at the dock when the level starts; otherwise it must be called. The
    /// first station's cab always arrives with the player.
    pub docked: bool,
}

impl Station {
    /// Where the docked cab stands: the middle of its floor's top face, turned so that its local +Z
    /// (the doorway) faces the square.
    pub fn dock(&self) -> Transform {
        let out = self.out.as_vec2();
        let centre = self.front.as_vec2() + Vec2::splat(0.5) + out * (0.5 + CAB_DEPTH as f32 / 2.0);
        let xz = centre * TILE_SIZE;
        Transform::from_xyz(xz.x, self.height as f32 * SUBHEIGHT_SIZE, xz.y)
            .looking_to(Vec3::new(out.x, 0.0, out.y), Vec3::Y)
    }
}

/// The stations and the server of a generated city. Maps from `--map` have them only with the
/// `stations` extra.
#[derive(Resource, Clone, Debug, Default)]
pub struct Stations {
    /// The player arrives at the first.
    pub list: Vec<Station>,
    /// The central server's tile and its surface height in subheights.
    pub server: Option<(IVec2, i32)>,
}
