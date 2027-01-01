# walkr repository guidance

walkr is a first-person demo built on Bevy 0.20 and Avian 0.8. The player explores a voxel city at night, with five levels of floating platforms joined by streets and stairs. The fixed seed makes the city repeatable. See [README.md](README.md) for the controls and source layout. Update the controls table and file summary when they change.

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
cargo run -- --windowed --debug "wait 60; info; shot out/a.png"
cargo test
cargo test player::tests::jumps_once_and_lands
cargo test pause::
cargo clippy --all-targets
cargo fmt
```

To see or measure the running game, use a `--debug` script instead of editing `src/main.rs`, always with `--windowed`. The steps are in `README.md` under "Debugging". Write screenshots outside the repository or delete them afterwards. Gameplay code must not depend on the `Script` resource in `src/debug.rs`; only `pause_on_focus_loss` and `capture_cursor` check it, so a debug run neither pauses on focus loss nor takes the cursor.

`cargo run` starts fullscreen. Dependencies build at `opt-level = 3` in the dev profile, so expect a slow first build. On Windows, `.cargo/config.toml` selects `rust-lld`.

## Architecture

Plugins in `src/main.rs` coordinate primarily through the `PlayerInput` resource and the `PauseState` state.

### Input and pause

- Route device input through `PlayerInput`. The pause menu reads devices directly for its own toggle and navigation.
- Input writers run in `GatherInput` in `RunFixedMainLoop` before the fixed loop. `gather_input` overwrites `movement` and `look` each frame. Additional sources such as `src/touch.rs` run `.after(gather_input)` and add to those values.
- Consume `look` once per frame after `GatherInput`, outside the fixed loop. Consume `movement` and `jump` in `FixedUpdate`. A frame may have no fixed tick, so latch one-shot actions with `|=` and reset them in `clear_pressed_actions` in `FixedLast`.
- `GatherInput` skips paused frames and the frame when `PauseState` changes. This keeps the resume press from also triggering a jump.
- `PauseState::Paused` pauses `Time<Virtual>`, which halts physics and `FixedUpdate`. Systems in `Update` still run, so systems that should pause must use `Time` or a run condition. Use `OnEnter` and `OnExit` to react to pause transitions. The cursor is captured during play, and losing window focus pauses the game. `src/awake.rs` blocks display and system sleep during play.

### Player

- The physics body stays upright and unrotated. `LookAngles` stores facing and rotates the child camera.
- Movement sets `LinearVelocity` directly and handles braking. The body has zero friction. Tune movement through `MovementSettings` in `src/player/movement.rs`.
- A body-mounted `ShapeCaster` detects ground. While grounded, vertical velocity follows the surface and gravity is disabled. A rising jump is exempt.
- When the player falls below `DeathHeight`, `src/player/death.rs` returns them to the spawn point.

### World

- `WorldPlugin` builds a seeded `HyperMap` and one visual mesh per chunk. It uses a single static collider for the whole map so chunk seams do not trip the player.
- `src/world/map.rs` stores sparse 16×16-tile chunks. Each `IVec2` column maps x to world X and y to world Z and can hold multiple `Tile { ground, height, stairs }` values, at most one per height layer.
- `TILE_SIZE` and `LAYER_HEIGHT` are both 0.9 m, half the player height. Each tile has 5×5 subtiles. Change the minimum feature width through `SUBTILES`.
- Heights use integer subheights, with `2 * SUBTILES` per layer. Stairs rise by `STAIRS_RISE`, half a layer. `height` gives the low edge and `stairs` points uphill.
- Tiles are slabs of thickness `THICKNESS` with open air beneath them. Platform levels sit `LEVEL` subheights apart (four layers, or 3.6 m). `HyperMap::joined` checks whether a neighbor continues the surface.
- `src/world/generator.rs` uses `SEED` from `src/world/mod.rs` to place squares on 5×5 blocks across five levels and join them with streets. Squares and streets require three layers of headroom in every column. Generation continues until each level has enough squares. The spawn square is at the origin on level 0 at height 0.
- `WorldPlugin` inserts `DeathHeight` ten platform levels below the lowest tile. `src/world/mesh.rs` renders stairs as vertex-colored voxel steps and builds smooth slopes in the collider.

## Tests

Tests run headless. Build an `App` from `MinimalPlugins` plus the plugins under test, then drive it with `app.update()`. If a plugin starts using a resource or message, update the relevant `app()` helpers in `src/pause.rs`, `src/touch.rs`, and `src/player/tests/mod.rs`.

State changes apply on the next update, so pause tests run two updates per key press. Player tests use real physics with a manual clock of one 1/64-second tick per update.
