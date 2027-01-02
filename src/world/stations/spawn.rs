//! Spawns each station: its cab, and the shaft or rail and the call post that stay put.

use avian3d::prelude::*;
use bevy::{prelude::*, world_serialization::WorldAssetRoot};

use super::{
    Kind, Stations,
    cab::{self, Arrival, Cab, CallPost, Leaf},
};
use crate::{
    core::session::GamePhase,
    rendering::fallback::FallbackBox,
    world::map::{LAYER_HEIGHT, SUBHEIGHT_SIZE, SUBHEIGHTS, TILE_SIZE},
};

/// Of the call post: width, height and depth.
pub(in crate::world) const POST: Vec3 = Vec3::new(0.36, 1.17, 0.27);
/// From the outer edge of its tile to the post's middle.
pub(in crate::world) const POST_INSET: f32 = 0.25;
/// From the floor's top to the bottom of a monorail's rail.
const RAIL_HEIGHT: f32 = 2.97;
const RAIL_SEGMENT: f32 = 0.9;
/// How far a rail reaches past either end of the cab's path.
const RAIL_OVERHANG: f32 = 2.0;

/// A box standing on the origin.
pub(in crate::world) fn standing_box(size: Vec3) -> Collider {
    Collider::compound(vec![(
        Vec3::Y * size.y / 2.0,
        Quat::IDENTITY,
        Collider::cuboid(size.x, size.y, size.z),
    )])
}

pub(super) fn spawn_stations(
    mut commands: Commands,
    stations: Res<Stations>,
    assets: Res<AssetServer>,
) {
    // In a child, because a failed model replaces its own transform with the red block's.
    let model = |file: &str, size: Vec3| {
        let scene = GltfAssetLabel::Scene(0).from_asset(format!("models/{file}.glb"));
        (WorldAssetRoot(assets.load(scene)), FallbackBox(size))
    };
    for (index, station) in stations.list.iter().enumerate() {
        let dock = station.dock();
        // The first brings the player, so it starts away even if docked.
        let docked = station.docked && index > 0;

        match station.kind {
            Kind::Elevator => {
                for height in (station.shaft.0..station.shaft.1).step_by(SUBHEIGHTS as usize) {
                    let place = dock
                        .with_translation(dock.translation.with_y(height as f32 * SUBHEIGHT_SIZE));
                    commands.spawn((
                        Name::new("Elevator shaft"),
                        DespawnOnExit(GamePhase::Playing),
                        place,
                        Visibility::default(),
                        children![model("elevator_shaft", Vec3::new(0.1, LAYER_HEIGHT, 0.1))],
                    ));
                }
            }
            Kind::Monorail => {
                let length = station.away.length() + cab::WIDTH + 2.0 * RAIL_OVERHANG;
                let along = station.away.normalize_or(dock.right().into());
                let first = -cab::WIDTH / 2.0 - RAIL_OVERHANG + RAIL_SEGMENT / 2.0;
                for i in 0..(length / RAIL_SEGMENT).ceil() as i32 {
                    let at = dock.translation
                        + Vec3::Y * RAIL_HEIGHT
                        + along * (first + i as f32 * RAIL_SEGMENT);
                    commands.spawn((
                        Name::new("Monorail rail"),
                        DespawnOnExit(GamePhase::Playing),
                        dock.with_translation(at),
                        Visibility::default(),
                        children![model("monorail_rail", Vec3::new(RAIL_SEGMENT, 0.1, 0.1))],
                    ));
                }
            }
        }

        let (file, name) = match station.kind {
            Kind::Elevator => ("cab_elevator", "Elevator cab"),
            Kind::Monorail => ("cab_monorail", "Monorail cab"),
        };
        let cab = Cab::new(*station, docked);
        let start = if docked {
            dock
        } else {
            dock.with_translation(dock.translation + station.away)
        };
        let mut body = commands.spawn((
            Name::new(name),
            DespawnOnExit(GamePhase::Playing),
            cab,
            start,
            Visibility::default(),
            RigidBody::Kinematic,
            cab::shell(),
            TransformInterpolation,
        ));
        body.with_children(|parts| {
            let outside = Vec3::new(cab::WIDTH, cab::HEIGHT + cab::VOXEL, cab::DEPTH);
            // A little above and around the ground that it stands in, or they would flicker.
            parts.spawn((
                model(file, outside),
                Transform::from_xyz(0.0, 0.003, 0.0).with_scale(Vec3::splat(1.002)),
            ));
            for leaf in [-1.0, 1.0].map(Leaf) {
                parts.spawn((
                    leaf,
                    leaf.pose(cab.doors),
                    Visibility::default(),
                    standing_box(cab::LEAF_SIZE),
                    children![model("cab_door", cab::LEAF_SIZE)],
                ));
            }
        });
        if index == 0 {
            body.insert(Arrival);
        }
        let cab = body.id();

        let tile = station.front - station.out.perp();
        let out = station.out.as_vec2();
        let xz = (tile.as_vec2() + 0.5) * TILE_SIZE + out * (TILE_SIZE / 2.0 - POST_INSET);
        commands.spawn((
            Name::new("Call post"),
            DespawnOnExit(GamePhase::Playing),
            CallPost(cab),
            // Facing the square, as the cab's doorway does.
            dock.with_translation(Vec3::new(xz.x, dock.translation.y, xz.y)),
            Visibility::default(),
            RigidBody::Static,
            standing_box(POST),
            children![model("call_post", POST)],
        ));
    }
}
