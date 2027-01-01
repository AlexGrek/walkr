//! A crosshair chevron pointing towards the closest nearby enemy in chase mode.

use std::f32::consts::FRAC_PI_4;

use bevy::prelude::*;

use crate::{
    core::session::game_start,
    enemies::Mood,
    player::{LifeState, LookAngles, Player},
    ui::pause::PauseState,
    world::map::TILE_SIZE,
};

const RANGE: f32 = 5.0 * TILE_SIZE;
const OFFSET_PX: f32 = 42.0;
const COLOR: Color = Color::srgba(1.0, 0.26, 0.22, 0.68);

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
    let arm = |left, angle| {
        (
            Node {
                position_type: PositionType::Absolute,
                left: px(left),
                top: px(6),
                width: px(15),
                height: px(4),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(COLOR),
            UiTransform::from_rotation(Rot2::radians(angle)),
            Pickable::IGNORE,
        )
    };
    commands.spawn((
        Name::new("Enemy direction arrow"),
        ThreatArrow,
        Visibility::Hidden,
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            left: percent(50),
            top: percent(50),
            width: px(26),
            height: px(16),
            margin: UiRect::axes(px(-13), px(-8)),
            ..default()
        },
        children![arm(0.0, -FRAC_PI_4), arm(11.0, FRAC_PI_4)],
    ));
}

fn update_arrow(
    life: Res<State<LifeState>>,
    pause: Res<State<PauseState>>,
    player: Single<(&Transform, &LookAngles), With<Player>>,
    enemies: Query<(&Transform, &Mood)>,
    arrow: Single<(&mut Visibility, &mut UiTransform), With<ThreatArrow>>,
) {
    let (mut visibility, mut transform) = arrow.into_inner();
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
    let Some((_, offset)) = closest else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };

    // Ahead is up on the screen. Use height when a threat is directly above or below.
    let local = look.yaw_rotation().inverse() * offset;
    let bearing =
        local
            .xz()
            .try_normalize()
            .unwrap_or(if local.y < 0.0 { Vec2::Y } else { Vec2::NEG_Y });
    let position = OFFSET_PX * bearing;
    transform.set_if_neq(UiTransform {
        translation: Val2::px(position.x, position.y),
        rotation: Rot2::radians(bearing.x.atan2(-bearing.y)),
        ..default()
    });
    visibility.set_if_neq(Visibility::Inherited);
}
