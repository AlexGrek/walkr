//! Builder's hoists: open platforms on a mast that carry the player, and crates, from one floor to
//! the next. A button on the platform sends it up or down, and a post at either end calls it. They
//! have a motor of their own, so they run without the power grid.
//!
//! There are no doors: the way down is open, and a platform stops above whatever is under it.

use std::f32::consts::{FRAC_PI_2, PI};

use avian3d::prelude::*;
use bevy::{prelude::*, world_serialization::WorldAssetRoot};
use serde::{Deserialize, Serialize};

use super::{
    WorldSetup,
    map::{HyperMap, LEVEL, SUBHEIGHT_SIZE, SUBTILE_SIZE, TILE_SIZE},
    stations::{
        cab,
        spawn::{POST, standing_box},
    },
};
use crate::{
    core::session::{GamePhase, game_start},
    interaction::{Interact, Interactable},
    player::Player,
    rendering::fallback::FallbackBox,
};

/// The models' voxel.
const VOXEL: f32 = TILE_SIZE / 10.0;
/// From one floor to the next, in metres.
const RISE: f32 = LEVEL as f32 * SUBHEIGHT_SIZE;
/// m/s
const SPEED: f32 = 1.5;
/// m/s². It starts and stops gently, so that nothing on it hops.
const ACCELERATION: f32 = 2.0;
/// Of the platform's edges. One voxel stays free on each side.
const WIDTH: f32 = 18.0 * VOXEL;
/// Of the railings, above the deck.
const RAILING: f32 = 10.0 * VOXEL;
/// Of the mast: width, and height in layers, a little above the platform's highest railing.
const MAST_WIDTH: f32 = 4.0 * VOXEL;
const MAST_LAYERS: i32 = 6;
/// The button's box on the railing, above the deck: centre and half size.
const BUTTON: (Vec3, Vec3) = (
    Vec3::new(7.5 * VOXEL, 11.0 * VOXEL, 0.0),
    Vec3::new(1.5 * VOXEL, 2.0 * VOXEL, 2.0 * VOXEL),
);

/// A hoist of the map. Its platform is 2 by 2 tiles, which lie lower than the floor by the
/// thickness of its deck. The mast and the lower call post stand on the 2 tiles beside it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Hoist {
    /// The lowest corner tile of the platform.
    pub at: [i32; 2],
    /// Of the lower floor, in subheights. The upper one is a level above.
    #[serde(default)]
    pub height: i32,
    /// Quarter turns. At 0 the upper floor lies towards map -y and the mast stands on the side of
    /// +x; at 1 they lie towards -x and -y.
    #[serde(default)]
    pub turn: i32,
}

impl Hoist {
    /// The middle of the deck's top at the lower floor, looking away from the upper one.
    fn bottom(&self) -> Transform {
        let xz = (IVec2::from(self.at) + 1).as_vec2() * TILE_SIZE;
        Transform::from_xyz(xz.x, self.height as f32 * SUBHEIGHT_SIZE, xz.y)
            .with_rotation(Quat::from_rotation_y(self.turn as f32 * FRAC_PI_2))
    }
}

#[derive(Component)]
struct Platform {
    /// World height of the deck at the lower floor.
    bottom: f32,
    /// Whether it is at the upper floor or on its way there.
    up: bool,
}

#[derive(Component)]
struct CallPost {
    platform: Entity,
    up: bool,
}

pub struct HoistsPlugin;

impl Plugin for HoistsPlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.add_systems(start, spawn.in_set(WorldSetup::Spawn))
            .add_systems(Update, (use_hoists, update_prompts).chain())
            // As for the lifts: between the player's movement and the physics step.
            .add_systems(FixedPostUpdate, drive.before(PhysicsSystems::First));
    }
}

fn spawn(mut commands: Commands, map: Option<Res<HyperMap>>, assets: Res<AssetServer>) {
    let Some(map) = map else { return };
    let model = |file: &str, size: Vec3, at: Transform| {
        let scene = GltfAssetLabel::Scene(0).from_asset(format!("models/{file}.glb"));
        // In a child, because a failed model replaces its own transform with the red block's.
        (
            at,
            Visibility::default(),
            children![(WorldAssetRoot(assets.load(scene)), FallbackBox(size))],
        )
    };
    for hoist in &map.hoists {
        let bottom = hoist.bottom();
        let side = (WIDTH - VOXEL) / 2.0;
        let boxes = [
            (Vec3::new(WIDTH, VOXEL, WIDTH), Vec3::NEG_Y * VOXEL / 2.0),
            (
                Vec3::new(VOXEL, RAILING, WIDTH),
                Vec3::new(-side, RAILING / 2.0, 0.0),
            ),
            (
                Vec3::new(VOXEL, RAILING, WIDTH),
                Vec3::new(side, RAILING / 2.0, 0.0),
            ),
            (BUTTON.1 * 2.0, BUTTON.0),
        ];
        let platform = commands
            .spawn((
                Name::new("Hoist"),
                DespawnOnExit(GamePhase::Playing),
                Platform {
                    bottom: bottom.translation.y,
                    up: false,
                },
                bottom,
                Visibility::default(),
                RigidBody::Kinematic,
                Collider::compound(
                    boxes
                        .map(|(size, at)| {
                            (at, Quat::IDENTITY, Collider::cuboid(size.x, size.y, size.z))
                        })
                        .into(),
                ),
                TransformInterpolation,
                children![model(
                    "hoist_platform",
                    Vec3::new(WIDTH, 14.0 * VOXEL, WIDTH),
                    Transform::from_xyz(0.0, -VOXEL, 0.0),
                )],
            ))
            .id();

        let mast = Vec3::new(MAST_WIDTH, MAST_LAYERS as f32 * TILE_SIZE, MAST_WIDTH);
        commands
            .spawn((
                Name::new("Hoist mast"),
                DespawnOnExit(GamePhase::Playing),
                bottom * Transform::from_xyz(TILE_SIZE + MAST_WIDTH / 2.0, 0.0, 0.0),
                Visibility::default(),
                RigidBody::Static,
                standing_box(mast),
            ))
            .with_children(|parts| {
                for layer in 0..MAST_LAYERS {
                    parts.spawn(model(
                        "hoist_mast",
                        Vec3::new(MAST_WIDTH, TILE_SIZE, MAST_WIDTH),
                        Transform::from_xyz(0.0, layer as f32 * TILE_SIZE, 0.0),
                    ));
                }
            });

        // Beside the way onto the platform. The upper one has its back to the wall.
        let lower = Transform::from_xyz(1.5 * TILE_SIZE, 0.0, TILE_SIZE - POST.z);
        let back = TILE_SIZE + SUBTILE_SIZE + POST.z / 2.0;
        let upper = Transform::from_xyz(1.5 * TILE_SIZE, RISE, -back)
            .with_rotation(Quat::from_rotation_y(PI));
        for (up, place) in [(false, lower), (true, upper)] {
            commands.spawn((
                Name::new("Hoist call post"),
                DespawnOnExit(GamePhase::Playing),
                CallPost { platform, up },
                bottom * place,
                Visibility::default(),
                RigidBody::Static,
                standing_box(POST),
                children![model("call_post", POST, Transform::default())],
            ));
        }
    }
}

/// Moves the platforms by velocity, so that they carry what stands on them.
#[allow(clippy::type_complexity)]
fn drive(
    time: Res<Time>,
    spatial: SpatialQuery,
    owners: Query<&ColliderOf>,
    bodies: Query<&RigidBody>,
    player: Option<Single<(&ShapeHits, &GravityScale, &mut LinearVelocity), With<Player>>>,
    mut platforms: Query<
        (Entity, &Platform, &Position, &Rotation, &mut LinearVelocity),
        Without<Player>,
    >,
) {
    let dt = time.delta_secs();
    let mut player = player.map(|player| player.into_inner());
    for (entity, platform, position, rotation, mut velocity) in &mut platforms {
        let way = platform.bottom + if platform.up { RISE } else { 0.0 } - position.y;
        // Slow enough to stop in time.
        let speed = SPEED
            .min((2.0 * ACCELERATION * way.abs()).sqrt())
            .min(way.abs() / dt);
        let wanted = Vec3::Y * speed * way.signum();
        // Braking keeps up with the line above, which falls by `ACCELERATION`.
        let next = velocity.0.move_towards(wanted, 2.0 * ACCELERATION * dt);
        let blocked = next.y < 0.0 && {
            let reach = 0.1;
            let under = position.0 - Vec3::Y * (VOXEL + 0.01 + reach / 2.0);
            let filter = SpatialQueryFilter::from_excluded_entities([entity]);
            spatial
                .shape_intersections(
                    &Collider::cuboid(WIDTH, reach, WIDTH),
                    under,
                    rotation.0,
                    &filter,
                )
                .into_iter()
                .filter_map(|collider| bodies.get(owners.get(collider).ok()?.body).ok())
                .any(RigidBody::is_dynamic)
        };
        let next = if blocked { Vec3::ZERO } else { next };
        if velocity.0 != next {
            velocity.0 = next;
        }
        // Held to the ground, the player has no weight that would keep them on a sinking deck.
        if next != Vec3::ZERO
            && let Some((ground, gravity, player)) = &mut player
            && gravity.0 == 0.0
            && ground.iter().any(|hit| hit.entity == entity)
        {
            player.0 += next;
        }
    }
}

fn use_hoists(
    mut interacts: MessageReader<Interact>,
    posts: Query<&CallPost>,
    mut platforms: Query<&mut Platform>,
) {
    for &Interact(entity) in interacts.read() {
        if let Ok(post) = posts.get(entity) {
            if let Ok(mut platform) = platforms.get_mut(post.platform) {
                platform.up = post.up;
            }
        } else if let Ok(mut platform) = platforms.get_mut(entity) {
            platform.up = !platform.up;
        }
    }
}

fn update_prompts(
    mut commands: Commands,
    platforms: Query<(Entity, &Platform, Option<&Interactable>)>,
    posts: Query<(Entity, &CallPost, Option<&Interactable>)>,
) {
    for (entity, platform, shown) in &platforms {
        let prompt = if platform.up { "Go down" } else { "Go up" };
        cab::offer(&mut commands, entity, shown, Some(prompt), BUTTON);
    }
    for (entity, post, shown) in &posts {
        let elsewhere = platforms
            .get(post.platform)
            .is_ok_and(|(_, platform, _)| platform.up != post.up);
        let prompt = elsewhere.then_some("Call hoist");
        let aim = (Vec3::Y * 0.99, Vec3::splat(0.2));
        cab::offer(&mut commands, entity, shown, prompt, aim);
    }
}

#[cfg(test)]
mod tests;
