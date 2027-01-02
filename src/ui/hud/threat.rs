//! A crosshair chevron pointing towards the closest nearby enemy in chase mode.

use bevy::prelude::*;

use crate::{
    core::session::game_start,
    enemies::Mood,
    player::{LifeState, LookAngles, Player},
    ui::pause::PauseState,
    world::map::TILE_SIZE,
};

use super::arrow::{aim, chevron, paint};

const RANGE: f32 = 5.0 * TILE_SIZE;
const OFFSET_PX: f32 = 42.0;
const COLOR: Color = Color::srgb(1.0, 0.26, 0.22);
const NEAR_ALPHA: f32 = 0.30;
const FAR_ALPHA: f32 = 0.68;

pub(super) struct ThreatPlugin;

impl Plugin for ThreatPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(game_start(app), spawn_arrow)
            .add_systems(Update, update_arrow);
    }
}

#[derive(Component)]
pub(super) struct ThreatArrow;

fn spawn_arrow(mut commands: Commands) {
    commands.spawn((
        Name::new("Enemy direction arrow"),
        ThreatArrow,
        chevron(COLOR.with_alpha(NEAR_ALPHA)),
    ));
}

fn update_arrow(
    life: Res<State<LifeState>>,
    pause: Res<State<PauseState>>,
    player: Single<(&Transform, &LookAngles), With<Player>>,
    enemies: Query<(&Transform, &Mood)>,
    arrow: Single<(&mut Visibility, &mut UiTransform, &Children), With<ThreatArrow>>,
    mut arm_colors: Query<&mut BackgroundColor>,
) {
    let (mut visibility, mut transform, arms) = arrow.into_inner();
    if *life.get() != LifeState::Alive || *pause.get() != PauseState::Running {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    }

    let (player, look) = *player;
    let closest = enemies
        .iter()
        .filter(|&(_, mood)| *mood == Mood::Excited)
        .map(|(enemy, _)| enemy.translation - player.translation)
        .map(|offset| (offset.length_squared(), offset))
        .filter(|&(distance, _)| distance <= RANGE * RANGE)
        .min_by(|(a, _), (b, _)| a.total_cmp(b));
    let Some((distance_squared, offset)) = closest else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };

    transform.set_if_neq(aim(look, offset, OFFSET_PX));
    let alpha = NEAR_ALPHA.lerp(FAR_ALPHA, distance_squared.sqrt() / RANGE);
    paint(arms, COLOR.with_alpha(alpha), &mut arm_colors);
    visibility.set_if_neq(Visibility::Inherited);
}
