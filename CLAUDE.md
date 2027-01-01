# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

First-person demo on Bevy 0.20 and Avian 0.8 (physics). See `README.md` for the controls and a per-file summary; update both there when they change.

> **Keep in sync with [AGENTS.md](AGENTS.md).** Update shared repository guidance in both files together, adapting tool-specific instructions for each agent.

> **Architecture and style decisions belong to the user.** If the user leaves a decision open, ask and wait for their answer before proceeding with work that depends on it, unless they explicitly delegate the decision.

## Working rules

**Keep code modular.** The feature set will keep growing. A new concern gets its own module and plugin, registered in `src/main.rs`, and talks to the others through shared resources, states and system sets. When a file takes on a second concern, split it into a directory module like `player/`.

**Use graphify (mandatory).** Query the graph before searching or reading files to learn how code connects, and run `graphify update .` after changing code (no LLM needed).

```
graphify update .               # build or refresh graphify-out/ (gitignored, so build it in a fresh clone)
graphify def NAME               # where NAME is defined
graphify callers NAME           # call sites; check before changing a function
graphify query "<question>"     # how a feature spans files
```

If the command is missing: `uv tool install graphifyy` (double y), then `graphify install`.

**Use the Rust plugin (mandatory).** `rust-analyzer-lsp` is enabled in `.claude/settings.json`. Use its LSP tool for definitions, references, types and diagnostics. On a new machine:

```
rustup component add rust-analyzer
claude plugin install rust-analyzer-lsp@claude-plugins-official --scope project
```

**Delegate to subagents.** This is a standing request from the user to spawn them.

- Always hand small or disconnected tasks to subagents.
- For complicated tasks, run a fleet: split the work into independent parts and run them in parallel. Agents that edit at the same time must not share files; otherwise give each its own worktree.
- Use Sonnet for most tasks, and a stronger model only for complicated ones.
- The main agent reviews all the code that comes back. If it has any flaws, the main agent rewrites it itself instead of sending it back.

## Commands

```
cargo run
cargo test
cargo test player::tests::jumps_once_and_lands   # one test
cargo test pause::                               # one module
cargo clippy --all-targets
cargo fmt
cargo run -- --windowed --debug "wait 60; info; shot out/a.png"
```

To see or measure the running game, use a `--debug` script instead of editing `main.rs`. Always add `--windowed`. The steps are in `README.md` under "Debugging". Write screenshots outside the repository or delete them afterwards.

Dependencies build at `opt-level = 3` even in dev, so the first build is slow and later ones are fast. On Windows, `.cargo/config.toml` links with `rust-lld`.

## Architecture

Each concern is a plugin registered in `src/main.rs`. Plugins communicate through two shared types, not by calling each other: the `PlayerInput` resource and the `PauseState` state.

**Input flow.** Devices → `PlayerInput` → gameplay. Gameplay never reads devices; only the pause menu does, for its own toggle and navigation.

- Writers run in the `GatherInput` set, in `RunFixedMainLoop` before the fixed loop. `gather_input` overwrites `movement` and `look` each frame; any other source (see `touch.rs`) must run `.after(gather_input)` and add to the result.
- `look` is per frame and is consumed after `GatherInput`, outside the fixed loop. `movement` and `jump` are consumed in `FixedUpdate`.
- `jump` is latched until `FixedLast`, because a frame may contain no fixed tick. New one-shot actions need the same: set with `|=`, cleared in `clear_pressed_actions`.
- `GatherInput` does not run while paused, nor on the frame `PauseState` changes, so the press that resumes the game does not also jump.

**Pausing.** `PauseState::Paused` pauses `Time<Virtual>`, which stops physics, `FixedUpdate` and anything driven by `Res<Time>`. Systems in `Update` still run, so they must use `Time` or a run condition to stop. Other modules react with `OnEnter`/`OnExit(PauseState::…)`.

**Player.** The physics body never rotates; facing lives in `LookAngles`, and only the child camera is turned. Movement sets `LinearVelocity` directly and does all the braking, so the body has zero friction. Grounding comes from a `ShapeCaster` on the body. While grounded, vertical velocity follows the ground and gravity is off, so stairs and slopes feel smooth; a rising jump is exempt. `player/death.rs` respawns the player at the spawn point when below `DeathHeight`.

**World.** `WorldPlugin` inserts a generated `HyperMap` resource and spawns one mesh per chunk, but a single static collider for the whole map, because chunk seams would trip the player.

- `world/map.rs` is pure data, modelled on the map in the sibling project `crowd2x` with height added: sparse 16x16-tile chunks of `Tile { ground, height, stairs }`, addressed by `IVec2` (x is world X, y is world Z). A column holds any number of tiles, at most one per height layer.
- A tile is 0.9 m wide and a layer 0.9 m high (`TILE_SIZE` = `LAYER_HEIGHT` = half the player's height). A tile is 5x5 subtiles, the minimum width of anything; change that only through `SUBTILES`.
- Heights are integers in subheights, 10 per layer (`2 * SUBTILES`). A stairs tile climbs `STAIRS_RISE` (half a layer, about 27 degrees); `height` is its low edge and `stairs` points uphill.
- Tiles are slabs `THICKNESS` thick with open air below. Platform levels are `LEVEL` subheights (4 layers, 3.6 m) apart. `HyperMap::joined` says whether a neighbour's surface continues a tile.
- `world/generator.rs` builds a seeded city (`SEED` in `world/mod.rs`): squares on 5x5 blocks and 5 levels, linked by streets. A street or square is only built where every column keeps 3 layers of headroom, and building continues until each level has enough squares. The spawn square is at the origin, level 0, height 0.
- `WorldPlugin` also inserts `DeathHeight`, 10 platform levels below the lowest tile.
- `world/mesh.rs` draws stairs as voxel steps with vertex colours, while the trimesh collider makes them smooth slopes. The two differ on purpose.

**Debug runs.** `debug.rs` is inert without `--debug`. Its `run_script` runs in `First`, before time advances, and sends ordinary keyboard and touch messages, so scripted input takes the same path as real input, which it drops. Time is frozen while a screenshot is pending, to keep runs reproducible. Gameplay code must not depend on the `Script` resource; only `pause_on_focus_loss` and `capture_cursor` check it, so a debug run neither pauses on focus loss nor takes the cursor.

## Tests

Tests are headless: each builds an `App` from `MinimalPlugins` plus only the plugins it needs, and drives it with `app.update()`. A plugin that starts using a new resource or message may need it added to the `app()` helpers in `pause.rs`, `touch.rs` and `player/tests/mod.rs`. State changes apply on the next `update()`, so pause tests run two frames per key press. Player tests use real physics with a manual clock of one 1/64 s tick per update.
