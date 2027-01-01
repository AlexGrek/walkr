use std::{
    collections::VecDeque,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use bevy::{
    prelude::{KeyCode, Vec2, Vec3},
    reflect::{
        FromReflect, TypeInfo, Typed,
        enums::{DynamicEnum, VariantInfo},
    },
};

pub(super) const USAGE: &str = "\
  --debug-file PATH [PATH ...]   run script files in order
  --debug \"STEP; STEP; ...\"     run an inline script";

pub(super) const STEPS: &str = "\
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

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Step {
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

pub(super) fn load_steps(
    args: impl IntoIterator<Item = OsString>,
) -> Result<VecDeque<Step>, String> {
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

pub(super) fn parse(script: &str) -> Result<VecDeque<Step>, String> {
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
