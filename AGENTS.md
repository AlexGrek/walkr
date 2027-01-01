# walkr repository guidance

walkr is a first-person demo built on Bevy 0.20 and Avian 0.8. The player explores a voxel city at night, with five levels of floating platforms joined by streets and stairs. Each run uses a random seed unless `--seed N` is given, and the seed is logged. See [README.md](README.md) for the controls and source layout. Update the controls table and file summary when they change.

> **Keep in sync with [CLAUDE.md](CLAUDE.md).** Update shared repository guidance in both files together, adapting tool-specific instructions for each agent.

> **Architecture and style decisions belong to the user.** If the user leaves a decision open, ask and wait for their answer before proceeding with work that depends on it, unless they explicitly delegate the decision.

## Conversation style

Load and follow the `business-brief` skill at `~/.codex/skills/business-brief/SKILL.md` in every conversation.

## Working rules

- **Keep code modular.** Give each new concern its own module and plugin. Register plugins in `src/main.rs` and coordinate through shared resources, states, and system sets. Split files that take on a second concern into directory modules like `src/player/`.
- **Use Graphify.** Query the graph before searching or reading source files. Check callers before changing a function. Run `graphify update .` after code changes. The generated `graphify-out/` directory is ignored by Git, so build it in a fresh clone.
- **Use rust-analyzer for Rust work.** Use an available LSP client for definitions, references, types, and diagnostics. If the session has no LSP client, use Graphify for navigation and `rust-analyzer diagnostics .` for diagnostics.
- **Delegate to subagents.** Hand small or disconnected tasks to subagents. For complicated work, split independent parts across agents and run them in parallel. Give concurrent editors disjoint files or separate worktrees. Use the default model for routine work and reserve stronger models for complicated work when model selection is available. The main agent reviews all returned code and fixes issues directly.

```text
graphify query "<question>"
graphify def NAME
graphify callers NAME
graphify update .
```

If Graphify is missing, run `uv tool install graphifyy` and then `graphify install --platform codex`. Install rust-analyzer with `rustup component add rust-analyzer` if needed.

## Commands

```text
cargo run
cargo run -- --windowed
cargo run -- --windowed --seed 1 --debug-file tools/debug_scripts/spawn.txt tools/debug_scripts/walk.txt
cargo test
cargo test player::tests::jumps_once_and_lands
cargo test pause::
cargo clippy --all-targets
cargo fmt
```

To see or measure the running game, write a temporary script file and pass its path to `--debug-file`. Pass multiple paths to run them in order in the same game. Always add `--windowed` and use `--seed N` for a reproducible city. The steps are in `README.md` under "Debugging". Write screenshots outside the repository or delete them afterwards. Gameplay code must not depend on the `Script` resource in `src/debug.rs`; only `pause_on_focus_loss` and `capture_cursor` check it, so a debug run neither pauses on focus loss nor takes the cursor.

`cargo run` starts fullscreen. Dependencies build at `opt-level = 3` in the dev profile, so expect a slow first build. On Windows, `.cargo/config.toml` selects `rust-lld`.

## Architecture

Plugins in `src/main.rs` coordinate primarily through the `PlayerInput` resource and the `PauseState` and `LifeState` states.

### Input and pause

- Route device input through `PlayerInput`. The pause menu reads devices directly for its own toggle and navigation.
- Input writers run in `GatherInput` in `RunFixedMainLoop` before the fixed loop. `gather_input` overwrites `movement` and `look` each frame. Additional sources such as `src/touch.rs` run `.after(gather_input)` and add to those values.
- Consume `look` once per frame after `GatherInput`, outside the fixed loop. Consume `movement` and `jump` in `FixedUpdate`. A frame may have no fixed tick, so latch one-shot actions with `|=` and reset them in `clear_pressed_actions` in `FixedLast`. `sprint` is a held level that `gather_input` rewrites each frame like `movement`, not latched like `jump`; gameplay reads `PlayerInput::sprinting()`, which also requires forward movement. `src/settings.rs` (`SettingsPlugin`) reads `settings.toml` once at startup into the `Settings` resource, which picks hold or toggle for the keyboard sprint; add new user options there, with defaults in their `Default` impls (`InputPlugin` falls back to `Settings::default()`, so headless tests need no file).
- `GatherInput` skips paused frames and the frame when `PauseState` changes. This keeps the resume press from also triggering a jump.
- `PauseState::Paused` pauses `Time<Virtual>`, which halts physics and `FixedUpdate`. Systems in `Update` still run, so systems that should pause must use `Time` or a run condition. Use `OnEnter` and `OnExit` to react to pause transitions. The cursor is captured during play, and losing window focus pauses the game. `src/awake.rs` blocks display and system sleep during play.

### Player

- The physics body stays upright and unrotated. `LookAngles` stores facing and rotates the child camera.
- Movement sets `LinearVelocity` directly and handles braking. The body has zero friction. Tune movement through `MovementSettings` in `src/player/movement.rs`. Sprinting works only forwards; starting it while crouched stands up, and crouching ends it. `walk` gives the player inertia by current speed: `ground_acceleration` up to walking speed and the weaker `sprint_acceleration` above it, so momentum outlasts the sprint key, while crouching, the slowest, stops shortest.
- Pressing crouch on the ground at 75% of sprint speed or more slides; any slower it is an ordinary crouch. `src/player/slide.rs` owns the `Slide` component (when a slide starts and ends), and `walk` slows it evenly by `MovementSettings::slide_deceleration`, only on the ground and without steering; that value is the same on every floor for now but is meant to depend on the floor later. A slide ends in a crouch at crouching speed, or early, standing up, on another crouch press, a new sprint or a jump; `src/player/crouch.rs` eases the body to 0.81 m while sliding (crouching is 1.08 m), and a low ceiling keeps it there afterwards. Jumping from the ground while crouched or sliding stands up and jumps in the same press; under a low ceiling the body stays crouched.
- A body-mounted `ShapeCaster` detects ground. While grounded, vertical velocity follows the surface and gravity is disabled. A rising jump is exempt.
- `src/player/crouch.rs` toggles crouching with eased progress. It swaps the collider and ground caster for a shorter body while keeping the feet in place, scales walking speed, and sets the camera's eye height and `Vignette`, interpolated between fixed ticks. Standing up casts upwards each tick, and a ceiling in the way turns the attempt back into a crouch. Use `Crouch::height` rather than `HEIGHT` for the body's current height.
- `src/player/health.rs` owns `Health`: drops past one platform level deal fall damage, reaching zero sets `LifeState::Dead`, and health regenerates after a safe delay. `src/health_bar.rs` (`HealthBarPlugin`) renders a thin, translucent 3D bar in the top-left corner on an overlay `Camera3d`. Its fill shifts from cyan through amber to red as health drops. An underdamped spring makes the bar trail fast camera rotations with slight overshoot, and camera translations leave it in place.
- `src/player/death.rs` owns `LifeState`. Running out of `Health` or falling below `DeathHeight` makes the player `Dead`, and `src/death_screen.rs` shows the blood and a Restart button. Setting `Respawning` makes the next fixed tick insert `initial_state()` again and return to `Alive`. Put any player component that play changes in that bundle. `GatherInput` runs only while `Alive` and skips the frame when `LifeState` changes.

### World

- `WorldPlugin` builds a seeded `HyperMap` and one visual mesh per chunk. It uses a single static collider for the whole map so chunk seams do not trip the player.
- `src/world/map.rs` stores sparse 16×16-tile chunks. Each `IVec2` column maps x to world X and y to world Z and can hold multiple `Tile { ground, height, stairs }` values, at most one per height layer.
- `TILE_SIZE` and `LAYER_HEIGHT` are both 0.9 m, half the player height. Each tile has 5×5 subtiles. Change the minimum feature width through `SUBTILES`.
- Heights use integer subheights, with `2 * SUBTILES` per layer. Stairs rise by `STAIRS_RISE`, half a layer. `height` gives the low edge and `stairs` points uphill.
- Tiles are slabs of thickness `THICKNESS` with open air beneath them. Platform levels sit `LEVEL` subheights apart (four layers, or 3.6 m). `HyperMap::joined` checks whether a neighbor continues the surface.
- `src/world/generator.rs` uses `WorldPlugin::seed` (from `--seed N`, otherwise random, chosen in `src/main.rs`) to place squares on 5×5 blocks across five levels and join them with streets. Squares and streets require three layers of headroom in every column. Generation continues until each level has enough squares. The spawn square is at the origin on level 0 at height 0.
- `WorldPlugin` inserts `DeathHeight` ten platform levels below the lowest tile. `src/world/mesh.rs` renders stairs as vertex-colored voxel steps and builds smooth slopes in the collider.
- `src/props.rs` (`PropsPlugin`, given the world seed) scatters voxel models from `assets/models/*.glb` over paved, flat tiles, keeping 2 tiles around spawn free. Map elements are 5×5 subtiles, but 3D objects are 10×10 voxels per tile (9 cm voxels). Each prop is a static body with one box collider. Models are made headless with Blender scripts in `tools/blender/` (origin at the feet, centred) and loaded through `GltfAssetLabel::Scene(0)` into a `WorldAssetRoot`. Spots are sorted before random choice so the seed alone decides.
- `src/fallback.rs` (`FallbackPlugin`) makes missing assets visible: a model with a `FallbackBox` next to its `WorldAssetRoot` becomes a red unlit block of that size, and any `Image` that fails to load is replaced in place, under the same handle, with a purple one. New props must add `FallbackBox`.

## Tests

Tests run headless. Build an `App` from `MinimalPlugins` plus the plugins under test, then drive it with `app.update()`. If a plugin starts using a resource or message, update the relevant `app()` helpers in `src/pause.rs`, `src/touch.rs`, and `src/player/tests/mod.rs`.

State changes apply on the next update, so pause tests run two updates per key press. Player tests use real physics with a manual clock of one 1/64-second tick per update.
