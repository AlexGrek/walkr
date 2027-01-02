//! The wave that spreads from the player over every surface in view when a scan starts.
//!
//! It is a set of growing spheres seen from the inside. The depth test hides a sphere wherever a
//! surface is nearer, so a sphere covers exactly the surfaces beyond its radius. The outermost one,
//! the front, writes zero to the alpha of the picture, which nothing else uses. The others glow
//! only where that alpha is still one, so they light just the band behind the front.

use bevy::{
    mesh::MeshVertexBufferLayoutRef,
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, ColorWrites,
        DepthBiasState, Face, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};

use super::{Scan, distance_reached};
use crate::core::session::GamePhase;

const COLOR: LinearRgba = LinearRgba::rgb(0.03, 0.22, 0.28);
/// Where the wave has faded out, in metres.
const RANGE: f32 = 160.0;
/// How far behind the front each sphere follows, as fractions of the band's width. The front itself
/// comes first. Their glow adds up, so the band is brightest at the front.
const LAYERS: [f32; 7] = [0.0, 0.06, 0.15, 0.3, 0.5, 0.75, 1.0];

pub(super) struct WavePlugin;

impl Plugin for WavePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<Wave>::default())
            .add_systems(Update, update_wave.after(super::start_scan));
    }
}

/// How far behind the front this sphere follows, from [`LAYERS`].
#[derive(Component)]
struct Layer(f32);

#[derive(Asset, AsBindGroup, TypePath, Clone)]
#[bind_group_data(WaveKey)]
struct Wave {
    #[uniform(0)]
    color: LinearRgba,
    front: bool,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct WaveKey {
    front: bool,
}

impl From<&Wave> for WaveKey {
    fn from(wave: &Wave) -> Self {
        Self { front: wave.front }
    }
}

impl Material for Wave {
    fn fragment_shader() -> ShaderRef {
        "shaders/scan_wave.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    /// Only sorts: the front must be drawn before the others.
    fn depth_bias(&self) -> f32 {
        if self.front { -1.0 } else { 0.0 }
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = Some(Face::Front);
        if let Some(depth) = &mut descriptor.depth_stencil {
            depth.bias = DepthBiasState::default();
        }
        let target = descriptor
            .fragment
            .as_mut()
            .and_then(|fragment| fragment.targets.first_mut()?.as_mut());
        if let Some(target) = target {
            (target.write_mask, target.blend) = if key.bind_group_data.front {
                (ColorWrites::ALPHA, None)
            } else {
                let glow = BlendComponent {
                    src_factor: BlendFactor::DstAlpha,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                };
                let blend = BlendState {
                    color: glow,
                    alpha: glow,
                };
                (ColorWrites::COLOR, Some(blend))
            };
        }
        Ok(())
    }
}

fn update_wave(
    mut commands: Commands,
    time: Res<Time>,
    scan: Res<Scan>,
    mut layers: Query<(Entity, &Layer, &mut Transform, &MeshMaterial3d<Wave>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Wave>>,
) {
    let current = scan
        .0
        .map(|(at, origin)| (distance_reached(time.elapsed() - at), origin))
        .filter(|&(front, _)| front < RANGE);
    let Some((front, origin)) = current else {
        for (layer, ..) in &layers {
            commands.entity(layer).despawn();
        }
        return;
    };
    if layers.is_empty() {
        let sphere = meshes.add(Sphere::new(1.0).mesh().uv(128, 64));
        for behind in LAYERS {
            commands.spawn((
                Name::new("Scan wave"),
                DespawnOnExit(GamePhase::Playing),
                Layer(behind),
                Mesh3d(sphere.clone()),
                MeshMaterial3d(materials.add(Wave {
                    color: LinearRgba::NONE,
                    front: behind == 0.0,
                })),
                Transform::from_scale(Vec3::ZERO),
            ));
        }
        return;
    }
    // The band widens with the distance, or it would be too thin to see far away.
    let width = 1.0 + 0.15 * front;
    for (_, layer, mut transform, material) in &mut layers {
        let radius = (front - layer.0 * width).max(0.01);
        *transform = Transform::from_translation(origin).with_scale(Vec3::splat(radius));
        if layer.0 > 0.0
            && let Some(mut material) = materials.get_mut(&material.0)
        {
            material.color = COLOR * (1.0 - front / RANGE);
        }
    }
}
