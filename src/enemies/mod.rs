//! Enemies: glowing spheres that hover over floors and stairs along fixed patrols. One that sees
//! the player stops and stares; after [`EXCITE_TIME`] it chases them, and catching them is deadly.
//! Losing sight of the player, it searches the last place it saw them and then returns.

use std::f32::consts::{FRAC_PI_4, TAU};

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    player::{Crouch, Health, LifeState, Player, PlayerCamera},
    world::{
        MapCollider,
        map::{HyperMap, STAIRS_RISE, SUBHEIGHT_SIZE, TILE_SIZE},
    },
};
use path::Place;

mod path;
mod spawn;
#[cfg(test)]
mod tests;

/// Small enough for the middle of a tile with walls on both sides.
const RADIUS: f32 = 0.25;
/// Height of the sphere's centre above the floor, in metres.
const HOVER: f32 = 1.0;
/// Metres.
const VIEW_RANGE: f32 = 12.0;
/// Angle between the facing direction and the edge of the view cone.
const VIEW_HALF_ANGLE: f32 = FRAC_PI_4;
/// Seconds of seeing the player before the chase starts.
const EXCITE_TIME: f32 = 2.0;
/// Seconds an enemy looks around where it lost the player, turning once.
const SEARCH_TIME: f32 = 4.0;
/// From the sphere's centre to the axis of the player's body. Reaches a player who stands on a
/// prop from the next tile.
const CATCH_DISTANCE: f32 = 1.0;
/// m/s
const PATROL_SPEED: f32 = 2.0;
/// m/s, between walking (6) and sprinting (10), so only a sprint escapes.
const CHASE_SPEED: f32 = 7.5;
/// Tiles to look at in one search, about 7 ms in a dev build. Enough for most detours of 100 tiles;
/// beyond that an excited enemy only watches the player.
const SEARCH_LIMIT: usize = 1500;
/// rad/s
const TURN_SPEED: f32 = TAU;

pub struct EnemiesPlugin;

impl Plugin for EnemiesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(spawn::plugin)
            .add_systems(
                FixedUpdate,
                act.run_if(in_state(LifeState::Alive).and_then(any_with_component::<Enemy>)),
            )
            .add_systems(Update, paint)
            .add_systems(OnEnter(LifeState::Respawning), return_to_patrol);
    }
}

#[derive(Component)]
#[require(Mood)]
struct Enemy {
    /// Walked back and forth.
    patrol: Vec<Place>,
    /// The last place it reached.
    at: Place,
    /// Places still ahead, the next one last.
    path: Vec<Place>,
    /// Seconds the player has been in view. Runs back down while they are not.
    seen: f32,
    chase: Option<Chase>,
}

struct Chase {
    /// Where the player was last seen.
    goal: Place,
    /// Whether `path` already leads to `goal`.
    planned: bool,
    /// Seconds spent searching at `goal`.
    searched: f32,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
enum Mood {
    #[default]
    Calm,
    /// Sees the player, or did a moment ago.
    Alert,
    Excited,
}

impl Mood {
    fn color(self) -> Color {
        match self {
            Mood::Calm => Color::srgb(0.1, 0.7, 1.0),
            Mood::Alert => Color::srgb(1.0, 0.6, 0.05),
            Mood::Excited => Color::srgb(1.0, 0.05, 0.05),
        }
    }
}

impl Enemy {
    fn new(patrol: Vec<Place>) -> Self {
        Self {
            at: patrol[0],
            patrol,
            path: Vec::new(),
            seen: 0.0,
            chase: None,
        }
    }

    fn notice(&mut self, sees: bool, player_at: Option<Place>, dt: f32) {
        self.seen = if sees {
            (self.seen + dt).min(EXCITE_TIME)
        } else {
            (self.seen - dt).max(0.0)
        };
        if !sees || (self.chase.is_none() && self.seen < EXCITE_TIME) {
            return;
        }
        // Over a gap the player is nowhere; keep chasing to where they left the floor.
        let Some(goal) = player_at.or(self.chase.as_ref().map(|chase| chase.goal)) else {
            return;
        };
        let same = self.chase.as_ref().is_some_and(|chase| chase.goal == goal);
        if !same {
            // Finish the current step first: turning between two tiles could cut a wall's corner.
            self.path.drain(..self.path.len().saturating_sub(1));
        }
        self.chase = Some(Chase {
            goal,
            planned: same && self.chase.as_ref().is_some_and(|chase| chase.planned),
            searched: 0.0,
        });
    }

    /// The next path once the last one is walked; empty when there is nowhere to go.
    fn plan(&mut self, find: impl Fn(Place, Place, usize) -> Option<Vec<Place>>) {
        let home = self.patrol[0];
        let mut path = match &mut self.chase {
            Some(chase) if chase.planned => return,
            Some(chase) => {
                chase.planned = true;
                find(self.at, chase.goal, SEARCH_LIMIT).unwrap_or_default()
            }
            None if self.at == home => self.patrol.clone(),
            None if Some(&self.at) == self.patrol.last() => {
                self.patrol.iter().rev().copied().collect()
            }
            // Without a limit: this happens once per chase, and it must get home.
            None => find(self.at, home, usize::MAX).unwrap_or_default(),
        };
        path.reverse();
        self.path = path;
    }

    fn mood(&self) -> Mood {
        if self.chase.is_some() {
            Mood::Excited
        } else if self.seen > 0.0 {
            Mood::Alert
        } else {
            Mood::Calm
        }
    }
}

/// Where a sphere hovers over the middle of a tile.
fn hover_point((at, tile): Place) -> Vec3 {
    let middle = (at.as_vec2() + 0.5) * TILE_SIZE;
    let rise = tile.stairs.map_or(0.0, |_| STAIRS_RISE as f32 / 2.0);
    let floor = (tile.height as f32 + rise) * SUBHEIGHT_SIZE;
    Vec3::new(middle.x, floor + HOVER, middle.y)
}

/// Whether no prop, pipe, pole or support is in a sphere's way over this tile. The filter must leave
/// out the [`MapCollider`]: it never reaches the middle of a tile, and because its mesh is not
/// closed, points beside it can count as inside.
fn is_open(spatial: &SpatialQuery, filter: &SpatialQueryFilter, place: Place) -> bool {
    spatial
        .shape_intersections(
            &Collider::sphere(RADIUS),
            hover_point(place),
            Quat::IDENTITY,
            filter,
        )
        .is_empty()
}

/// The highest tile below a point.
fn place_under(map: &HyperMap, point: Vec3) -> Option<Place> {
    let at = (point.xz() / TILE_SIZE).floor().as_ivec2();
    map.column(at)
        .iter()
        .filter(|tile| (tile.height as f32 * SUBHEIGHT_SIZE) < point.y)
        .max_by_key(|tile| tile.height)
        .map(|&tile| (at, tile))
}

fn can_see(
    spatial: &SpatialQuery,
    filter: &SpatialQueryFilter,
    eye: &Transform,
    target: Vec3,
) -> bool {
    let offset = target - eye.translation;
    let Ok((direction, distance)) = Dir3::new_and_length(offset) else {
        return true;
    };
    distance <= VIEW_RANGE
        && eye.forward().angle_between(*direction) <= VIEW_HALF_ANGLE
        && spatial
            .cast_ray(eye.translation, direction, distance, true, filter)
            .is_none()
}

fn act(
    time: Res<Time>,
    map: Res<HyperMap>,
    spatial: SpatialQuery,
    player: Single<(Entity, &Position, &Crouch, &mut Health), With<Player>>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    ground: Single<Entity, With<MapCollider>>,
    mut enemies: Query<(&mut Enemy, &mut Transform, &mut Mood)>,
) {
    let dt = time.delta_secs();
    let (player, body, crouch, mut health) = player.into_inner();
    let filter = SpatialQueryFilter::from_excluded_entities([player]);
    let obstacles = SpatialQueryFilter::from_excluded_entities([player, *ground]);
    let open = |place| is_open(&spatial, &obstacles, place);
    let find = |from, to, limit| path::find(&map, open, from, to, limit);
    let player_at = place_under(&map, body.0);
    let half_height = Vec3::Y * crouch.height() / 2.0;

    for (mut enemy, mut transform, mut mood) in &mut enemies {
        let sees = [camera.translation(), body.0]
            .into_iter()
            .any(|point| can_see(&spatial, &filter, &transform, point));
        enemy.notice(sees, player_at, dt);
        if enemy.path.is_empty() {
            enemy.plan(find);
        }

        let before = transform.translation;
        let excited = enemy.chase.is_some();
        let mut step = dt * if excited { CHASE_SPEED } else { PATROL_SPEED };
        // A calm enemy that sees the player stops and stares.
        while (excited || !sees)
            && let Some(&next) = enemy.path.last()
        {
            let point = hover_point(next);
            let distance = transform.translation.distance(point);
            if distance > step {
                transform.translation = transform.translation.move_towards(point, step);
                break;
            }
            step -= distance;
            transform.translation = point;
            enemy.at = next;
            enemy.path.pop();
        }

        let moved = transform.translation - before;
        let ahead = if sees {
            body.0 - transform.translation
        } else {
            moved
        };
        if ahead.xz() != Vec2::ZERO {
            let facing = Quat::from_rotation_y((-ahead.x).atan2(-ahead.z));
            transform.rotation = transform.rotation.rotate_towards(facing, TURN_SPEED * dt);
        } else if let Some(chase) = &mut enemy.chase
            && !sees
        {
            transform.rotate_y(TAU / SEARCH_TIME * dt);
            chase.searched += dt;
            if chase.searched >= SEARCH_TIME {
                enemy.chase = None;
            }
        }

        let (feet, head) = (body.0 - half_height, body.0 + half_height);
        let nearest = transform.translation.clamp(feet, head);
        if excited && sees && transform.translation.distance(nearest) <= CATCH_DISTANCE {
            info!("An enemy caught the player at {}", body.0);
            health.damage(Health::MAX);
        }
        mood.set_if_neq(enemy.mood());
    }
}

fn paint(
    mut enemies: Query<(&Mood, &MeshMaterial3d<StandardMaterial>, &mut PointLight), Changed<Mood>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (mood, material, mut light) in &mut enemies {
        let color = mood.color();
        light.color = color;
        if let Some(mut material) = materials.get_mut(&material.0) {
            material.base_color = color;
            material.emissive = color.to_linear() * spawn::GLOW;
        }
    }
}

/// Otherwise an enemy near the spawn point could catch the player again at once.
fn return_to_patrol(mut enemies: Query<(&mut Enemy, &mut Transform, &mut Mood)>) {
    for (mut enemy, mut transform, mut mood) in &mut enemies {
        *enemy = Enemy::new(std::mem::take(&mut enemy.patrol));
        transform.translation = hover_point(enemy.at);
        *mood = Mood::Calm;
    }
}
