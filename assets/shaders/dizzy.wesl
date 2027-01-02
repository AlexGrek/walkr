import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Settings {
    amount: f32,
    time: f32,
}

@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;
@group(0) @binding(2) var<uniform> settings: Settings;

// Double vision: two slowly drifting copies of the scene over a slightly softened original.
@fragment
fn fragment_main(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let a = settings.amount;
    let t = settings.time;
    // Up to 3% of the screen width sideways, less vertically.
    let far = vec2<f32>(0.03, 0.018) * a;
    let ghost_a = far * vec2<f32>(sin(t * 0.9), cos(t * 1.3));
    let ghost_b = far * vec2<f32>(cos(t * 0.7 + 2.0), sin(t * 1.1 + 1.0));

    let soft = 0.003 * a;
    let base = (textureSample(screen, screen_sampler, in.uv)
        + textureSample(screen, screen_sampler, in.uv + vec2<f32>(soft, 0.0))
        + textureSample(screen, screen_sampler, in.uv - vec2<f32>(soft, 0.0))
        + textureSample(screen, screen_sampler, in.uv + vec2<f32>(0.0, soft))
        + textureSample(screen, screen_sampler, in.uv - vec2<f32>(0.0, soft))) * 0.2;
    let ghosts = (textureSample(screen, screen_sampler, in.uv + ghost_a)
        + textureSample(screen, screen_sampler, in.uv + ghost_b)) * 0.5;
    return mix(base, ghosts, 0.4 * a);
}
