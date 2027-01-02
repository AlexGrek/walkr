# walkr FPS optimization plan

**Prioritize two moon shadow cascades at the existing 140 m range.** In the slowest elevated view, this single change cut average frame time from 17.98 to 14.64 ms (56 to 68 FPS). The 95th percentile improved from 19.48 to 16.02 ms. Repeat this test on the reported 30 FPS scene and check shadow detail before changing defaults.

## What the measurements show

The reported **30 FPS was not reproduced at 2560×1440** in this short player view. A separate oversized window averaged 31.47 ms (32 FPS) during arrival. Windows scaled a 2400×1500 request to **4800×3000 physical pixels**, well above the 2560×1600 desktop. The view and timing interval also differed. Log the actual dimensions before drawing conclusions about the original slowdown.

These are screening measurements from a temporary copy of the working tree at `1dcb7c3` plus local edits. Windows 11, Ryzen AI MAX+ 395, Radeon 8060S, Vulkan, Bevy 0.20.1, Cargo dev profile, middle difficulty, seed 1, windowed, player camera and HUD. The probe logged physical size and wall-clock intervals. FPS is 1,000 divided by mean milliseconds. No game code, assets or defaults were changed in the repository.

### Distant city views

The slowest view looked down across the city from above the near rooftops. More buildings and streets filled the frame than in the farther skyline view. These ground-mode samples used the player camera, 180 measured frames per pose and the same 140 m shadow distance. Each setting was tested once on this route.

| View | Player position (m) | Yaw, pitch | Current mean / p95 (ms) | Two cascades mean / p95 (ms) | FPS change |
|---|---|---|---:|---:|---:|
| Over rooftops | 0, 46, 65 | 0°, −40° | 17.98 / 19.48 | 14.64 / 16.02 | 56 → 68 |
| Nearly overhead | 0, 101, 10 | 0°, −84° | 17.03 / 18.46 | 15.14 / 17.03 | 59 → 66 |
| Across upper levels | 0, 20, 85 | 0°, −8° | 16.93 / 18.93 | 13.32 / 14.66 | 59 → 75 |

Turning toward the skyline added **4.36–5.46 ms** per frame in the first runs. Each pair uses the same position and pitch, with yaw reversed. The difference includes visibility checks, shadows, geometry and pixel shading. It does not isolate any one pass. Each sample covers 180 frames after 65 settling frames. Screenshots were taken afterwards.

| Mode | Diagonal view, mean ms | Skyline, mean ms | Skyline p95 ms | Skyline FPS | Facing away, mean ms | Extra ms facing city |
|---|---:|---:|---:|---:|---:|---:|
| Ground | 15.20 | 16.32 | 18.90 | 61 | 11.73 | 4.59 |
| Floating | 13.52 | 12.87 | 14.27 | 78 | 8.51 | 4.36 |
| Wall | 14.00 | 13.79 | 15.40 | 73 | 8.33 | 5.46 |

The ground skyline repeated at **15.92 ms (63 FPS)**. With the 140 m shadow range unchanged, two cascades measured **13.94 ms (72 FPS)**, merged opaque props alone measured 14.22 ms, and both together measured 13.75 ms. The combined improvement over two cascades alone was just 0.19 ms in this view. The diagonal results were more variable, ranging from 15.20 to 16.69 ms with current settings. Repeat both angles before treating the asset change as a reliable gain.

### Street-level comparison

Each row covers 100 frames after 360 warm-up frames, with one run per variant and two baseline runs for ground.

| Ground city at 2560×1440 | Mean ms ↓ | p95 ms ↓ | FPS ↑ |
|---|---:|---:|---:|
| Current settings, first run | 14.77 | 16.87 | 68 |
| Current settings, repeat | 13.32 | 14.22 | 75 |
| Two cascades, 140 m | 11.39 | 12.55 | 88 |
| Four cascades, 55 m | 12.52 | 13.58 | 80 |
| Two cascades, 55 m | 11.93 | 13.65 | 84 |
| Moon shadows off, lighting retained | 9.94 | 11.30 | 101 |
| Ambient occlusion off | 12.19 | 13.48 | 82 |
| Two cascades, 55 m and ambient occlusion off | 11.81 | 14.65 | 85 |
| Merged opaque props | 13.75 | 16.79 | 73 |
| Merged opaque props and two cascades, 55 m | 10.45 | 11.28 | 96 |

The two baselines differ by 1.45 ms. Treat small differences as inconclusive. Turning off ambient occlusion after reducing shadows barely changed the mean and worsened this sample's p95. A separate scripted check with automatic time and default presentation measured 13.75 ms at the same pose. These measurements cover whole frames. Fullscreen, release and individual GPU pass timings remain unmeasured.

**The result varies by city mode.** The same script with two cascades at 55 m changed floating mode from 13.63 to 12.46 ms. Wall mode stayed flat at 16.66 versus 16.67 ms, with a 16.67 ms median in both runs. Check presentation waits and the giant wall draw separately there. Repeat the 140 m candidate in both modes before recommending it globally.

**Geometry experiment.** A temporary exporter applied `zones.py::quads` to the voxel definitions of 31 fully opaque prop models and rebuilt their mesh buffers. It preserved separate materials and checked bounds and surface area per material. The sum for one copy of each fell from 34,132 to 2,664 triangles (92%). A straight pipe fell from 384 to 28 and a roller slat from 248 to 20. Instance counts, visibility and other frame costs determine the real benefit. Merging alone landed inside the baseline range, so repeat the combined test before committing to an asset rebuild.

## Reproduce the slowdown

Use **45 FPS (22.22 ms)** as an intermediate goal and **60 FPS (16.67 ms)** as a proposed target for sustained play. From 30 FPS (33.33 ms), those require saving about 11.1 and 16.7 ms per frame respectively. Judge improvements on the slow scene. A fast average at spawn can hide a bad chase or a hitch while turning.

### Repeat the distant views

Use the regular player camera to retain fog, post-processing and HUD. The script resets the airborne player to the chosen position every tick so gravity cannot change the view. This adds the same debug work in each direction. Read the `info` lines at frames 565, 810 and 1055 for the diagonal, skyline and away samples. The other three lines reset the timer. To repeat the denser ground route above, set `$dense = $true`.

```powershell
$dense = $false
$scriptPath = [System.IO.Path]::GetTempFileName()
try {
    foreach ($mode in 'ground', 'floating', 'wall') {
        if ($dense -and $mode -ne 'ground') { continue }
        $wall = $mode -eq 'wall'
        $corner = if ($wall) { '110 26 88' } else { '84 26 84' }
        $angle = if ($wall) { '58 -12' } else { '45 -12' }
        $far = if ($wall) { '0 48 147' } else { '0 48 120' }
        $steps = @('wait 320')
        $views = @("$corner|$angle", "$far|0 -25", "$far|180 -25")
        if ($dense) { $views = @('0 46 65|0 -40', '0 101 10|0 -84', '0 20 85|0 -8') }
        foreach ($view in $views) {
            $point, $look = $view.Split('|')
            $steps += "look $look"
            foreach ($frames in 65, 180) {
                $steps += @("teleport $point", 'wait 1') * $frames
                $steps += 'info'
            }
        }
        Set-Content -LiteralPath $scriptPath -Encoding ascii -Value $steps
        cargo run -- --windowed --seed 1 --mode $mode --debug-file $scriptPath
    }
} finally {
    Remove-Item -LiteralPath $scriptPath
}
```

### Repeat the street-level comparison

Run this from the repository root in PowerShell. Use the second `info` line. The first discards the cab ride, loading work and the camera change. The arrival takes 4 s plus 0.8 s for the doors, about 308 scripted frames. Keep the player camera. The debug `camera` command replaces it with a camera that lacks the player effects and deactivates the 3D HUD.

```powershell
$scriptPath = [System.IO.Path]::GetTempFileName()
try {
    Set-Content -LiteralPath $scriptPath -Encoding ascii -Value @(
        'wait 320'
        'teleport 0 0.95 0'
        'look 35 8'
        'wait 40'
        'info'
        'wait 100'
        'info'
    )
    cargo run -- --windowed --seed 1 --mode ground --debug-file $scriptPath
    cargo run --release -- --windowed --seed 1 --mode ground --debug-file $scriptPath
} finally {
    Remove-Item -LiteralPath $scriptPath
}
```

Check for frame 460, position near (0, 0.9, 0), yaw 35°, pitch 8°, and no death in the log. A 240-frame sample at this spot included a death. The printed `state=Running` describes pause state only. Use a separate safe route for longer runs.

### Measure what the player experiences

1. **Identify the 30 FPS case.** Record the logged seed and mode, location, look direction, activity, build profile, display refresh, power mode and actual physical render dimensions. Compare the same scene in dev and release. `Cargo.toml` optimizes the game at level 1 in dev and dependencies at 3. Report both profiles separately.
2. **Check pacing.** In `src/main.rs`, scripts select `AutoNoVsync` and regular play uses default presentation. In `src/debug/mod.rs` each scripted frame advances 15.625 ms. At 30 FPS, automatic time runs about 2.13 fixed ticks per rendered frame on average. Compare a windowed run with automatic time and normal presentation at the same physical size. Check time waiting to present and ticks per frame before attributing a flat 30 FPS to rendering.
3. **Record distributions.** In an opt-in diagnostic run, collect the existing wall-clock deltas from `run_script` into a reusable buffer. Reset it on `info` in `src/debug/diagnostics.rs`. Report physical width and height, sample count, mean, p50, p95, p99 and frames over 33.33 and 50 ms. Exclude screenshots, pauses and loading. Stock `info` reports only the mean. The HUD in `src/ui/fps.rs` reports a rolling two-second average and 1% low. Keep instrumentation out of gameplay systems.
4. **Separate the costs.** Capture CPU timings for the fixed loop, update, extraction, visibility, render preparation and submission. Capture GPU times for shadow maps, prepasses, opaque and transparent geometry, post-processing and HUD. Record triangles, visible instances, batches and draws per pass. Compare CPU and GPU timelines for overlap. Avoid summing concurrent work. Recheck the winning build without tracing.
5. **Cover real play.** Start with seed 1 in ground, wall and floating modes, then add the reported slow seed. Include an open vista, an indoor view, a turn across dense pipes, a scan and a chase through a door. Time the first scan separately from warmed scans. For each route, record the starting pose and inputs, verify the ending pose and life state, and discard mismatched runs. Keep camera, resolution, settings and power conditions fixed.
6. **Decide with repeats.** Alternate baseline and candidate for at least three pairs. Use 1,000 or more measured frames per safe route for tail latency. Compare the median of run means and the run-to-run spread. For a sustained FPS change, aim for at least 5% lower mean time beyond baseline variation with no repeatable p95 regression. For a hitch fix, require a repeatable reduction in p99 and slow-frame counts. Retest combinations directly because savings can overlap.

## Implementation order

### 1. Reduce moon shadow work

**Where** — `src/rendering/lighting.rs`, `setup_night_light`. The current moon uses Bevy's four desktop cascades with 2048² shadow maps, an 8 m first split and a 140 m maximum. Each cascade can draw geometry again. The old 99 × 99 m comment predates the current block dimensions. Size shadow coverage by what the player can see.

- [ ] Keep illumination, moon direction, ambient light, fog and the first split fixed. In `CascadeShadowConfigBuilder`, compare `num_cascades` of 4, 3 and 2 at the same distance. Then test `maximum_distance` of 140, 80 and 55 m at the preferred count. Use `shadow_maps_enabled: false` only to estimate the full cost.
- [ ] For the best two candidates, compare the default map size against `DirectionalLightShadowMap { size: 1024 }` separately. Inspect GPU shadow time, visible casters per cascade and CPU shadow preparation. If reducing resolution barely helps, focus on caster count and geometry.
- [ ] Capture matching views outside the timed interval. Walk past the last cascade boundary, turn slowly under pipe grids, and inspect stairs, rooftop edges, glass doorways, moving lifts and the giant wall. Reject distracting transitions, crawling edges or loss of depth cues. Preserve the current look as the reference until a quality trade-off is approved.

### 2. Reduce per-pixel cost where it matters

**Where** — `src/rendering/camera_effects.rs`, `src/main.rs`, `src/ui/hud/mod.rs`.

- [ ] Check the actual window and camera target dimensions after startup and resizing. Repeat a fixed view at 100%, 75% and 50% of each dimension with the same aspect ratio and presentation. If frame time barely changes, prioritize geometry and CPU work over lowering resolution.
- [ ] Compare medium screen-space ambient occlusion (SSAO) with `Low` and a run that omits the component at camera creation. Keep `Msaa::Off` and FXAA fixed. Measure prepasses too. Omitting SSAO can change their cost. Compare contact shadows under furniture and on stair edges.
- [ ] If GPU traces still show expensive full-screen passes, isolate bloom, chromatic aberration and FXAA one at a time. When omitting chromatic aberration, also skip its updater. Test sprinting, crouching and post-fall double vision. The dizzy pass already runs only when needed.
- [ ] If resolution dominates after those tests, prototype a lower-resolution world target while keeping text and HUD sharp. Verify scan silhouettes, HUD layering, crosshair alignment, menu input and resize behavior. Avoid adding an explicit `DepthPrepass` to the scan path. The project records a Bevy 0.20.1 regression that blanked the player view with the overlay camera.

### 3. Cut repeated geometry without changing the city

**Where** — `tools/blender/props.py` exports individual voxel faces. `tools/blender/zones.py::quads` already merges coplanar faces of the same colour. Terrain already has a similar optimization in `src/world/faces.rs`.

- [ ] Start with the six pipe models, poles and shutter slats. Reuse the rectangle merger for fully opaque models only. Preserve material boundaries, flat normals, winding, 9 cm voxel scale, axes and custom origins. Keep the existing path for transparent models until tests cover opaque faces behind glass.
- [ ] Regenerate GLBs in a scratch directory. Compare per-material bounds and exposed surface area, then inspect elbows, paired pipes, cab interiors and animated doors. Check for cracks and missing back faces. Count visible triangles in the main and shadow passes, weighted by instance count.
- [ ] Measure geometry alone before changing materials. If render preparation is expensive, test the zone exporter's vertex-colour approach for compatible opaque primitives. Keep transparent and emissive materials separate. Compare primitives, extracted entities, batches and draws. Test back-face culling separately on closed meshes with verified winding.
- [ ] For ground and wall modes, inspect `src/world/structure/spawn.rs::spawn_structure`. It builds a fresh mesh per member. Reuse mesh handles for equal kind and integer extents within the city. Preserve each member's transform, entity and collider for removal. Check actual batching and frame times before keeping the change.
- [ ] For skyline views, test distance-based detail on wires and small props first. At 1440p with a 75° vertical field of view, a 4.5 cm wire spans roughly 0.7 pixels at 60 m near screen centre. Try fewer bends or a gradual transition over 50–70 m. Apply Bevy `VisibilityRange` to actual mesh children, with region-local origins or `use_aabb` for world-space vertices. Fog in `src/rendering/palette.rs` reaches only 55% opacity. A hard cutoff will expose gaps. Preserve platform and support silhouettes, emissive lights, scan cues, interaction and physics. Time both directions again and check for visible popping while approaching the city.

### 4. Investigate only the costs that remain visible in traces

| Trigger | Experiment | Correctness check |
|---|---|---|
| Large wire draws in multiple cascades | In `src/world/power/spawn.rs`, all wires share one mesh. First measure a wire-only `NotShadowCaster` experiment. Then group complete spans by midpoint into 16-tile and 32-tile regions with shared material and bounds covering every vertex. Compare extra draws against culled triangles. | Keep `PowerMap`, power switching, sag, terminals and the shared compound collider unchanged. Check long spans across region boundaries and provide for rebuilding affected regions after edits. |
| High fixed-tick time during patrol | In `src/enemies/mod.rs::act`, count panel exclusions and door comparisons. Build the obstacle filter lazily when a search needs it. Index doorway crossings by height and both tile endpoints, then query the current door state by entity. | Match `Doorway::crossed_by` in both directions, including diagonal steps. Invalidate on a changed doorway, removal or city replacement. |
| Chase or return-home spikes | In `src/enemies/path.rs::find`, record elapsed time, nodes and shape queries by search type. Chase searches have a 1,500-node limit. Return-home searches have no limit. Reuse search buffers and the sphere shape. Cache swing-leaf steps while the relevant geometry is unchanged. | Keep occupancy answers local to each search so moving crates remain obstacles. Preserve the goal exception, diagonal checks, door opening and the ability to get home. |
| High interaction cost in dense rooms | In `src/interaction/mod.rs::update_focus`, count scanned targets, close candidates and time spent. Test squared-distance rejection with a precomputed local bound before considering a spatial index. | Preserve the 2.2 m reach, thin switch targets, closest-hit order and occlusion. The current code already casts only for the best candidate. |

## Acceptance and rollout

- Keep changes independently reversible. For each comparison, record commit, profile, seed, mode, physical size, route, candidate, mean/p95/p99 in ms, slow-frame count, CPU/GPU timings and visual findings.
- Recheck death, restart, return to menu and a different seed. Confirm there are no stale render handles or cached doors. Run relevant filters such as `cargo test world::power::`, `cargo test world::doors::`, `cargo test enemies::` and `cargo test ui::hud::` for touched systems. Run `cargo fmt --check` and `cargo clippy --all-targets` for Rust changes.
- Keep the simulation rate, movement, collision geometry, enemy behavior and seeded layout unchanged. The repository already records negligible improvement from removing static bodies and limited gains from disabling lamps. Keep the shared terrain collider to avoid seams and preserve switchable lights.
- Stop once the agreed target holds on the slow routes. If it still misses, report the remaining frame-time gap and the most expensive measured pass before proposing a larger rendering change.
