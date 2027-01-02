//! The level's objective: hack the central server by holding use at it, then leave in the cab of
//! any station.

pub mod scan;

use avian3d::prelude::*;
use bevy::{prelude::*, world_serialization::WorldAssetRoot};

use crate::{
    core::session::{GamePhase, game_start},
    input::PlayerInput,
    interaction::{Focus, HoldProgress, Interactable},
    rendering::fallback::FallbackBox,
    world::{
        map::{SUBHEIGHT_SIZE, TILE_SIZE},
        stations::Stations,
    },
};

/// Of the server rack: width, height and depth.
const SERVER: Vec3 = Vec3::new(0.72, 1.8, 0.54);
/// Seconds of holding use at the server to hack it.
const HACK_SECONDS: f32 = 3.0;

#[derive(Resource, Default, Debug)]
pub struct Objective {
    /// Whether the central server is hacked, which lets the player leave.
    pub hacked: bool,
}

#[derive(Component)]
struct Server;

/// The player left the level: their cab finished its departure. The level completed screen follows.
#[derive(Message, Clone, Copy, Debug)]
pub struct LevelExited;

pub struct ObjectivePlugin;

impl Plugin for ObjectivePlugin {
    fn build(&self, app: &mut App) {
        let start = game_start(app);
        app.init_resource::<Objective>()
            .add_message::<LevelExited>()
            .add_systems(
                start,
                (reset, spawn_server.run_if(resource_exists::<Stations>)),
            )
            .add_systems(Update, hack);
    }
}

fn reset(mut objective: ResMut<Objective>) {
    *objective = Objective::default();
}

fn spawn_server(mut commands: Commands, stations: Res<Stations>, assets: Res<AssetServer>) {
    let Some((at, height)) = stations.server else {
        return;
    };
    let middle = (at.as_vec2() + 0.5) * TILE_SIZE;
    let model = assets.load(GltfAssetLabel::Scene(0).from_asset("models/server.glb"));
    commands.spawn((
        Name::new("Server"),
        DespawnOnExit(GamePhase::Playing),
        Server,
        Interactable {
            prompt: "Hack server".into(),
            centre: Vec3::Y * SERVER.y / 2.0,
            half_size: SERVER / 2.0,
        },
        HoldProgress::default(),
        // shortcut: always faces +Z, not the nearest open side; turn it if it ends up facing a wall.
        Transform::from_xyz(middle.x, height as f32 * SUBHEIGHT_SIZE, middle.y),
        Visibility::default(),
        RigidBody::Static,
        Collider::compound(vec![(
            Vec3::Y * SERVER.y / 2.0,
            Quat::IDENTITY,
            Collider::cuboid(SERVER.x, SERVER.y, SERVER.z),
        )]),
        children![(WorldAssetRoot(model), FallbackBox(SERVER))],
    ));
}

/// Holding use while aiming at the server fills its bar; letting go or looking away empties it.
/// Once full, the server is hacked and can no longer be used.
fn hack(
    time: Res<Time>,
    input: Res<PlayerInput>,
    focus: Res<Focus>,
    mut objective: ResMut<Objective>,
    server: Option<Single<(Entity, &mut HoldProgress), With<Server>>>,
    mut commands: Commands,
) {
    let Some(server) = server else {
        return;
    };
    let (entity, mut progress) = server.into_inner();
    let next = if focus.0 == Some(entity) && input.using {
        (progress.0 + time.delta_secs() / HACK_SECONDS).min(1.0)
    } else {
        0.0
    };
    if progress.0 != next {
        progress.0 = next;
    }
    if next == 1.0 {
        objective.hacked = true;
        commands
            .entity(entity)
            .remove::<(Interactable, HoldProgress)>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::time::Duration;

    use bevy::time::TimeUpdateStrategy;

    /// Each update advances time by a tenth of a second.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), ObjectivePlugin))
            .init_asset::<bevy::world_serialization::WorldAsset>()
            .init_resource::<PlayerInput>()
            .init_resource::<Focus>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                100,
            )))
            .insert_resource(Stations {
                list: Vec::new(),
                server: Some((IVec2::new(2, -3), 10)),
            });
        app.update();
        app
    }

    fn server(app: &mut App) -> Entity {
        let mut servers = app.world_mut().query_filtered::<Entity, With<Server>>();
        servers.single(app.world()).unwrap()
    }

    /// Aims at the server and holds use, or not, for `updates` frames.
    fn hold(app: &mut App, using: bool, updates: usize) {
        let server = server(app);
        app.world_mut().resource_mut::<Focus>().0 = Some(server);
        for _ in 0..updates {
            app.world_mut().resource_mut::<PlayerInput>().using = using;
            app.update();
        }
    }

    #[test]
    fn holding_use_for_three_seconds_hacks_the_server() {
        let mut app = app();
        hold(&mut app, true, 20);
        assert!(!app.world().resource::<Objective>().hacked);
        let server = server(&mut app);
        let progress = app.world().get::<HoldProgress>(server).unwrap().0;
        assert!((0.6..0.75).contains(&progress), "{progress}");

        // Letting go early starts over.
        hold(&mut app, false, 1);
        assert_eq!(app.world().get::<HoldProgress>(server).unwrap().0, 0.0);
        hold(&mut app, true, 29);
        assert!(!app.world().resource::<Objective>().hacked);
        hold(&mut app, true, 3);
        assert!(app.world().resource::<Objective>().hacked);
        assert!(app.world().get::<Interactable>(server).is_none());
    }

    #[test]
    fn the_server_stands_on_its_tile_and_starts_unhacked() {
        let mut app = app();
        assert!(!app.world().resource::<Objective>().hacked);
        let mut servers = app
            .world_mut()
            .query_filtered::<&Transform, With<RigidBody>>();
        let at = servers.single(app.world()).unwrap().translation;
        assert!(at.abs_diff_eq(Vec3::new(2.25, 0.9, -2.25), 1e-5), "{at}");
    }
}
