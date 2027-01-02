//! What the zones are furnished with: voxel models from `assets/models`, built by
//! `tools/blender/zones.py`, each with one box collider. Crates are among them, see
//! [`crate::world::crates`].

use std::f32::consts::FRAC_PI_2;

use avian3d::prelude::*;
use bevy::{prelude::*, world_serialization::WorldAssetRoot};
use serde::{Deserialize, Serialize};

use super::building::Area;
use crate::{
    core::session::{GamePhase, game_start},
    rendering::fallback::FallbackBox,
    world::{
        WorldSetup,
        crates::Crate,
        map::{DIRECTIONS, HyperMap, SUBHEIGHT_SIZE, TILE_SIZE},
    },
};

/// The models' voxel, which is also one subheight.
const VOXEL: f32 = TILE_SIZE / 10.0;
/// Thickness of a wall, in half voxels.
pub(super) const WALL: i32 = 4;

/// File name, and width (x), depth (z) and height in voxels, which must match the model.
macro_rules! kinds {
    ($($kind:ident $file:literal $w:literal $d:literal $h:literal,)*) => {
        #[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[serde(rename_all = "snake_case")]
        pub enum Kind { $($kind,)* }

        impl Kind {
            #[cfg(test)]
            pub const ALL: &[Kind] = &[$(Kind::$kind,)*];

            pub const fn file(self) -> &'static str {
                match self { $(Kind::$kind => $file,)* }
            }

            /// Width, depth and height in voxels, 10 to a tile.
            pub const fn voxels(self) -> IVec3 {
                match self { $(Kind::$kind => IVec3::new($w, $d, $h),)* }
            }
        }
    };
}

kinds! {
    Desk "desk" 18 8 13,
    OfficeChair "office_chair" 6 6 11,
    FilingCabinet "filing_cabinet" 8 6 15,
    PottedPlant "potted_plant" 6 6 16,
    WaterCooler "water_cooler" 5 5 14,
    MeetingTable "meeting_table" 28 16 8,
    Copier "copier" 8 7 12,
    StorageRack "storage_rack" 30 9 40,
    Pallet "pallet" 10 10 12,
    Container "container" 24 66 28,
    Forklift "forklift" 12 26 24,
    Press "press" 18 18 30,
    Conveyor "conveyor" 10 30 9,
    RobotArm "robot_arm" 16 16 26,
    Vat "vat" 18 18 28,
    Barrels "barrels" 10 10 10,
    ControlConsole "control_console" 18 8 14,
    Turbine "turbine" 28 68 30,
    Reactor "reactor" 48 48 58,
    CoolingTower "cooling_tower" 68 68 110,
    Car "car" 18 44 16,
    Bench "bench" 18 6 9,
    Dumpster "dumpster" 18 9 13,
    VendingMachine "vending_machine" 9 8 20,
    Fountain "fountain" 50 50 24,
    Tree "tree" 18 18 44,
    Statue "statue" 28 28 42,
    FlowerPlanter "flower_planter" 18 8 8,
    CrateCardboardSmall "crate_cardboard_small" 5 5 5,
    CrateCardboardMedium "crate_cardboard_medium" 10 10 10,
    CrateCardboardLarge "crate_cardboard_large" 15 15 15,
    CratePlasticSmall "crate_plastic_small" 5 5 5,
    CratePlasticMedium "crate_plastic_medium" 10 10 10,
    CratePlasticLarge "crate_plastic_large" 15 15 15,
    CrateWoodSmall "crate_wood_small" 5 5 5,
    CrateWoodMedium "crate_wood_medium" 10 10 10,
    CrateWoodLarge "crate_wood_large" 15 15 15,
    CrateMetalSmall "crate_metal_small" 5 5 5,
    CrateMetalMedium "crate_metal_medium" 10 10 10,
    CrateMetalLarge "crate_metal_large" 15 15 15,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Furniture {
    pub kind: Kind,
    /// The lowest corner tile.
    pub at: [i32; 2],
    /// Of the floor, in subheights.
    #[serde(default)]
    pub height: i32,
    /// Quarter turns; at 0 the front looks along map +y, at 1 along +x.
    #[serde(default)]
    pub turn: i32,
}

impl Furniture {
    /// Along map x and y, in voxels.
    fn size(&self) -> IVec2 {
        let size = self.kind.voxels().truncate();
        if self.turn % 2 == 0 { size } else { size.yx() }
    }

    /// The corner tiles, both inclusive.
    pub fn tiles(&self) -> (IVec2, IVec2) {
        let low = IVec2::from(self.at);
        (low, low + (self.size() + 9) / 10 - 1)
    }

    /// The sides where a wall stands on its own tiles.
    pub fn walls(&self, map: &HyperMap) -> impl Iterator<Item = IVec2> {
        let (low, high) = self.tiles();
        DIRECTIONS.into_iter().filter(move |&side| {
            (Area { low, high }).edge(side).tiles().any(|at| {
                let tile = map.tile(at, self.height);
                tile.is_some_and(|tile| tile.has_wall(side))
            })
        })
    }

    /// Its lowest and highest corner, in half voxels: in the middle of its tiles, but pushed off
    /// the walls, which take up part of them.
    pub fn bounds(&self, map: &HyperMap) -> (IVec2, IVec2) {
        let ((low, high), size) = (self.tiles(), self.size());
        let gap = (high - low + 1) * 10 - size;
        let push: IVec2 = self
            .walls(map)
            .map(|side| -side * (WALL - gap).max(IVec2::ZERO))
            .sum();
        let middle = (low + high + 1) * 10 + push;
        (middle - size, middle + size)
    }

    fn transform(&self, map: &HyperMap) -> Transform {
        let (low, high) = self.bounds(map);
        let middle = (low + high).as_vec2() / 4.0 * VOXEL;
        let floor = self.height as f32 * SUBHEIGHT_SIZE;
        Transform::from_xyz(middle.x, floor, middle.y)
            .with_rotation(Quat::from_rotation_y(self.turn as f32 * FRAC_PI_2))
    }
}

pub struct FurniturePlugin;

impl Plugin for FurniturePlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(start, spawn.in_set(WorldSetup::Spawn));
    }
}

fn spawn(mut commands: Commands, map: Res<HyperMap>, assets: Res<AssetServer>) {
    for furniture in &map.furniture {
        let size = furniture.kind.voxels().xzy().as_vec3() * VOXEL;
        let (file, place) = (furniture.kind.file(), furniture.transform(&map));
        spawn_piece(&mut commands, &assets, file, file, size, place);
    }
}

/// A model that stands on its origin, with a box collider: fixed, or movable if it is a crate.
pub fn spawn_piece(
    commands: &mut Commands,
    assets: &AssetServer,
    name: &'static str,
    file: &str,
    size: Vec3,
    place: Transform,
) {
    let model = assets.load(GltfAssetLabel::Scene(0).from_asset(format!("models/{file}.glb")));
    let mut piece = commands.spawn((
        Name::new(name),
        DespawnOnExit(GamePhase::Playing),
        place,
        Visibility::default(),
        children![(WorldAssetRoot(model), FallbackBox(size))],
    ));
    if let Some(it) = Crate::of(file) {
        piece.insert(it.body());
    } else {
        piece.insert(RigidBody::Static).with_child((
            Collider::cuboid(size.x, size.y, size.z),
            Transform::from_xyz(0.0, size.y / 2.0, 0.0),
        ));
    }
}
