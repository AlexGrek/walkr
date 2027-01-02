//! A station's cab: a kinematic body that travels between its dock and where it waits away, with
//! two sliding doors that open only at the dock. A player inside a moving cab rides along.

use std::f32::consts::PI;

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{CAB_DEPTH, CAB_WIDTH, Kind, Station};
use crate::{
    interaction::{Interact, Interactable},
    objective::{LevelExited, Objective},
    player::{Player, RADIUS, SpawnPoint},
    world::map::TILE_SIZE,
};

/// The models' voxel.
pub(in crate::world) const VOXEL: f32 = TILE_SIZE / 10.0;
pub(in crate::world) const WIDTH: f32 = CAB_WIDTH as f32 * TILE_SIZE;
pub(in crate::world) const DEPTH: f32 = CAB_DEPTH as f32 * TILE_SIZE;
/// Of the walls, from the floor's top to the roof's underside.
pub(in crate::world) const HEIGHT: f32 = 28.0 * VOXEL;
const DOOR_HEIGHT: f32 = 26.0 * VOXEL;
/// Half the doorway's width.
pub(in crate::world) const LEAF: f32 = 7.0 * VOXEL;
pub(in crate::world) const LEAF_SIZE: Vec3 = Vec3::new(LEAF, DOOR_HEIGHT, VOXEL);
/// Of the leaves' middle: one voxel inside the front wall.
const LEAF_Z: f32 = DEPTH / 2.0 - 1.5 * VOXEL;
/// Seconds of a trip between dock and away.
const TRAVEL_TIME: f32 = 4.0;
/// Seconds to open or close the doors.
pub(in crate::world) const OPENING_TIME: f32 = 0.8;
/// How deep the player may press into a leaf before it counts as blocked.
const SLACK: f32 = 0.03;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Waiting out of sight, doors closed.
    Away,
    Arriving,
    /// At the dock; the doors open.
    Docked,
    /// At the dock, closing the doors to depart with the player.
    Leaving,
    /// Taking the player away; `LevelExited` follows.
    Departing,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Cab {
    pub station: Station,
    pub phase: Phase,
    /// How far the current trip has got, from 0 to 1.
    trip: f32,
    /// From 0, closed, to 1, open.
    pub doors: f32,
}

impl Cab {
    pub(super) fn new(station: Station, docked: bool) -> Self {
        Self {
            station,
            phase: if docked { Phase::Docked } else { Phase::Away },
            trip: 0.0,
            doors: if docked { 1.0 } else { 0.0 },
        }
    }

    /// Where the cab belongs now, as an offset from the dock.
    fn offset(&self) -> Vec3 {
        let eased = smoothstep(self.trip);
        self.station.away
            * match self.phase {
                Phase::Away => 1.0,
                Phase::Arriving => 1.0 - eased,
                Phase::Docked | Phase::Leaving => 0.0,
                Phase::Departing => eased,
            }
    }
}

fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// The cab that brings the player: the first station's.
#[derive(Component)]
pub(super) struct Arrival;

/// Calls this cab.
#[derive(Component)]
pub(super) struct CallPost(pub Entity);

/// A door leaf on the left (-1) or right (1) of the doorway. Its origin is at the middle of its foot.
#[derive(Component, Clone, Copy)]
pub(in crate::world) struct Leaf(pub f32);

impl Leaf {
    pub(in crate::world) fn pose(self, doors: f32) -> Transform {
        let side = self.0;
        Transform::from_xyz(side * (LEAF / 2.0 + smoothstep(doors) * LEAF), 0.0, LEAF_Z)
            // The model is a left leaf.
            .with_rotation(Quat::from_rotation_y(if side > 0.0 { PI } else { 0.0 }))
    }
}

/// Floor, roof, back, sides, the two front pieces beside the doorway and the lintel above it, in
/// the frame of the floor's top: x along the doorway, +z out of it.
pub(in crate::world) fn shell() -> Collider {
    let (w, d, h, v) = (WIDTH, DEPTH, HEIGHT, VOXEL);
    let piece = (w - 2.0 * LEAF) / 2.0;
    let front = d / 2.0 - v / 2.0;
    let boxes = [
        (Vec3::new(w, v, d), Vec3::Y * -v / 2.0),
        (Vec3::new(w, v, d), Vec3::Y * (h + v / 2.0)),
        (Vec3::new(w, h, v), Vec3::new(0.0, h / 2.0, -front)),
        (
            Vec3::new(v, h, d),
            Vec3::new(v / 2.0 - w / 2.0, h / 2.0, 0.0),
        ),
        (
            Vec3::new(v, h, d),
            Vec3::new(w / 2.0 - v / 2.0, h / 2.0, 0.0),
        ),
        (
            Vec3::new(piece, h, v),
            Vec3::new(-LEAF - piece / 2.0, h / 2.0, front),
        ),
        (
            Vec3::new(piece, h, v),
            Vec3::new(LEAF + piece / 2.0, h / 2.0, front),
        ),
        (
            Vec3::new(2.0 * LEAF, h - DOOR_HEIGHT, v),
            Vec3::new(0.0, (h + DOOR_HEIGHT) / 2.0, front),
        ),
    ];
    Collider::compound(
        boxes
            .map(|(size, at)| (at, Quat::IDENTITY, Collider::cuboid(size.x, size.y, size.z)))
            .into(),
    )
}

/// `point` in the frame of the cab at `position`.
pub(in crate::world) fn local(position: &Position, rotation: &Rotation, point: Vec3) -> Vec3 {
    rotation.0.inverse() * (point - position.0)
}

/// Whether a point in the cab's frame is inside, behind the closed doors, at least `margin` from
/// the walls.
pub(in crate::world) fn inside(local: Vec3, margin: f32) -> bool {
    local.x.abs() <= WIDTH / 2.0 - VOXEL - margin
        && (-DEPTH / 2.0 + VOXEL + margin..=LEAF_Z - VOXEL / 2.0 - margin).contains(&local.z)
        && (0.0..HEIGHT).contains(&local.y)
}

/// Whether the player's capsule, centred at `local`, is wholly inside.
fn aboard(local: Vec3) -> bool {
    inside(local, RADIUS - SLACK)
}

/// Whether leaves open this far would close onto the player's capsule centred at `local`.
pub(in crate::world) fn in_doorway(local: Vec3, doors: f32) -> bool {
    let reach = RADIUS - SLACK;
    let inner = smoothstep(doors) * LEAF;
    (local.z - LEAF_Z).abs() < VOXEL / 2.0 + reach
        && (inner - reach..inner + LEAF + reach).contains(&local.x.abs())
        && (0.0..HEIGHT).contains(&local.y)
}

/// Puts the new player in the arrival cab, which then brings them to the dock.
pub(super) fn bring_player(
    spawn: Option<Res<SpawnPoint>>,
    player: Option<Single<(&mut Position, &mut Transform), Added<Player>>>,
    cab: Option<Single<&mut Cab, With<Arrival>>>,
) {
    let (Some(player), Some(mut cab)) = (player, cab) else {
        return;
    };
    let (mut position, mut transform) = player.into_inner();
    let spawn = spawn.map_or_else(SpawnPoint::default, |spawn| *spawn);
    position.0 = spawn.position + cab.station.away;
    transform.translation = position.0;
    cab.phase = Phase::Arriving;
}

/// Drives each cab along its timeline by velocity, not by teleporting, so that it carries the
/// player standing on its floor.
pub(super) fn move_cabs(
    time: Res<Time>,
    mut cabs: Query<(&mut Cab, &Position, &mut LinearVelocity)>,
    mut exited: MessageWriter<LevelExited>,
) {
    let dt = time.delta_secs();
    for (mut cab, position, mut velocity) in &mut cabs {
        if matches!(cab.phase, Phase::Arriving | Phase::Departing) {
            cab.trip = (cab.trip + dt / TRAVEL_TIME).min(1.0);
        }
        let target = cab.station.dock().translation + cab.offset();
        velocity.0 = (target - position.0) / dt;
        if cab.trip == 1.0 {
            cab.trip = 0.0;
            cab.phase = if cab.phase == Phase::Departing {
                exited.write(LevelExited);
                Phase::Away
            } else {
                Phase::Docked
            };
        }
    }
}

/// Opens the doors at the dock and closes them otherwise, waiting for a player in their way. A
/// leaving cab departs once they are shut, or opens again if the player stepped out.
pub(super) fn move_doors(
    time: Res<Time>,
    player: Option<Single<&Position, With<Player>>>,
    mut cabs: Query<(&mut Cab, &Position, &Rotation, &Children), Without<Player>>,
    mut leaves: Query<(&Leaf, &mut Transform)>,
) {
    let step = time.delta_secs() / OPENING_TIME;
    for (mut cab, position, rotation, parts) in &mut cabs {
        let player = player
            .as_ref()
            .map(|player| local(position, rotation, player.0));
        let target = if cab.phase == Phase::Docked { 1.0 } else { 0.0 };
        let next = cab.doors + (target - cab.doors).clamp(-step, step);
        if next > cab.doors || !player.is_some_and(|player| in_doorway(player, next)) {
            cab.doors = next;
        }
        if cab.phase == Phase::Leaving && cab.doors == 0.0 {
            cab.phase = if player.is_some_and(|player| inside(player, 0.0)) {
                Phase::Departing
            } else {
                Phase::Docked
            };
        }
        for part in parts {
            if let Ok((leaf, mut transform)) = leaves.get_mut(*part) {
                transform.set_if_neq(leaf.pose(cab.doors));
            }
        }
    }
}

/// A player inside a moving cab moves with it, whatever the input asked; they can still look
/// around. Gravity stays on: the floor holds them.
pub(super) fn carry_player(
    cabs: Query<(&Cab, &Position, &Rotation, &LinearVelocity), Without<Player>>,
    player: Option<Single<(&Position, &mut LinearVelocity), With<Player>>>,
) {
    let Some(player) = player else {
        return;
    };
    let (at, mut velocity) = player.into_inner();
    for (cab, position, rotation, cab_velocity) in &cabs {
        let moving = matches!(cab.phase, Phase::Arriving | Phase::Departing);
        if moving && inside(local(position, rotation, at.0), 0.0) {
            velocity.0 = cab_velocity.0;
        }
    }
}

/// Call posts call their cab; a cab's panel makes it leave once the objective is done and the
/// player is aboard.
pub(super) fn use_stations(
    mut interacts: MessageReader<Interact>,
    objective: Res<Objective>,
    posts: Query<&CallPost>,
    player: Option<Single<&Position, With<Player>>>,
    mut cabs: Query<(&mut Cab, &Position, &Rotation), Without<Player>>,
) {
    for &Interact(entity) in interacts.read() {
        let post = posts.get(entity).ok();
        let Ok((mut cab, position, rotation)) = cabs.get_mut(post.map_or(entity, |post| post.0))
        else {
            continue;
        };
        if post.is_some() {
            if cab.phase == Phase::Away {
                cab.phase = Phase::Arriving;
            }
        } else if cab.phase == Phase::Docked
            && objective.hacked
            && player
                .as_ref()
                .is_some_and(|player| aboard(local(position, rotation, player.0)))
        {
            cab.phase = Phase::Leaving;
        }
    }
}

/// Of a call post's panel and a cab's control panel, in their local frames: centre and half size.
const POST_AIM: (Vec3, Vec3) = (Vec3::new(0.0, 0.99, 0.0), Vec3::new(0.2, 0.2, 0.2));
const PANEL_AIM: (Vec3, Vec3) = (
    Vec3::new(0.5, 1.17, -DEPTH / 2.0 + VOXEL),
    Vec3::new(0.17, 0.21, 0.08),
);

/// A call post can be used only while its cab is away, a cab's panel only while it is docked.
#[allow(clippy::type_complexity)]
pub(super) fn update_prompts(
    mut commands: Commands,
    objective: Res<Objective>,
    player: Option<Single<&Position, With<Player>>>,
    cabs: Query<(Entity, &Cab, &Position, &Rotation, Option<&Interactable>), Without<Player>>,
    posts: Query<(Entity, &CallPost, Option<&Interactable>)>,
) {
    for (entity, post, shown) in &posts {
        let Ok((_, cab, ..)) = cabs.get(post.0) else {
            continue;
        };
        let prompt = (cab.phase == Phase::Away).then_some(match cab.station.kind {
            Kind::Elevator => "Call elevator",
            Kind::Monorail => "Call monorail",
        });
        offer(&mut commands, entity, shown, prompt, POST_AIM);
    }
    for (entity, cab, position, rotation, shown) in &cabs {
        let prompt = (cab.phase == Phase::Docked).then(|| {
            if !objective.hacked {
                "Hack the central server first"
            } else if player
                .as_ref()
                .is_some_and(|player| aboard(local(position, rotation, player.0)))
            {
                "Leave"
            } else {
                "Step inside to leave"
            }
        });
        offer(&mut commands, entity, shown, prompt, PANEL_AIM);
    }
}

/// Makes `entity` interactable with `prompt`, or not at all without one.
pub(in crate::world) fn offer(
    commands: &mut Commands,
    entity: Entity,
    shown: Option<&Interactable>,
    prompt: Option<&str>,
    (centre, half_size): (Vec3, Vec3),
) {
    match prompt {
        Some(prompt) if shown.is_none_or(|shown| shown.prompt != prompt) => {
            commands.entity(entity).insert(Interactable {
                prompt: prompt.into(),
                centre,
                half_size,
            });
        }
        None if shown.is_some() => {
            commands.entity(entity).remove::<Interactable>();
        }
        _ => {}
    }
}

/// The player respawns at the dock of the arrival cab, so it waits there, open.
#[allow(clippy::type_complexity)]
pub(super) fn dock_arrival(
    cab: Option<
        Single<(&mut Cab, &mut Position, &mut Transform, &mut LinearVelocity), With<Arrival>>,
    >,
) {
    let Some(cab) = cab else {
        return;
    };
    let (mut cab, mut position, mut transform, mut velocity) = cab.into_inner();
    *cab = Cab::new(cab.station, true);
    *transform = cab.station.dock();
    position.0 = transform.translation;
    velocity.0 = Vec3::ZERO;
}
