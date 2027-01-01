use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use avian3d::prelude::{GravityScale, LinearVelocity};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};

use crate::{
    player::{LookAngles, Player},
    ui::pause::PauseState,
};

use super::Script;

pub(super) fn take_screenshot(world: &mut World, path: PathBuf) {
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

pub(super) fn print_info(world: &mut World, script: &mut Script) {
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
