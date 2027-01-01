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
- `debug.rs`: plays a `--debug` script, see below.

`cargo test` runs the player against real physics without a window.

## Debugging

`--debug` plays a script in the real game, then exits:

```
cargo run -- --windowed --debug "wait 60; info; shot out/a.png; hold KeyW 64; camera 45 32 55 4 -2 4; shot out/b.png"
```

Steps are separated by `;` and run in order.

| Step | Effect |
|---|---|
| `wait FRAMES` | Lets the game run. |
| `shot PATH.png` | Saves a screenshot, creating directories. Game time stands still meanwhile. |
| `info` | Prints frame, position, velocity, grounded, yaw and pitch, pause state, entity count and average wall-clock frame time since the last `info`. |
| `hold KEY FRAMES` | Holds a key, named as in Bevy's `KeyCode`: `KeyW`, `Space`, `Escape`. |
| `tap X Y` | Touches the window for one frame, at fractions 0..1 of its size from the top left. |
| `look YAW PITCH` | Turns the player, in degrees. Positive is left and up. |
| `teleport X Y Z` | Puts the player's centre at a point, at rest. |
| `camera X Y Z TX TY TZ` | Views from a point towards a target. |
| `camera player` | Returns to the player's view. |

Every frame advances the game by 1/64 s, so a script always gives the same result. Real keyboard, mouse, touch and gamepad input is ignored, losing focus does not pause, and the cursor stays free. Pausing takes effect one frame after the key or tap: add `wait 1` before `info`.
Paths cannot contain spaces. The exit code is nonzero if the script is malformed or a screenshot cannot be saved.
