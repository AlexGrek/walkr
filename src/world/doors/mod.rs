//! Doors in the doorways of rooms. F or an enemy on its way opens one; each of its moving parts is
//! a [`Panel`] posed from how far the door is open. A door that would run into the player waits.

use std::f32::consts::FRAC_PI_2;

use avian3d::prelude::*;
use bevy::{math::Affine2, prelude::*, world_serialization::WorldAssetRoot};

use super::{
    WorldConfig, WorldSetup,
    map::{Doorway, HyperMap, SUBHEIGHT_SIZE, SUBTILE_SIZE, TILE_SIZE, WALL_HEIGHT, WallMaterial},
    material::{VOXELS, surface},
};
use crate::{
    core::session::{GamePhase, game_start},
    interaction::{Interact, Interactable},
    player::Player,
    rendering::{fallback::FallbackBox, palette::CityPalette},
};

/// How a door opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motion {
    /// Two leaves that swing away from the player, so they never stop an enemy's door.
    Swing,
    /// Two leaves that slide into the walls beside the doorway.
    Slide,
    /// Slats that rise into the lintel.
    Roll,
}

/// A door model in `assets/models`: one leaf, or for `Roll` one slat.
pub struct Model {
    pub file: &'static str,
    motion: Motion,
}

const fn model(file: &'static str, motion: Motion) -> Model {
    Model { file, motion }
}

/// Every city uses 2 to 4 of them.
pub const MODELS: [Model; 12] = [
    model("door_planks", Motion::Swing),
    model("door_panelled", Motion::Swing),
    model("door_porthole", Motion::Swing),
    model("door_office", Motion::Swing),
    model("door_steel", Motion::Swing),
    model("door_blast", Motion::Slide),
    model("door_lift", Motion::Slide),
    model("door_glass", Motion::Slide),
    model("door_paper", Motion::Slide),
    model("door_roller", Motion::Roll),
    model("door_garage", Motion::Roll),
    model("door_grille", Motion::Roll),
];

const LINTEL: f32 = 4.0 * SUBHEIGHT_SIZE;
/// Of the opening below the lintel.
const HEIGHT: f32 = WALL_HEIGHT as f32 * SUBHEIGHT_SIZE - LINTEL;
/// Half the width of the opening, and the width of a leaf.
const LEAF: f32 = TILE_SIZE;
const THICKNESS: f32 = SUBTILE_SIZE / 2.0;
const SLATS: i32 = 13;
/// Of an open sliding leaf that stays in view, which keeps it from flickering against the wall's end.
const LIP: f32 = 0.04;
/// Seconds to open or close.
const OPENING_TIME: f32 = 0.8;
/// How deep the player may press into a panel before it counts as blocked.
const SLACK: f32 = 0.03;

/// Stands in the middle of the doorway's floor, in the line of the wall: x along it, +z outwards.
#[derive(Component)]
pub struct Door {
    pub way: Doorway,
    open: bool,
    /// From 0, closed, to 1, open.
    progress: f32,
    /// Where swinging leaves go: 1 into the room, -1 out of it.
    swing: f32,
}

impl Door {
    fn new(way: Doorway) -> Self {
        Self {
            way,
            open: false,
            progress: 0.0,
            swing: 1.0,
        }
    }

    pub fn is_passable(&self) -> bool {
        self.open && self.progress == 1.0
    }

    pub fn open(&mut self) {
        self.open = true;
    }
}

impl Doorway {
    /// Whether its leaves stand in the way beside it when open.
    pub fn swings(&self) -> bool {
        MODELS[self.model].motion == Motion::Swing
    }
}

/// A moving part of its parent [`Door`]. Its origin is at the middle of its foot.
#[derive(Component, Clone, Copy)]
pub enum Panel {
    /// On the left (-1) or right (1) of the doorway.
    Swing(f32),
    Slide(f32),
    /// At this height when closed. Only for show; the `Curtain` is the collider.
    Slat(f32),
    Curtain,
}

impl Panel {
    fn size(self) -> Vec3 {
        match self {
            Panel::Swing(_) | Panel::Slide(_) => Vec3::new(LEAF, HEIGHT, THICKNESS),
            Panel::Slat(_) => Vec3::new(2.0 * LEAF, HEIGHT / SLATS as f32, THICKNESS),
            Panel::Curtain => Vec3::new(2.0 * LEAF, HEIGHT, THICKNESS),
        }
    }

    fn pose(self, door: &Door) -> Transform {
        let open = door.progress * door.progress * (3.0 - 2.0 * door.progress);
        // The models are left leaves, and look the same from behind.
        let mirrored =
            |side: f32| Quat::from_rotation_y(if side > 0.0 { FRAC_PI_2 * 2.0 } else { 0.0 });
        match self {
            Panel::Swing(side) => {
                let turn = Quat::from_rotation_y(-side * door.swing * open * FRAC_PI_2);
                // Open, it stands within the doorway, not half in what is beside it.
                let hinge = LEAF - open * THICKNESS / 2.0;
                Transform::from_translation(
                    Vec3::X * side * hinge + turn * (Vec3::NEG_X * side * LEAF / 2.0),
                )
                .with_rotation(turn * mirrored(side))
            }
            Panel::Slide(side) => {
                Transform::from_xyz(side * (LEAF / 2.0 + open * (LEAF - LIP)), 0.0, 0.0)
                    .with_rotation(mirrored(side))
            }
            Panel::Slat(height) => {
                // All end up inside the lintel, clear of its underside and, as seen through a glass
                // wall, of its ends.
                let hidden = HEIGHT + LINTEL / 4.0;
                Transform::from_xyz(0.0, (height + open * hidden).min(hidden), 0.0)
                    .with_scale(Vec3::new(1.0 - 0.01 * open, 1.0, 1.0))
            }
            Panel::Curtain => Transform::from_xyz(0.0, open * HEIGHT, 0.0)
                // Never quite flat: a collider needs some height.
                .with_scale(Vec3::new(1.0, (1.0 - open).max(0.01), 1.0)),
        }
    }
}

/// A box standing on the origin.
fn standing_box(size: Vec3) -> Collider {
    let middle = Vec3::Y * size.y / 2.0;
    Collider::compound(vec![(
        middle,
        Quat::IDENTITY,
        Collider::cuboid(size.x, size.y, size.z),
    )])
}

pub struct DoorsPlugin;

impl Plugin for DoorsPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(start, spawn_doors.in_set(WorldSetup::Spawn))
            .add_systems(Update, (toggle, update_prompts).chain())
            .add_systems(FixedUpdate, move_doors);
    }
}

fn spawn_doors(
    mut commands: Commands,
    map: Res<HyperMap>,
    config: Res<WorldConfig>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let lintel = Vec3::new(2.0 * LEAF, LINTEL, SUBTILE_SIZE);
    let lintel_mesh = meshes.add(Cuboid::from_size(lintel));
    let tint = CityPalette::from_seed(config.seed).surface_tint();
    let lintel_material = materials.add(StandardMaterial {
        // The texture spans many voxels; show only as many as the lintel has.
        uv_transform: Affine2::from_scale(lintel.xy() / (SUBTILE_SIZE * VOXELS as f32)),
        ..surface(Some(WallMaterial::Metal), tint, &mut images)
    });

    for &way in &map.doors {
        let Model { file, motion } = MODELS[way.model];
        let model = assets.load(GltfAssetLabel::Scene(0).from_asset(format!("models/{file}.glb")));
        let door = Door::new(way);
        let [first, last] = way.tiles().map(|at| at.as_vec2() + 0.5);
        // The wall is the outermost row of subtiles.
        let inset = (TILE_SIZE - SUBTILE_SIZE) / 2.0;
        let middle = (first + last) / 2.0 * TILE_SIZE + way.side.as_vec2() * inset;
        let floor = way.height as f32 * SUBHEIGHT_SIZE;
        let panels: Vec<Panel> = match motion {
            Motion::Swing => [-1.0, 1.0].map(Panel::Swing).into(),
            Motion::Slide => [-1.0, 1.0].map(Panel::Slide).into(),
            Motion::Roll => (0..SLATS)
                .map(|i| Panel::Slat(i as f32 * HEIGHT / SLATS as f32))
                .chain([Panel::Curtain])
                .collect(),
        };
        let poses: Vec<_> = panels.iter().map(|panel| panel.pose(&door)).collect();
        commands
            .spawn((
                Name::new("Door"),
                DespawnOnExit(GamePhase::Playing),
                door,
                Transform::from_xyz(middle.x, floor, middle.y).with_rotation(
                    Quat::from_rotation_y((way.side.x as f32).atan2(way.side.y as f32)),
                ),
                Visibility::default(),
                Interactable {
                    prompt: String::new(),
                    centre: Vec3::Y * HEIGHT / 2.0,
                    half_size: Vec3::new(LEAF, HEIGHT / 2.0, SUBTILE_SIZE / 2.0),
                },
            ))
            .with_children(|parts| {
                parts.spawn((
                    Name::new("Lintel"),
                    RigidBody::Static,
                    Collider::cuboid(lintel.x, lintel.y, lintel.z),
                    Transform::from_xyz(0.0, HEIGHT + LINTEL / 2.0, 0.0),
                    Mesh3d(lintel_mesh.clone()),
                    MeshMaterial3d(lintel_material.clone()),
                ));
                for (panel, pose) in panels.into_iter().zip(poses) {
                    let mut part =
                        parts.spawn((panel, pose, TransformInterpolation, Visibility::default()));
                    if !matches!(panel, Panel::Slat(_)) {
                        part.insert((RigidBody::Kinematic, standing_box(panel.size())));
                    }
                    if !matches!(panel, Panel::Curtain) {
                        part.with_child((WorldAssetRoot(model.clone()), FallbackBox(panel.size())));
                    }
                }
            });
    }
}

fn toggle(mut interacts: MessageReader<Interact>, mut doors: Query<&mut Door>) {
    for Interact(entity) in interacts.read() {
        if let Ok(mut door) = doors.get_mut(*entity) {
            door.open = !door.open;
        }
    }
}

fn update_prompts(mut doors: Query<(&Door, &mut Interactable), Changed<Door>>) {
    for (door, mut interactable) in &mut doors {
        let verb = if door.open { "Close" } else { "Open" };
        interactable.prompt = format!("{verb} door");
    }
}

fn move_doors(
    time: Res<Time>,
    spatial: SpatialQuery,
    player: Option<Single<(Entity, &Position), With<Player>>>,
    mut doors: Query<(&mut Door, &GlobalTransform, &Children)>,
    mut panels: Query<(&Panel, &mut Transform)>,
) {
    let player = player.map(|player| player.into_inner());
    for (mut door, place, parts) in &mut doors {
        let target = if door.open { 1.0 } else { 0.0 };
        if door.progress == target {
            continue;
        }
        if door.progress == 0.0
            && let Some((_, body)) = player
        {
            let outside = place.affine().inverse().transform_point3(body.0).z > 0.0;
            door.swing = if outside { 1.0 } else { -1.0 };
        }
        let before = door.progress;
        let step = time.delta_secs() / OPENING_TIME;
        door.progress += (target - before).clamp(-step, step);

        let blocked = player.is_some_and(|(player, _)| {
            parts
                .iter()
                .filter_map(|part| panels.get(part).ok())
                .any(|(panel, _)| {
                    if matches!(panel, Panel::Slat(_)) {
                        return false;
                    }
                    let pose = panel.pose(&door);
                    let size = panel.size() * pose.scale - 2.0 * SLACK;
                    if size.min_element() <= 0.0 {
                        return false;
                    }
                    let middle = pose.transform_point(Vec3::Y * panel.size().y / 2.0);
                    spatial
                        .shape_intersections(
                            &Collider::cuboid(size.x, size.y, size.z),
                            place.transform_point(middle),
                            place.rotation() * pose.rotation,
                            &SpatialQueryFilter::default(),
                        )
                        .contains(&player)
                })
        });
        if blocked {
            door.progress = before;
            continue;
        }
        // The lintel is a part too, but no panel.
        for part in parts {
            if let Ok((panel, mut transform)) = panels.get_mut(*part) {
                *transform = panel.pose(&door);
            }
        }
    }
}

#[cfg(test)]
mod tests;
