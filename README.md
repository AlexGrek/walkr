# walkr

First-person demo on Bevy 0.20 and Avian 0.8. Start it with `cargo run`. It opens fullscreen; `cargo run -- --windowed` opens it in a window.

You walk a voxel cyberpunk city where it is always night: platforms on five levels, joined by streets and stairs, with short runs of wall scattered over them and now and then a roofless room with a doorway on a square. Falling off drops you to a lower platform — hard landings cost health, which regenerates after a few safe seconds — or to your death and a respawn at the start. Choose Random world, type a seed and press Enter, or pick one of the seven most recent seeds when walkr opens. The history is saved locally in `recent-seeds.txt`. The log prints the seed, and `cargo run -- --seed 42` launches it directly. Debug scripts launch directly as well. Each seed also sets the dominant color of the city.

Glowing spheres patrol the city. A blue one has not noticed you. It turns amber and stares when it sees you, up to 12 m ahead of it. Standing in full view for 2 seconds makes it turn red and chase you, over stairs too. Crouching or staying partly behind cover gives you more time before the chase starts. It is faster than walking and slower than sprinting, and being caught is instant death. Break its line of sight and it searches where it last saw you, then gives up.

The city comes in three modes. The seed picks one, unless `--mode` sets it:

| `--mode` | City |
|---|---|
| `floating` | Everything floats in the air. |
| `wall` | Hangs off an endless wall on horizontal pylons, which you can walk on and which carry power cables. |
| `ground` | Stands on a large ground platform, on pillars, columns and lattice masts. |

For example, `cargo run -- --seed 42 --mode wall`. Parts of the map will be destructible in the future; they are not yet.

Rooms have doors: swinging, sliding and roll-up ones, 12 models in all. Walls are concrete, brick, metal, wood or frosted glass. The seed picks 2 to 4 door models and 2 to 4 wall materials for each city. Enemies cannot see through doors or glass, but they open doors on their way.

| Action | Keyboard / mouse | Gamepad | Touch |
|---|---|---|---|
| Move | WASD | Left stick | Joystick, bottom left |
| Sprint | Left Shift (hold or toggle, see [Settings](#settings)), moving forward | Click left stick (L3) to start, again to stop; lasts while pointing forward | Push joystick well past its edge, forward |
| Look | Mouse | Right stick | Drag anywhere else |
| Jump (also stands up from a crouch or slide) | Space | South (A / Cross) | Jump button |
| Crouch (toggle) | C | East (B / Circle) | Crouch button |
| Use what you look at (doors, and switches on boxes, panels, transformers and lights) | F | West (X / Square) | Use button, shown while a prompt is up |
| Slide | Crouch at 75% of sprint speed or more | Crouch at 75% of sprint speed or more | Crouch at 75% of sprint speed or more |
| Pause / resume | Esc | Start | Menu button, top right |
| Menu | Mouse, or arrows and Enter | D-pad and South | Tap |
| Toggle FPS counter | FPS counter in the startup or pause menu | FPS counter in the pause menu | Tap FPS counter in either menu |
| Restart after death | Mouse, Enter or Space | South or West (X / Square) | Tap |

The mouse is captured while playing and released while paused. Losing window focus also pauses.
The touch controls appear on the first touch.

The top-left HUD shows health above energy. The health fill shifts from cyan through amber to red as health drops. Sprinting spends 10 percentage points of energy per second. Energy starts full on spawn and respawn. Its fill is white at full, yellow at low levels and orange near empty.

A translucent red arrow around the crosshair points towards the nearest red enemy within five tiles.

The top-right FPS counter starts on each launch. It shows average FPS and 1% low FPS over the last two seconds of play. The 1% low converts the average duration of the slowest 1% of frames to FPS. The stutter total counts frames that take at least 50 ms and at least twice as long as the recent average. Timing stops while paused.

## Settings

Options live in `settings.toml` in the repository root, next to `assets/` (beside the executable in a shipped build). It is read once at startup. A missing file or key means the default. A malformed file or an unknown key logs an error, and all defaults are used.

| Key | Values | Effect |
|---|---|---|
| `sprint` | `"hold"` (default), `"toggle"` | How Left Shift sprints. With `"toggle"`, press it while moving forward to start; press it again, stop moving forward or crouch to end. |

The gamepad stick click always toggles.

## Layout

Each concern is a plugin registered in `src/main.rs`.

- `input/mod.rs`: devices to `PlayerInput`. Add new actions and bindings here; gameplay never reads devices.
- `core/settings.rs`: parses `settings.toml` into the `Settings` resource; defaults live in its `Default` impls. Add new user options there.
- `input/touch/`: on-screen joystick, jump, crouch, use and menu buttons and drag to look (pushing the joystick far forward sprints); adds to `PlayerInput`. Gesture handling lives in `mod.rs` and the overlay lives in `controls.rs`.
- `ui/pause.rs`: `PauseState` and the pause menu. Pausing stops virtual time, which halts physics.
- `ui/death_screen.rs`: pixelated blood runs down the screen for a second after death, then a Restart button.
- `ui/fps.rs` measures wall-clock frame times and draws the FPS, 1% low, and stutter readout. The startup and pause menus share its visibility setting.
- `ui/main_menu/` selects a new world and saves recent seeds. City generation starts after selection.
- `ui/loading_screen.rs`: a progress bar while the city's map, collider and meshes are built on a background thread.
- `ui/hud/` draws both translucent 3D strips in a single panel on an overlay camera. They have the same full length, and the energy strip is 1.5 pixels thick compared with 4 pixels for health. One spring makes the panel trail fast turns and overshoot slightly before settling. Panel rendering and spring dynamics live in `panel.rs` and `spring.rs`. `threat.rs` draws the nearby enemy arrow.
- `core/awake.rs`: blocks display and system sleep while playing, not while paused.
- `player/`: the body and camera (`mod.rs`), `look.rs`, `movement.rs` (tuning in `MovementSettings`; walking and sprint inertia), `crouch.rs` (crouching: shorter body, slower walk, vignette), `slide.rs` (sliding out of a fast sprint), `health.rs` (fall damage and delayed regeneration), `energy.rs` (sprint drain), `death.rs` (falling and respawn).
- `world/`: the city. `map.rs` is `HyperMap`, a chunked grid of tiles with heights and walls (2.7 m high, on the outer fifth of a tile's side); `generator.rs` fills it, sometimes building rooms on squares (paved only, 4 to 6 tiles a side, no roof, one 2-tile doorway away from the corners) and then scattering wall runs, all of which can be walked around; `faces.rs` merges voxel faces into large quads, one mesh per wall material, shaded by the textures in `material.rs`; `mesh.rs` builds the voxel meshes and the collider (mitring walls that meet on a tile, so the player does not catch on the corner); `mod.rs` spawns them from the seed selected in the menu or assigned by the command line.
- `world/mode.rs`: the map modes. `world/structure/`: what holds the city up in the wall and ground modes, as data (`mod.rs`: what rests on what, and the load on it) and as entities (`spawn.rs`: pylons, columns and the giant wall).
- `world/power/`: the power grid of poles, transformers, boxes and wires. `generator.rs` lays it out, `trunks.rs` brings power in along pylons and columns, `lights.rs` places lamp posts, short lights and ceiling lights, `grid.rs` keeps the live state (switches, intact wires, what is powered), `switch.rs` flips switches on `Interact` and updates lamps, LEDs and prompts, and `spawn.rs` builds the models, lamps, the wire mesh and one shared collider.
- `enemies/` contains the patrolling spheres. `mod.rs` handles moods, chasing, and catching. `sight.rs` measures player exposure. `path.rs` finds routes over floors and stairs, and `spawn.rs` picks patrols from the seed.
- `interaction/`: aiming at an `Interactable`, the `Focus`, the `Interact` message, and the crosshair and prompt (`prompt.rs`).
- `world/pipes/`: seeded random 3D pipelines of voxel segments (straight, elbow, open end, single or a stacked pair), mostly overhead, running through wall tops and straight up through platforms, each cell with box colliders. `generator.rs` builds the pure `PipeMap`; the models `pipe*.glb` come from `tools/blender/props.py`.
- `world/props.rs`: voxel models scattered over the city, chairs, trash cans, toilets, hydrants and (rarely) tables on paved tiles away from walls and doorways, one prop per tile, each with a box collider. Models live in `assets/models/` as `.glb`, built at 10x10 voxels per tile (the map itself is 5x5); `tools/blender/chair.py` and `tools/blender/props.py` (trash can, toilet, hydrant, table, doors and the pipe segments) regenerate them with `blender -b --factory-startup -P tools/blender/<file>.py`.
- `world/doors/`: the doors of the rooms, their 12 models (`MODELS`), how they move, and the prompts.
- `world/parts/`: `MapPart`, a map as a TOML file, for tests. See [Custom maps](#custom-maps).
- `rendering/fallback.rs`: a model that fails to load is drawn as a red block of its size (put `FallbackBox` next to its `WorldAssetRoot`), and an image that fails to load becomes solid purple under the same handle. Both log an error.
- `rendering/palette.rs` picks one of six dominant hues from the world seed. The palette colors the sky, distance fog, voxel terrain and large wall panels.
- `rendering/lighting.rs` uses the palette for ambient light and moonlight; all other lights belong to the power grid.
- `debug/`: loads and plays debug scripts. The runner lives in `mod.rs`, parsing in `steps.rs`, synthetic input in `device.rs`, and screenshot and state reporting in `diagnostics.rs`. See [Debugging](#debugging).
- `tools/debug_scripts/`: example scripts that can run individually or in sequence.
- `tools/debug_maps/`: example maps for `--map`.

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

The script starts once the city has loaded. Every frame advances the game by 1/64 s, so a script with a `--seed` always gives the same result. Real keyboard, mouse, touch and gamepad input is ignored, losing focus does not pause, and the cursor stays free. Vsync is off, so frame times show the real cost. Pausing takes effect one frame after the key or tap: add `wait 1` before `info`.
Screenshot paths in `shot` cannot contain spaces. The exit code is nonzero if a script file cannot be read, a script is malformed, or a screenshot cannot be saved.

### Custom maps

`--map FILE [FILE ...]` plays hand-made map parts, put together, instead of a generated city. It works with and without a debug script:

```text
cargo run -- --windowed --map tools/debug_maps/door_room.toml --debug-file tools/debug_scripts/door.txt
```

```toml
extras = ["props"]          # what --seed adds: "pipes", "power", "props", "enemies"; nothing by default

[[tiles]]                   # a rectangle of equal tiles; later ones replace earlier ones
at = [-8, -12]              # lowest corner, in tiles of 0.9 m
size = [16, 16]             # default [1, 1]
ground = "Paving"           # or Asphalt, Cobble, Dirt
height = 0                  # in subheights, 10 to 0.9 m
# stairs = "+x"             # uphill side; climbs 5 subheights per tile
# walls = ["-y"]            # on every tile of the rectangle
# material = "Glass"        # or Concrete (default), Brick, Metal, Wood

[[doors]]
at = [0, -4]                # first of two flat tiles; the second follows along +x or +y
side = "+y"                 # the edge it stands on, which must have no wall
model = "door_planks"       # a file name in assets/models
```

The player spawns on tile `[0, 0]` at height 0, so a tile must be there. Sliding doors need a wall tile on either side to slide into. `--mode` cannot be combined with `--map`. A mistake in a file is reported and ends the game with a nonzero exit code. Headless tests load the same files with `MapPart::from_toml` and insert the result as a resource.
