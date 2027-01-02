//! Crates: cubes of cardboard, plastic, wood and metal in three sizes, the only things in the city
//! that move when pushed. Light ones can be pushed by walking into them, most can be carried (see
//! `player/carry.rs`), and the heaviest stay where they are.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{
    DeathHeight,
    map::TILE_SIZE,
    stations::spawn::standing_box,
    zones::Kind::{self, *},
};
use crate::interaction::Interactable;

/// Heaviest crate that gives way to the player's body, in kg.
pub const PUSH_LIMIT: f32 = 20.0;
/// Heaviest crate that the player can lift, in kg.
pub const LIFT_LIMIT: f32 = 60.0;

/// Mass in kg.
pub const CRATES: [(Kind, f32); 12] = [
    (CrateCardboardSmall, 2.0),
    (CrateCardboardMedium, 8.0),
    (CrateCardboardLarge, 20.0),
    (CratePlasticSmall, 5.0),
    (CratePlasticMedium, 18.0),
    (CratePlasticLarge, 40.0),
    (CrateWoodSmall, 12.0),
    (CrateWoodMedium, 45.0),
    (CrateWoodLarge, 110.0),
    (CrateMetalSmall, 30.0),
    (CrateMetalMedium, 120.0),
    (CrateMetalLarge, 300.0),
];

/// A cube that stands on its entity's origin.
#[derive(Component, Clone, Copy, Debug)]
pub struct Crate {
    /// In kg.
    pub mass: f32,
    /// Of an edge, in metres.
    pub size: f32,
}

impl Crate {
    /// The crate with this model, if it is one.
    pub fn of(file: &str) -> Option<Self> {
        let (kind, mass) = CRATES.iter().find(|(kind, _)| kind.file() == file)?;
        Some(Self {
            mass: *mass,
            size: kind.voxels().x as f32 * TILE_SIZE / 10.0,
        })
    }

    pub fn prompt(&self) -> String {
        if self.mass <= LIFT_LIMIT {
            format!("Pick up crate, {} kg", self.mass)
        } else {
            format!("Too heavy to lift, {} kg", self.mass)
        }
    }

    /// All it needs besides a place and a model.
    pub fn body(self) -> impl Bundle {
        let size = Vec3::splat(self.size);
        (
            self,
            RigidBody::Dynamic,
            standing_box(size),
            Mass(self.mass),
            // The player weighs nothing against a body that dominates theirs.
            Dominance(i8::from(self.mass > PUSH_LIMIT)),
            // Averaged with the floor's. Against the player the lower friction of theirs counts.
            Friction::new(1.0),
            GravityScale::default(),
            TransformInterpolation,
            Interactable {
                prompt: self.prompt(),
                centre: Vec3::Y * self.size / 2.0,
                half_size: size / 2.0,
            },
        )
    }
}

pub struct CratesPlugin;

impl Plugin for CratesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            remove_fallen.run_if(resource_exists::<DeathHeight>),
        );
    }
}

/// What falls out of the city would fall forever.
fn remove_fallen(
    mut commands: Commands,
    death: Res<DeathHeight>,
    crates: Query<(Entity, &Position), With<Crate>>,
) {
    for (entity, position) in &crates {
        if position.y < death.0 {
            commands.entity(entity).despawn();
        }
    }
}
