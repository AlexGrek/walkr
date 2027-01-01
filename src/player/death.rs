use avian3d::{interpolation::TransformEasingSystems, prelude::*};
use bevy::prelude::*;

use super::{Player, SPAWN_POINT, look::LookAngles};
use crate::world::DeathHeight;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        FixedFirst,
        respawn_fallen
            // Interpolation of this tick then starts at the spawn point, not in the void.
            .after(TransformEasingSystems::Reset)
            .before(TransformEasingSystems::UpdateStart)
            .run_if(resource_exists::<DeathHeight>),
    );
}

fn respawn_fallen(
    death_height: Res<DeathHeight>,
    player: Single<
        (
            &mut Transform,
            &mut LinearVelocity,
            &mut GravityScale,
            &mut LookAngles,
        ),
        With<Player>,
    >,
) {
    let (mut transform, mut velocity, mut gravity, mut angles) = player.into_inner();
    if transform.translation.y >= death_height.0 {
        return;
    }
    info!("Player fell to their death at {}", transform.translation);
    transform.translation = SPAWN_POINT;
    velocity.0 = Vec3::ZERO;
    gravity.0 = 1.0;
    *angles = LookAngles::default();
}
