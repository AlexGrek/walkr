# walkr

First-person demo on Bevy 0.20 and Avian 0.8. Start it with `cargo run`. It opens fullscreen; `cargo run -- --windowed` opens it in a window.

You walk a voxel cyberpunk city where it is always night: floating platforms on five levels, joined by streets and stairs. Falling off drops you to a lower platform — hard landings cost health, which regenerates after a few safe seconds — or to your death and a respawn at the start. The city is generated from a random seed on every run, and the log prints it; `cargo run -- --seed 42` builds the same city every time.

| Action | Keyboard / mouse | Gamepad | Touch |
|---|---|---|---|
| Move | WASD | Left stick | Joystick, bottom left |
| Sprint | Left Shift (hold or toggle, see [Settings](#settings)), moving forward | Click left stick (L3) to start, again to stop; lasts while pointing forward | Push joystick well past its edge, forward |
| Look | Mouse | Right stick | Drag anywhere else |
| Jump (also stands up from a crouch or slide) | Space | South (A / Cross) | Jump button |
| Crouch (toggle) | C | East (B / Circle) | Crouch button |
| Slide | Crouch at 75% of sprint speed or more | Crouch at 75% of sprint speed or more | Crouch at 75% of sprint speed or more |
| Pause / resume | Esc | Start | Menu button, top right |
| Menu | Mouse, or arrows and Enter | D-pad and South | Tap |
| Restart after death | Mouse, Enter or Space | South or West (X / Square) | Tap |

The mouse is captured while playing and released while paused. Losing window focus also pauses.
The touch controls appear on the first touch.

## Settings

Options live in `settings.toml` in the repository root, next to `assets/` (beside the executable in a shipped build). It is read once at startup. A missing file or key means the default. A malformed file or an unknown key logs an error, and all defaults are used.

| Key | Values | Effect |
|---|---|---|
| `sprint` | `"hold"` (default), `"toggle"` | How Left Shift sprints. With `"toggle"`, press it while moving forward to start; press it again, stop moving forward or crouch to end. |

The gamepad stick click always toggles.

## Layout

Each concern is a plugin registered in `src/main.rs`.

- `input.rs`: devices to `PlayerInput`. Add new actions and bindings here; gameplay never reads devices.
- `settings.rs`: parses `settings.toml` into the `Settings` resource; defaults live in its `Default` impls. Add new user options there.
- `touch.rs`: on-screen joystick, jump, crouch and menu buttons and drag to look (pushing the joystick far forward sprints); adds to `PlayerInput`.
- `pause.rs`: `PauseState` and the pause menu. Pausing stops virtual time, which halts physics and the lamps.
- `death_screen.rs`: pixelated blood runs down the screen for a second after death, then a Restart button.
- `health_bar.rs`: thin, translucent 3D health bar in the top-left corner. Its fill shifts from cyan through amber to red as health drops, and a spring makes it trail fast turns.
- `awake.rs`: blocks display and system sleep while playing, not while paused.
- `player/`: the body and camera (`mod.rs`), `look.rs`, `movement.rs` (tuning in `MovementSettings`; walking and sprint inertia), `crouch.rs` (crouching: shorter body, slower walk, vignette), `slide.rs` (sliding out of a fast sprint), `health.rs` (fall damage and delayed regeneration), `death.rs` (falling and respawn).
- `world/`: the city. `map.rs` is `HyperMap`, a chunked grid of tiles with heights; `generator.rs` fills it; `mesh.rs` builds the voxel meshes and the collider; `mod.rs` spawns them from the seed that `main.rs` takes from `--seed` or picks at random.
- `props.rs`: voxel models scattered over the city, so far chairs on paved squares, each with a box collider. Models live in `assets/models/` as `.glb`, built at 10x10 voxels per tile (the map itself is 5x5); `tools/blender/chair.py` regenerates the chair with `blender -b --factory-startup -P tools/blender/chair.py`.
- `fallback.rs`: a model that fails to load is drawn as a red block of its size (put `FallbackBox` next to its `WorldAssetRoot`), and an image that fails to load becomes solid purple under the same handle. Both log an error.
- `lighting.rs`: fixed night lighting and orbiting neon lamps.
- `debug.rs`: loads and plays debug scripts. See [Debugging](#debugging).
- `tools/debug_scripts/`: example scripts that can run individually or in sequence.

`cargo test` runs the player against real physics without a window.

## Debugging

Write debug steps in a temporary UTF-8 file and pass its path to `--debug-file`. This PowerShell example creates and removes the temporary file.

```powershell
$scriptPath = [System.IO.Path]::GetTempFileName()
try {
    Set-Content -LiteralPath $scriptPath -Encoding utf8 -Value 'wait 60', 'info'
    cargo run -- --windowed --seed 1 --debug-file $scriptPath
} finally {
    Remove-Item -LiteralPath $scriptPath
}
```

Pass multiple paths to chain scripts in the order listed. The game loads every file before starting, carries state across the files, and exits after the last step. Quote any script path that contains spaces.

```text
cargo run -- --windowed --seed 1 --debug-file tools/debug_scripts/spawn.txt tools/debug_scripts/walk.txt
```

In files, separate steps with newlines or `;`. For a quick inline script, use `--debug "wait 60; info"` with `;` between steps.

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

Every frame advances the game by 1/64 s, so a script with a `--seed` always gives the same result. Real keyboard, mouse, touch and gamepad input is ignored, losing focus does not pause, and the cursor stays free. Pausing takes effect one frame after the key or tap: add `wait 1` before `info`.
Screenshot paths in `shot` cannot contain spaces. The exit code is nonzero if a script file cannot be read, a script is malformed, or a screenshot cannot be saved.
