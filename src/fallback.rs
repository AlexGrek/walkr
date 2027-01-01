//! Stand-ins for assets that fail to load, so a missing file is obvious in the game rather than
//! invisible: a red block for a model, a purple image for a texture.

use bevy::asset::AssetLoadFailedEvent;
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::world_serialization::WorldAssetRoot;

/// Put next to a [`WorldAssetRoot`]. If the model fails to load, its entity becomes a red box of
/// this size, standing on its origin.
#[derive(Component)]
pub struct FallbackBox(pub Vec3);

/// The model has either loaded or been replaced; nothing left to watch.
#[derive(Component)]
struct Resolved;

pub struct FallbackPlugin;

impl Plugin for FallbackPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (red_block_for_failed_models, purple_failed_images));
    }
}

fn red_block_for_failed_models(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    watched: Query<(Entity, &WorldAssetRoot, &FallbackBox), Without<Resolved>>,
) {
    for (entity, root, FallbackBox(size)) in &watched {
        let state = assets.load_state(&root.0);
        if state.is_loaded() {
            commands.entity(entity).insert(Resolved);
        } else if state.is_failed() {
            error!("Model failed to load, drawing a red block instead");
            commands.entity(entity).insert((
                Resolved,
                Mesh3d(meshes.add(Cuboid::from_size(*size))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(1.0, 0.0, 0.0),
                    unlit: true,
                    ..default()
                })),
                Transform::from_xyz(0.0, size.y / 2.0, 0.0),
            ));
        }
    }
}

/// A missing image is replaced in place, under the same handle, so every material using it shows
/// purple without knowing anything happened.
fn purple_failed_images(
    mut failed: MessageReader<AssetLoadFailedEvent<Image>>,
    mut images: ResMut<Assets<Image>>,
) {
    for event in failed.read() {
        error!("Texture {} failed to load, using purple", event.path);
        let mut purple = Image::new_fill(
            Extent3d::default(),
            TextureDimension::D2,
            &[170, 0, 255, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        purple.sampler = ImageSampler::nearest();
        if images.insert(event.id, purple).is_err() {
            error!("Could not replace {}", event.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_image_becomes_purple_under_the_same_handle() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .add_systems(Update, purple_failed_images);
        let handle: Handle<Image> = app.world().resource::<AssetServer>().load("no/such.png");
        for _ in 0..50 {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let images = app.world().resource::<Assets<Image>>();
        let pixel = &images
            .get(&handle)
            .expect("replaced")
            .data
            .as_ref()
            .expect("data")[..4];
        assert_eq!(pixel, [170, 0, 255, 255]);
    }
}
