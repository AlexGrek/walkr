//! Plays scripts from `--debug-file PATH [PATH ...]` or `--debug "wait 60; info"`.

mod device;
mod diagnostics;
mod steps;

use std::{
    collections::VecDeque,
    path::PathBuf,
    time::{Duration, Instant},
};

use avian3d::prelude::{GravityScale, LinearVelocity};
use bevy::{
    input::{ButtonState, touch::TouchPhase},
    picking::PickingSystems,
    prelude::*,
    render::{ExtractSchedule, MainWorld, RenderApp, render_resource::PipelineCache},
    time::{TimeSystems, TimeUpdateStrategy},
    winit::WinitSettings,
};

use crate::{
    core::session::{GamePhase, game_is_playing},
    player::{LookAngles, Player, PlayerCamera},
};

use self::{
    device::{drop_real_input, send_key, send_touch},
    diagnostics::{GpuPass, print_info, sample_gpu, take_screenshot},
    steps::{STEPS, Step, USAGE, load_steps},
};

/// One fixed tick, so that a script gives the same result on any machine.
const FRAME: Duration = Duration::from_micros(15_625);
/// Bevy skips whatever has no compiled pipeline yet, and a new view may ask for more pipelines
/// over several frames. A screenshot waits for this many frames without any being compiled.
const SETTLED_FRAMES: u32 = 10;

pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        match load_steps(std::env::args_os().skip(1)) {
            Ok(steps) if steps.is_empty() => (),
            Ok(steps) => play(app, steps),
            Err(error) => {
                eprintln!("{error}\n\n{USAGE}\n\n{STEPS}");
                std::process::exit(2);
            }
        }
    }

    /// The render app does not exist before this.
    fn finish(&self, app: &mut App) {
        if app.world().contains_resource::<Script>() {
            app.sub_app_mut(RenderApp)
                .add_systems(ExtractSchedule, watch_pipelines);
        }
    }
}

fn watch_pipelines(pipelines: Res<PipelineCache>, mut world: ResMut<MainWorld>) {
    let Some(mut script) = world.get_resource_mut::<Script>() else {
        return;
    };
    script.settled_frames = match pipelines.waiting_pipelines().next() {
        Some(_) => 0,
        None => script.settled_frames + 1,
    };
}

fn play(app: &mut App, steps: VecDeque<Step>) {
    app.insert_resource(Script {
        steps,
        frames_left: 0,
        capturing: false,
        shot: None,
        settled_frames: 0,
        held: None,
        touched: None,
        frame: 0,
        last_run: Instant::now(),
        measured: Duration::ZERO,
        measured_frames: 0,
        gpu: default(),
    })
    // Bevy slows an unfocused window to 60 Hz, which would cap every measured frame.
    .insert_resource(WinitSettings::continuous())
    .add_systems(
        OnExit(GamePhase::Playing),
        stop_script.run_if(not(in_state(GamePhase::Loading))),
    )
    .add_systems(
        OnEnter(GamePhase::Playing),
        (|mut script: ResMut<Script>| script.last_run = Instant::now())
            .run_if(resource_exists::<Script>),
    )
    .add_systems(
        First,
        // Frame counts start with the city, however long it takes to build.
        run_script
            .run_if(game_is_playing.and_then(resource_exists::<Script>))
            .before(TimeSystems)
            .before(PickingSystems::Input),
    );
}

fn stop_script(world: &mut World) {
    if let Some(script) = world.remove_resource::<Script>() {
        if let Some(key) = script.held {
            send_key(world, key, ButtonState::Released);
        }
        if let Some(point) = script.touched {
            send_touch(world, point, TouchPhase::Canceled);
        }
        world.insert_resource(TimeUpdateStrategy::Automatic);
    }
}

/// Exists only in a debug run.
#[derive(Resource)]
pub struct Script {
    steps: VecDeque<Step>,
    /// How many more frames the current step lasts.
    frames_left: u32,
    /// A screenshot is on its way. Game time stands still until it is saved.
    capturing: bool,
    /// Where to save the screenshot, until it is requested.
    shot: Option<PathBuf>,
    settled_frames: u32,
    /// Released when the current step ends.
    held: Option<KeyCode>,
    touched: Option<Vec2>,
    /// Frames of game time so far.
    frame: u32,
    last_run: Instant,
    /// Wall-clock time and number of frames since the last `info`, without screenshots.
    measured: Duration,
    measured_frames: u32,
    /// GPU time per render pass since the last `info`, with `--gpu-passes`.
    gpu: Vec<(String, GpuPass)>,
}

#[derive(Component)]
struct FreeCamera;

/// Runs before time advances, so each step starts exactly where the previous one ended.
fn run_script(world: &mut World) {
    drop_real_input(world);
    world.resource_scope(|world, mut script: Mut<Script>| {
        let script = &mut *script;
        let now = Instant::now();
        if !script.capturing && script.frame > 0 {
            script.measured += now - script.last_run;
            script.measured_frames += 1;
            sample_gpu(world, script);
        }
        script.last_run = now;

        while !script.capturing && script.frames_left == 0 {
            if let Some(key) = script.held.take() {
                send_key(world, key, ButtonState::Released);
            }
            if let Some(point) = script.touched.take() {
                send_touch(world, point, TouchPhase::Ended);
            }
            let Some(step) = script.steps.pop_front() else {
                world.write_message(AppExit::Success);
                return;
            };
            start(world, script, step);
        }

        if script.settled_frames >= SETTLED_FRAMES
            && let Some(path) = script.shot.take()
        {
            take_screenshot(world, path);
        }

        let advance = if script.capturing {
            Duration::ZERO
        } else {
            script.frames_left -= 1;
            script.frame += 1;
            FRAME
        };
        world.insert_resource(TimeUpdateStrategy::ManualDuration(advance));
    });
}

fn start(world: &mut World, script: &mut Script, step: Step) {
    match step {
        Step::Wait(frames) => script.frames_left = frames,
        Step::Shot(path) => {
            script.capturing = true;
            script.shot = Some(path);
            script.settled_frames = 0;
        }
        Step::Info => print_info(world, script),
        Step::Hold(key, frames) => {
            send_key(world, key, ButtonState::Pressed);
            script.held = Some(key);
            script.frames_left = frames;
        }
        Step::Tap(point) => {
            send_touch(world, point, TouchPhase::Started);
            script.touched = Some(point);
            script.frames_left = 1;
        }
        Step::Look { yaw, pitch } => {
            let mut player = world.query_filtered::<&mut LookAngles, With<Player>>();
            *player.single_mut(world).unwrap() = LookAngles {
                yaw: yaw.to_radians(),
                pitch: pitch.to_radians(),
            };
        }
        Step::Teleport(point) => {
            let mut player = world.query_filtered::<(
                &mut Transform,
                &mut LinearVelocity,
                &mut GravityScale,
            ), With<Player>>();
            let (mut transform, mut velocity, mut gravity) = player.single_mut(world).unwrap();
            transform.translation = point;
            velocity.0 = Vec3::ZERO;
            // No longer held to the ground.
            gravity.0 = 1.0;
        }
        Step::Camera { position, target } => set_free_camera(
            world,
            Some(Transform::from_translation(position).looking_at(target, Vec3::Y)),
        ),
        Step::PlayerCamera => set_free_camera(world, None),
    }
}

fn set_free_camera(world: &mut World, view: Option<Transform>) {
    let mut free = world.query_filtered::<Entity, With<FreeCamera>>();
    for entity in free.iter(world).collect::<Vec<_>>() {
        world.despawn(entity);
    }
    let mut player =
        world.query_filtered::<(&mut Camera, &Projection, &DistanceFog), With<PlayerCamera>>();
    let (mut camera, projection, fog) = player.single_mut(world).unwrap();
    camera.is_active = view.is_none();
    if let Some(transform) = view {
        let projection = projection.clone();
        let fog = fog.clone();
        world.spawn((
            Name::new("Free camera"),
            FreeCamera,
            DespawnOnExit(GamePhase::Playing),
            Camera3d::default(),
            fog,
            // The UI would otherwise stay on the inactive camera.
            IsDefaultUiCamera,
            projection,
            transform,
        ));
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        input::InputPlugin as DevicePlugin,
        input_focus::InputFocus,
        state::app::StatesPlugin,
        window::{CursorGrabMode, CursorOptions, WindowEvent, WindowFocused},
    };

    use super::steps::parse;
    use super::*;
    use crate::{input::InputPlugin, ui::pause::PausePlugin};
    use std::path::Path;

    #[test]
    fn chains_script_files_in_argument_order() {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/debug_scripts");
        let steps = load_steps([
            "--debug-file".into(),
            examples.join("spawn.txt").into_os_string(),
            examples.join("walk.txt").into_os_string(),
            "--windowed".into(),
            "--seed".into(),
            "1".into(),
            "--debug".into(),
            "wait 1".into(),
        ]);
        assert_eq!(
            steps,
            Ok([
                Step::Wait(60),
                Step::Info,
                Step::Hold(KeyCode::KeyW, 32),
                Step::Info,
                Step::Wait(1),
            ]
            .into())
        );
    }

    #[test]
    fn leaves_the_cursor_free() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            DevicePlugin,
            PausePlugin,
            InputPlugin,
        ))
        .add_message::<WindowEvent>()
        .add_message::<WindowFocused>()
        .init_resource::<InputFocus>()
        .init_state::<crate::player::LifeState>();
        play(&mut app, parse("wait 3").unwrap());
        app.world_mut().spawn(CursorOptions::default());
        app.update();
        app.update();
        let mut cursor = app.world_mut().query::<&CursorOptions>();
        let cursor = cursor.single(app.world()).unwrap();
        assert!(cursor.visible);
        assert_eq!(cursor.grab_mode, CursorGrabMode::None);
    }

    #[test]
    fn parses_every_step() {
        let steps = parse(
            "wait 60; shot out/a.png; info; hold KeyW 64; tap 0.5 1; look 90 -10; \
             teleport 1 2 3; camera 1 2 3 4 5 6; camera player;",
        );
        let expected = [
            Step::Wait(60),
            Step::Shot("out/a.png".into()),
            Step::Info,
            Step::Hold(KeyCode::KeyW, 64),
            Step::Tap(Vec2::new(0.5, 1.0)),
            Step::Look {
                yaw: 90.0,
                pitch: -10.0,
            },
            Step::Teleport(Vec3::new(1.0, 2.0, 3.0)),
            Step::Camera {
                position: Vec3::new(1.0, 2.0, 3.0),
                target: Vec3::new(4.0, 5.0, 6.0),
            },
            Step::PlayerCamera,
        ];
        assert_eq!(steps, Ok(expected.into()));
    }

    #[test]
    fn rejects_malformed_steps_by_name() {
        for step in [
            "jump",
            "wait",
            "wait 0",
            "wait 1.5",
            "wait 1 2",
            "shot",
            "shot a.jpg",
            "info 1",
            "hold W 10",
            "hold Unidentified 10",
            "hold KeyW",
            "tap 0.5",
            "tap 2 0",
            "look 90",
            "look NaN 0",
            "teleport 1 2",
            "camera 1 2 3",
            "camera free",
        ] {
            let error = parse(&format!("info; {step}; info")).unwrap_err();
            assert!(error.contains(&format!("`{step}`")), "{error}");
        }
        assert!(parse("").is_err());
        assert!(parse(" ; ").is_err());
    }

    #[test]
    fn steps_run_in_order_for_their_frames() {
        #[derive(Resource, Default)]
        struct Seen(Vec<(bool, bool, f32)>);

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, DevicePlugin))
            .add_message::<WindowEvent>()
            .init_resource::<Seen>()
            .add_systems(
                Update,
                |keys: Res<ButtonInput<KeyCode>>,
                 angles: Single<&LookAngles>,
                 mut seen: ResMut<Seen>| {
                    seen.0.push((
                        keys.pressed(KeyCode::KeyW),
                        keys.just_pressed(KeyCode::KeyW),
                        angles.yaw.to_degrees().round(),
                    ));
                },
            );
        play(
            &mut app,
            parse("wait 2; hold KeyW 2; look 90 0; hold KeyW 1; wait 1").unwrap(),
        );
        app.world_mut().spawn((Player, LookAngles::default()));

        let expected = [
            (false, false, 0.0),
            (false, false, 0.0),
            (true, true, 0.0),
            (true, false, 0.0),
            (true, true, 90.0),
            (false, false, 90.0),
        ];
        for _ in &expected {
            app.update();
            assert_eq!(app.should_exit(), None);
        }
        assert_eq!(app.world().resource::<Seen>().0, expected);
        // Bevy's clock only starts on the first frame.
        let time = app.world().resource::<Time>().elapsed();
        assert_eq!(time, FRAME * (expected.len() as u32 - 1));
        app.update();
        assert_eq!(app.should_exit(), Some(AppExit::Success));
    }
}
