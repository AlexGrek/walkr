use std::time::Duration;

use bevy::{state::app::StatesPlugin, time::TimeUpdateStrategy};

use super::*;
use crate::{player::LifeState, ui::pause::PauseState};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        TransformPlugin,
        AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
        bevy::scene::ScenePlugin,
        PhysicsPlugins::default(),
    ))
    .init_state::<PauseState>()
    .init_state::<LifeState>()
    .init_resource::<PlayerInput>()
    .init_resource::<Focus>()
    .add_message::<Interact>()
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        16,
    )))
    .add_systems(Update, (update_focus, send_interact).chain().run_if(active));
    let player = app.world_mut().spawn(Player).id();
    // At the origin, looking down -Z, like a freshly spawned camera.
    app.world_mut()
        .spawn((PlayerCamera, Transform::default(), ChildOf(player)));
    app.finish();
    app.update();
    app
}

/// A 0.4 m aim box whose centre is `distance` metres ahead of the camera, `x` to the right.
fn target(app: &mut App, x: f32, distance: f32) -> Entity {
    app.world_mut()
        .spawn((
            Interactable {
                prompt: "Use".into(),
                centre: Vec3::ZERO,
                half_size: Vec3::splat(0.2),
            },
            Transform::from_xyz(x, 0.0, -distance),
        ))
        .id()
}

fn focus(app: &mut App) -> Option<Entity> {
    app.update();
    app.world().resource::<Focus>().0
}

#[test]
fn focus_picks_the_nearest_box_in_reach() {
    let mut app = app();
    target(&mut app, 0.0, 3.0);
    target(&mut app, 1.0, 1.0);
    assert_eq!(focus(&mut app), None, "out of reach, or off the ray");

    let far = target(&mut app, 0.0, 2.0);
    assert_eq!(focus(&mut app), Some(far));
    let near = target(&mut app, 0.0, 1.0);
    assert_eq!(focus(&mut app), Some(near));
}

#[test]
fn a_collider_in_the_way_hides_the_target() {
    let mut app = app();
    let target = target(&mut app, 0.0, 1.5);
    assert_eq!(focus(&mut app), Some(target));

    // The target's own collider sits inside its aim box and does not hide it.
    app.world_mut()
        .entity_mut(target)
        .insert((RigidBody::Static, Collider::cuboid(0.3, 0.3, 0.3)));
    assert_eq!(focus(&mut app), Some(target));

    app.world_mut().spawn((
        RigidBody::Static,
        Collider::cuboid(2.0, 2.0, 0.1),
        Transform::from_xyz(0.0, 0.0, -0.8),
    ));
    assert_eq!(focus(&mut app), None);
}

#[test]
fn pressing_use_sends_one_message_for_the_focus() {
    fn sent(app: &mut App) -> Vec<Entity> {
        app.world_mut().resource_mut::<PlayerInput>().interact = true;
        app.update();
        app.world_mut().resource_mut::<PlayerInput>().interact = false;
        app.world_mut()
            .resource_mut::<Messages<Interact>>()
            .drain()
            .map(|Interact(entity)| entity)
            .collect()
    }

    let mut app = app();
    assert!(sent(&mut app).is_empty());
    let target = target(&mut app, 0.0, 1.0);
    assert_eq!(sent(&mut app), [target]);
    app.update();
    assert!(
        app.world_mut()
            .resource_mut::<Messages<Interact>>()
            .drain()
            .next()
            .is_none()
    );
}

#[test]
fn interact_lasts_until_the_end_of_the_frame() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<PlayerInput>()
        .add_systems(Last, crate::input::clear_interact);
    app.world_mut().resource_mut::<PlayerInput>().interact = true;
    app.update();
    assert!(!app.world().resource::<PlayerInput>().interact);
}
