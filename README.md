# walkr

First-person demo on Bevy 0.20 and Avian 0.8. Start it with `cargo run`.

| Action | Keyboard / mouse | Gamepad |
|---|---|---|
| Move | WASD | Left stick |
| Look | Mouse | Right stick |
| Jump | Space | South (A / Cross) |
| Pause / resume | Esc | Start |
| Menu | Mouse, or arrows and Enter | D-pad and South |

The mouse is captured while playing and released while paused. Losing window focus also pauses.

## Layout

Each concern is a plugin registered in `src/main.rs`.

- `input.rs`: devices to `PlayerInput`. Add new actions and bindings here; gameplay never reads devices.
- `pause.rs`: `PauseState` and the pause menu. Pausing stops virtual time, which halts physics and lighting.
- `player/`: the body and camera (`mod.rs`), `look.rs`, `movement.rs` (tuning in `MovementSettings`).
- `world.rs`: arena and seeded random cubes.
- `lighting.rs`: day/night cycle and orbiting lamps.

`cargo test` runs the player against real physics without a window.
