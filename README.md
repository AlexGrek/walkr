# walkr

First-person demo on Bevy 0.20 and Avian 0.8. Start it with `cargo run`. It opens fullscreen; `cargo run -- --windowed` opens it in a window.

You walk a voxel cyberpunk city where it is always night: floating platforms on five levels, joined by streets and stairs. Falling off drops you to a lower platform, or to your death and a respawn at the start. The city is randomly generated from a fixed seed, so it is the same on every run.

| Action | Keyboard / mouse | Gamepad | Touch |
|---|---|---|---|
| Move | WASD | Left stick | Joystick, bottom left |
| Look | Mouse | Right stick | Drag anywhere else |
| Jump | Space | South (A / Cross) | Jump button |
| Pause / resume | Esc | Start | Menu button, top right |
| Menu | Mouse, or arrows and Enter | D-pad and South | Tap |

The mouse is captured while playing and released while paused. Losing window focus also pauses.
The touch controls appear on the first touch.

## Layout

Each concern is a plugin registered in `src/main.rs`.

- `input.rs`: devices to `PlayerInput`. Add new actions and bindings here; gameplay never reads devices.
- `touch.rs`: on-screen joystick, jump and menu buttons and drag to look; adds to `PlayerInput`.
- `pause.rs`: `PauseState` and the pause menu. Pausing stops virtual time, which halts physics and the lamps.
- `awake.rs`: blocks display and system sleep while playing, not while paused.
- `player/`: the body and camera (`mod.rs`), `look.rs`, `movement.rs` (tuning in `MovementSettings`), `death.rs` (falling and respawn).
- `world/`: the city. `map.rs` is `HyperMap`, a chunked grid of tiles with heights; `generator.rs` fills it; `mesh.rs` builds the voxel meshes and the collider; `mod.rs` spawns them and holds `SEED`.
- `lighting.rs`: fixed night lighting and orbiting neon lamps.

`cargo test` runs the player against real physics without a window.
