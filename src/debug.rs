//! Plays scripts from `--debug-file PATH [PATH ...]` or `--debug "wait 60; info"`.

use std::{
    collections::VecDeque,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use avian3d::prelude::{GravityScale, LinearVelocity};
use bevy::{
    ecs::message::Message,
    input::{
        ButtonState,
        gamepad::GamepadConnectionEvent,
        keyboard::{Key, KeyboardFocusLost, KeyboardInput, NativeKey},
        mouse::MouseMotion,
        touch::TouchPhase,
    },
    picking::PickingSystems,
    prelude::*,
    reflect::{
        TypeInfo, Typed,
        enums::{DynamicEnum, VariantInfo},
    },
    render::{
        ExtractSchedule, MainWorld, RenderApp,
        render_resource::PipelineCache,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    time::{TimeSystems, TimeUpdateStrategy},
    window::{PrimaryWindow, WindowEvent},
};

use crate::{
    pause::PauseState,
    player::{LookAngles, Player, PlayerCamera},
};

const USAGE: &str = "\
  --debug-file PATH [PATH ...]   run script files in order
  --debug \"STEP; STEP; ...\"     run an inline script";

const STEPS: &str = "\
Separate steps with `;` or put them on separate lines in a file:
  wait FRAMES              let the game run
  shot PATH.png            save a screenshot
  info                     print the player's state
  hold KEY FRAMES          hold a key, named as in Bevy's KeyCode: KeyW, Space, Escape
  tap X Y                  touch the window for one frame, at fractions 0..1 of its size
  look YAW PITCH           turn the player, in degrees
  teleport X Y Z           put the player at a point, at rest
  camera X Y Z TX TY TZ    view from a point towards a target
  camera player            back to the player's view";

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
    let mut script = world.resource_mut::<Script>();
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
    })
    .add_systems(
        First,
        run_script.before(TimeSystems).before(PickingSystems::Input),
    );
}

#[derive(Debug, Clone, PartialEq)]
enum Step {
    Wait(u32),
    Shot(PathBuf),
    Info,
    Hold(KeyCode, u32),
    Tap(Vec2),
    Look { yaw: f32, pitch: f32 },
    Teleport(Vec3),
    Camera { position: Vec3, target: Vec3 },
    PlayerCamera,
}

fn load_steps(args: impl IntoIterator<Item = OsString>) -> Result<VecDeque<Step>, String> {
    let mut args = args.into_iter().peekable();
    let mut steps = VecDeque::new();
    let is_value = |arg: &OsString| !arg.as_encoded_bytes().starts_with(b"--");
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--debug-file") => {
                if !args.peek().is_some_and(is_value) {
                    return Err("--debug-file needs at least one path".into());
                }
                while let Some(path) = args.next_if(is_value) {
                    steps.extend(read_script_file(Path::new(&path))?);
                }
            }
            Some("--debug") => {
                let source = args.next_if(is_value).unwrap_or_default();
                let source = source.to_str().ok_or("--debug: the script must be UTF-8")?;
                steps.extend(parse(source).map_err(|error| format!("--debug: {error}"))?);
            }
            _ => (),
        }
    }
    Ok(steps)
}

fn read_script_file(path: &Path) -> Result<VecDeque<Step>, String> {
    let source = fs::read_to_string(path)
        .map_err(|error| format!("--debug-file: cannot read `{}`: {error}", path.display()))?;
    let source = source.strip_prefix('\u{feff}').unwrap_or(&source);
    parse_steps(source.split([';', '\n']))
        .map_err(|error| format!("--debug-file: `{}`: {error}", path.display()))
}

fn parse(script: &str) -> Result<VecDeque<Step>, String> {
    parse_steps(script.split(';'))
}

fn parse_steps<'a>(chunks: impl Iterator<Item = &'a str>) -> Result<VecDeque<Step>, String> {
    let steps = chunks
        .map(str::trim)
        .filter(|step| !step.is_empty())
        .map(|step| parse_step(step).map_err(|error| format!("bad step `{step}`: {error}")))
        .collect::<Result<VecDeque<_>, _>>()?;
    if steps.is_empty() {
        return Err("the script is missing".into());
    }
    Ok(steps)
}

fn parse_step(step: &str) -> Result<Step, String> {
    let words: Vec<_> = step.split_whitespace().collect();
    Ok(match words[..] {
        ["wait", frames] => Step::Wait(parse_frames(frames)?),
        ["shot", path] => {
            let path = PathBuf::from(path);
            if path.extension().is_none_or(|extension| extension != "png") {
                return Err("the path must end in .png".into());
            }
            Step::Shot(path)
        }
        ["info"] => Step::Info,
        ["hold", key, frames] => Step::Hold(parse_key(key)?, parse_frames(frames)?),
        ["tap", x, y] => {
            let point = Vec2::new(parse_number(x)?, parse_number(y)?);
            if point.clamp(Vec2::ZERO, Vec2::ONE) != point {
                return Err("X and Y must be from 0 to 1".into());
            }
            Step::Tap(point)
        }
        ["look", yaw, pitch] => Step::Look {
            yaw: parse_number(yaw)?,
            pitch: parse_number(pitch)?,
        },
        ["teleport", x, y, z] => Step::Teleport(parse_point([x, y, z])?),
        ["camera", "player"] => Step::PlayerCamera,
        ["camera", x, y, z, tx, ty, tz] => Step::Camera {
            position: parse_point([x, y, z])?,
            target: parse_point([tx, ty, tz])?,
        },
        _ => return Err("unknown step or wrong number of arguments".into()),
    })
}

fn parse_frames(word: &str) -> Result<u32, String> {
    word.parse()
        .ok()
        .filter(|&frames| frames > 0)
        .ok_or_else(|| format!("`{word}` is not a positive whole number"))
}

fn parse_number(word: &str) -> Result<f32, String> {
    word.parse()
        .ok()
        .filter(|number: &f32| number.is_finite())
        .ok_or_else(|| format!("`{word}` is not a number"))
}

fn parse_point([x, y, z]: [&str; 3]) -> Result<Vec3, String> {
    Ok(Vec3::new(
        parse_number(x)?,
        parse_number(y)?,
        parse_number(z)?,
    ))
}

fn parse_key(name: &str) -> Result<KeyCode, String> {
    let TypeInfo::Enum(keys) = KeyCode::type_info() else {
        unreachable!("KeyCode is an enum");
    };
    keys.variant(name)
        .filter(|variant| matches!(variant, VariantInfo::Unit(_)))
        .and_then(|_| KeyCode::from_reflect(&DynamicEnum::new(name.to_owned(), ())))
        .ok_or_else(|| format!("`{name}` is not a KeyCode"))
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

fn take_screenshot(world: &mut World, path: PathBuf) {
    world.spawn(Screenshot::primary_window()).observe(
        move |captured: On<ScreenshotCaptured>,
              mut script: ResMut<Script>,
              mut exit: MessageWriter<AppExit>| {
            match save(&captured.image, &path) {
                Ok(()) => {
                    println!("shot {}", path.display());
                    script.capturing = false;
                }
                Err(error) => {
                    eprintln!("--debug: cannot save {}: {error}", path.display());
                    exit.write(AppExit::error());
                }
            }
        },
    );
}

fn save(image: &Image, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)?;
    }
    // Without alpha, which does not hold opacity here.
    Ok(image.clone().try_into_dynamic()?.to_rgb8().save(path)?)
}

fn print_info(world: &mut World, script: &mut Script) {
    let mut player = world
        .query_filtered::<(&Transform, &LinearVelocity, &GravityScale, &LookAngles), With<Player>>(
        );
    let (transform, velocity, gravity, angles) = player.single(world).unwrap();
    let frame_time = script.measured / script.measured_frames.max(1);
    println!(
        "info frame={} position={:.3} velocity={:.3} grounded={} yaw={:.1} pitch={:.1} state={:?} \
         entities={} frame_time={:.2}ms",
        script.frame,
        transform.translation,
        velocity.0,
        // The movement code turns gravity off while it holds the player to the ground.
        gravity.0 == 0.0,
        angles.yaw.to_degrees(),
        angles.pitch.to_degrees(),
        world.resource::<State<PauseState>>().get(),
        world.entities().count_spawned(),
        frame_time.as_secs_f64() * 1000.0,
    );
    script.measured = Duration::ZERO;
    script.measured_frames = 0;
}

fn set_free_camera(world: &mut World, view: Option<Transform>) {
    let mut free = world.query_filtered::<Entity, With<FreeCamera>>();
    for entity in free.iter(world).collect::<Vec<_>>() {
        world.despawn(entity);
    }
    let mut player = world.query_filtered::<(&mut Camera, &Projection), With<PlayerCamera>>();
    let (mut camera, projection) = player.single_mut(world).unwrap();
    camera.is_active = view.is_none();
    let projection = projection.clone();
    if let Some(transform) = view {
        world.spawn((
            Name::new("Free camera"),
            FreeCamera,
            Camera3d::default(),
            // The UI would otherwise stay on the inactive camera.
            IsDefaultUiCamera,
            projection,
            transform,
        ));
    }
}

/// Real devices must not disturb the script. A gamepad is ignored by never being connected.
fn drop_real_input(world: &mut World) {
    fn drop_messages<M: Message>(world: &mut World) {
        world.resource_mut::<Messages<M>>().clear();
    }
    drop_messages::<KeyboardInput>(world);
    drop_messages::<KeyboardFocusLost>(world);
    drop_messages::<MouseMotion>(world);
    drop_messages::<TouchInput>(world);
    drop_messages::<GamepadConnectionEvent>(world);
    // Clicks and touches on the menu.
    drop_messages::<WindowEvent>(world);
}

fn send_key(world: &mut World, key_code: KeyCode, state: ButtonState) {
    world.write_message(KeyboardInput {
        key_code,
        logical_key: Key::Unidentified(NativeKey::Unidentified),
        state,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
}

fn send_touch(world: &mut World, point: Vec2, phase: TouchPhase) {
    let mut window = world.query_filtered::<(Entity, &Window), With<PrimaryWindow>>();
    let (entity, window) = window.single(world).unwrap();
    let touch = TouchInput {
        phase,
        position: point * window.size(),
        window: entity,
        force: None,
        id: 0,
    };
    world.write_message(touch);
    // Menu buttons get their touches from here.
    world.write_message(WindowEvent::from(touch));
}

#[cfg(test)]
mod tests {
    use bevy::{
        input::InputPlugin as DevicePlugin,
        input_focus::InputFocus,
        state::app::StatesPlugin,
        window::{CursorGrabMode, CursorOptions, WindowFocused},
    };

    use super::*;
    use crate::{input::InputPlugin, pause::PausePlugin};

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
