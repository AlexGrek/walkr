//! Lifts between the floors of a building: a cab like that of a station, which the player sends up
//! or down with the two buttons of its panel, or calls from a post on each floor. It runs only while
//! the main panel of its building is live, see [`super::power`]. Every floor has
//! sliding doors of its own, so nobody falls into the shaft while the cab is elsewhere.

use avian3d::prelude::*;
use bevy::{prelude::*, world_serialization::WorldAssetRoot};
use serde::{Deserialize, Serialize};

use super::{
    WorldSetup,
    map::{HyperMap, SUBHEIGHT_SIZE, SUBTILE_SIZE, TILE_SIZE},
    power::{PowerMap, grid::Grid},
    stations::{
        cab::{self, DEPTH, HEIGHT, LEAF_SIZE, Leaf, OPENING_TIME, VOXEL, WIDTH},
        spawn::{POST, POST_INSET, standing_box},
    },
};
use crate::{
    core::session::{GamePhase, game_start},
    interaction::{Interact, Interactable},
    player::{LifeState, Player},
    rendering::fallback::FallbackBox,
};

/// Metres per second.
const SPEED: f32 = 2.5;

/// A lift of the map. Its shaft is 3 tiles wide and 2 deep and lies towards +y of `front`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Lift {
    /// The tile in front of the middle of its doors, on every floor.
    pub front: [i32; 2],
    /// Heights of the floors in subheights, from the lowest up.
    pub floors: Vec<i32>,
}

impl Lift {
    /// Where the cab stands on a floor: the middle of its floor's top, its doors towards -y.
    fn stop(&self, floor: usize) -> Transform {
        let front = IVec2::from(self.front).as_vec2() + 0.5;
        let xz = (front + Vec2::Y * 1.5) * TILE_SIZE;
        Transform::from_xyz(xz.x, self.floors[floor] as f32 * SUBHEIGHT_SIZE, xz.y)
            .looking_to(Vec3::Z, Vec3::Y)
    }
}

#[derive(Component)]
struct Cab {
    lift: Lift,
    /// Index into `HyperMap::lifts`.
    index: usize,
    /// The floor where it stands or where it is going.
    floor: usize,
    /// From 0, closed, to 1, open. Only open at `floor`.
    doors: f32,
}

/// The doors of one floor.
#[derive(Component)]
struct Gate {
    cab: Entity,
    floor: usize,
}

#[derive(Component)]
struct CallPost {
    cab: Entity,
    floor: usize,
}

/// A button in the cab that sends it this many floors up.
#[derive(Component)]
struct Button(isize);

pub struct LiftsPlugin;

impl Plugin for LiftsPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(start, spawn.in_set(WorldSetup::Spawn))
            .add_systems(Update, (use_lifts, update_prompts).chain())
            // As for the stations: between the player's movement and the physics step.
            .add_systems(
                FixedPostUpdate,
                (drive, slide_gates).chain().before(PhysicsSystems::First),
            )
            .add_systems(OnEnter(LifeState::Respawning), reset);
    }
}

fn spawn(mut commands: Commands, map: Option<Res<HyperMap>>, assets: Res<AssetServer>) {
    let Some(map) = map else { return };
    // In a child, because a failed model replaces its own transform with the red block's.
    let model = |file: &str, size: Vec3| {
        let scene = GltfAssetLabel::Scene(0).from_asset(format!("models/{file}.glb"));
        (WorldAssetRoot(assets.load(scene)), FallbackBox(size))
    };
    for (index, lift) in map.lifts.iter().enumerate() {
        let mut leaves = Vec::new();
        for side in [-1.0, 1.0] {
            leaves.push(Leaf(side));
        }
        let cab = commands
            .spawn((
                Name::new("Lift"),
                DespawnOnExit(GamePhase::Playing),
                Cab {
                    lift: lift.clone(),
                    index,
                    floor: 0,
                    doors: 1.0,
                },
                lift.stop(0),
                Visibility::default(),
                RigidBody::Kinematic,
                cab::shell(),
                TransformInterpolation,
                children![model(
                    "cab_elevator",
                    Vec3::new(WIDTH, HEIGHT + VOXEL, DEPTH)
                )],
            ))
            .with_children(|parts| {
                // The upper and the lower half of the panel on the back wall.
                for (button, y) in [(1, 1.28), (-1, 1.06)] {
                    parts.spawn((
                        Button(button),
                        Transform::from_xyz(0.5, y, VOXEL - DEPTH / 2.0),
                        Visibility::default(),
                    ));
                }
                for &leaf in &leaves {
                    parts.spawn((
                        leaf,
                        leaf.pose(1.0),
                        Visibility::default(),
                        standing_box(LEAF_SIZE),
                        children![model("cab_door", LEAF_SIZE)],
                    ));
                }
            })
            .id();
        for floor in 0..lift.floors.len() {
            let stop = lift.stop(floor);
            // In the middle of the wall in front of the shaft. A leaf stands just inside the cab.
            let wall = DEPTH / 2.0 + SUBTILE_SIZE / 2.0;
            let inside = Leaf(1.0).pose(0.0).translation.z;
            let open = if floor == 0 { 1.0 } else { 0.0 };
            commands
                .spawn((
                    Name::new("Lift doors"),
                    DespawnOnExit(GamePhase::Playing),
                    Gate { cab, floor },
                    stop * Transform::from_xyz(0.0, 0.0, wall - inside),
                    Visibility::default(),
                    RigidBody::Kinematic,
                ))
                .with_children(|parts| {
                    for &leaf in &leaves {
                        parts.spawn((
                            leaf,
                            leaf.pose(open),
                            Visibility::default(),
                            standing_box(LEAF_SIZE),
                            children![model("cab_door", LEAF_SIZE)],
                        ));
                    }
                });
            // Beside the doors, with its back to the wall.
            let back = DEPTH / 2.0 + SUBTILE_SIZE + POST_INSET - POST.z / 2.0;
            commands.spawn((
                Name::new("Lift call post"),
                DespawnOnExit(GamePhase::Playing),
                CallPost { cab, floor },
                stop * Transform::from_xyz(-TILE_SIZE, 0.0, back),
                Visibility::default(),
                RigidBody::Static,
                standing_box(POST),
                children![model("call_post", POST)],
            ));
        }
    }
}

/// Moves the cabs by velocity, so that they carry the player, once their doors are shut. The doors
/// wait for a player in their way.
#[allow(clippy::type_complexity)]
fn drive(
    time: Res<Time>,
    player: Option<Single<(&Position, &mut LinearVelocity), With<Player>>>,
    mut cabs: Query<
        (
            &mut Cab,
            &Position,
            &Rotation,
            &mut LinearVelocity,
            &Children,
        ),
        Without<Player>,
    >,
    mut leaves: Query<(&Leaf, &mut Transform)>,
) {
    let dt = time.delta_secs();
    let mut player = player.map(|player| player.into_inner());
    for (mut cab, position, rotation, mut velocity, parts) in &mut cabs {
        let inside = player
            .as_ref()
            .map(|(at, _)| cab::local(position, rotation, at.0));
        let way = cab.lift.stop(cab.floor).translation - position.0;
        let arrived = way.length() < 1e-3;
        let step = dt / OPENING_TIME;
        let doors = (cab.doors + if arrived { step } else { -step }).clamp(0.0, 1.0);
        // The doors of the floor stand a wall further out than those of the cab.
        let blocked = |local: Vec3| {
            let gate = local - Vec3::Z * (SUBTILE_SIZE / 2.0 + VOXEL);
            cab::in_doorway(local, doors) || cab::in_doorway(gate, doors)
        };
        if doors != cab.doors && (arrived || !inside.is_some_and(blocked)) {
            cab.doors = doors;
        }
        velocity.0 = if cab.doors == 0.0 && !arrived {
            way.clamp_length_max(SPEED * dt) / dt
        } else {
            Vec3::ZERO
        };
        if velocity.0 != Vec3::ZERO
            && let Some((_, player)) = &mut player
            && inside.is_some_and(|local| cab::inside(local, 0.0))
        {
            player.0 = velocity.0;
        }
        for part in parts {
            if let Ok((leaf, mut transform)) = leaves.get_mut(*part) {
                transform.set_if_neq(leaf.pose(cab.doors));
            }
        }
    }
}

fn slide_gates(
    cabs: Query<(&Cab, &Position)>,
    gates: Query<(&Gate, &Children)>,
    mut leaves: Query<(&Leaf, &mut Transform)>,
) {
    for (gate, parts) in &gates {
        let Ok((cab, at)) = cabs.get(gate.cab) else {
            continue;
        };
        // Until the cab has left, `floor` may already be the next one.
        let here = (cab.lift.stop(gate.floor).translation - at.0).length() < 0.01;
        for part in parts {
            if let Ok((leaf, mut transform)) = leaves.get_mut(*part) {
                transform.set_if_neq(leaf.pose(if here { cab.doors } else { 0.0 }));
            }
        }
    }
}

/// Whether the grid feeds the lift. A cab under way still finishes its trip without power, so that
/// nobody gets stuck. Maps without a grid have nothing that could fail.
fn has_power(grid: Option<&Grid>, power: Option<&PowerMap>, cab: &Cab) -> bool {
    match (
        grid,
        power.and_then(|power| power.lift_areas.get(cab.index)),
    ) {
        (Some(grid), Some(area)) => area.is_some_and(|area| grid.area_live(area)),
        _ => true,
    }
}

fn use_lifts(
    grid: Option<Res<Grid>>,
    power: Option<Res<PowerMap>>,
    mut interacts: MessageReader<Interact>,
    posts: Query<&CallPost>,
    buttons: Query<(&Button, &ChildOf)>,
    mut cabs: Query<&mut Cab>,
) {
    for &Interact(entity) in interacts.read() {
        if let Ok(post) = posts.get(entity)
            && let Ok(mut cab) = cabs.get_mut(post.cab)
            && has_power(grid.as_deref(), power.as_deref(), &cab)
        {
            cab.floor = post.floor;
        } else if let Ok((button, parent)) = buttons.get(entity)
            && let Ok(mut cab) = cabs.get_mut(parent.parent())
            && has_power(grid.as_deref(), power.as_deref(), &cab)
            && let Some(floor) = cab.floor.checked_add_signed(button.0)
            && floor < cab.lift.floors.len()
        {
            cab.floor = floor;
        }
    }
}

/// Buttons work while the cab stands open, posts while it is elsewhere.
fn update_prompts(
    mut commands: Commands,
    grid: Option<Res<Grid>>,
    power: Option<Res<PowerMap>>,
    cabs: Query<&Cab>,
    posts: Query<(Entity, &CallPost, Option<&Interactable>)>,
    buttons: Query<(Entity, &Button, &ChildOf, Option<&Interactable>)>,
) {
    for (entity, post, shown) in &posts {
        let Ok(cab) = cabs.get(post.cab) else {
            continue;
        };
        let prompt = (cab.floor != post.floor).then(|| {
            if has_power(grid.as_deref(), power.as_deref(), cab) {
                "Call lift"
            } else {
                "Call lift (no power)"
            }
        });
        let aim = (Vec3::Y * 0.99, Vec3::splat(0.2));
        cab::offer(&mut commands, entity, shown, prompt, aim);
    }
    for (entity, button, parent, shown) in &buttons {
        let Ok(cab) = cabs.get(parent.parent()) else {
            continue;
        };
        let next = cab.floor.checked_add_signed(button.0);
        let works = cab.doors == 1.0 && next.is_some_and(|next| next < cab.lift.floors.len());
        let powered = has_power(grid.as_deref(), power.as_deref(), cab);
        let prompt = works.then_some(match (button.0 > 0, powered) {
            (true, true) => "Go up",
            (true, false) => "Go up (no power)",
            (false, true) => "Go down",
            (false, false) => "Go down (no power)",
        });
        let aim = (Vec3::ZERO, Vec3::new(0.17, 0.105, 0.08));
        cab::offer(&mut commands, entity, shown, prompt, aim);
    }
}

/// A new life starts with every cab where it was at first.
fn reset(mut cabs: Query<(&mut Cab, &mut Position, &mut Transform, &mut LinearVelocity)>) {
    for (mut cab, mut position, mut transform, mut velocity) in &mut cabs {
        cab.floor = 0;
        cab.doors = 1.0;
        *transform = cab.lift.stop(0);
        position.0 = transform.translation;
        velocity.0 = Vec3::ZERO;
    }
}

#[cfg(test)]
mod tests;
