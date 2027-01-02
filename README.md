# walkr

First-person demo on Bevy 0.20 and Avian 0.8. Start it with `cargo run`. It opens fullscreen; `cargo run -- --windowed` opens it in a window.

You walk a voxel cyberpunk city where it is always night: platforms on five levels, joined by streets and stairs, with short runs of wall scattered over them and now and then a roofless room with a doorway on a square. Falling off drops you to a lower platform or to your death. Hard landings cost health, which regenerates after a few safe seconds.

Open **Play** to start a **Random City**, choose **Enter Seed** to type a seed and start, or choose **Recent Cities** to replay one of the last seven. The history is saved locally in `recent-seeds.txt`. **Settings** holds Difficulty and the FPS counter. **Quit** exits immediately. The log prints the seed, and `cargo run -- --seed 42` launches it directly. Debug scripts launch directly as well. Each seed also sets the dominant color of the city.

Glowing spheres patrol the city. A blue one has not noticed you. It turns amber and stares when it sees you, up to 12 m ahead of it. Standing in full view for 2 seconds (on middle difficulty) makes it turn red and chase you, over stairs too. Crouching or staying partly behind cover gives you more time before the chase starts. It is faster than walking and slower than sprinting, and being caught is instant death. Break its line of sight and it searches where it last saw you, then gives up.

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
| Use what you look at (doors, switches on boxes, panels, transformers and lights, call posts, hoist buttons and cab panels; hold 3 s to hack the server) | F | West (X / Square) | Use button, shown while a prompt is up |
| Pick up a crate / put it down gently | F on it / F | West (X / Square) | Use button |
| Throw the carried crate where you look | Left mouse button | Right trigger (RT / R2) | Throw button, shown while carrying |
| Scan (a wave spreads from you and outlines the exits and the server through walls, each for 2 s; a small bar under the crosshair fills until it is ready again after 4 s) | Tab | North (Y / Triangle) | Scan button |
| Slide | Crouch at 75% of sprint speed or more | Crouch at 75% of sprint speed or more | Crouch at 75% of sprint speed or more |
| Grab an edge (in the air, within reach; not while crouched, sliding or falling too fast) | Push forward (W) at it | Push left stick forward at it | Push joystick forward at it |
| While hanging: climb up / let go / move along the edge | Space / S or C / A and D | South / left stick back or East / left stick left and right | Jump button / joystick back or Crouch button / joystick left and right |
| Pause / resume | Esc | Start | Menu button, top right |
| Menu | Mouse, or arrows and Enter | D-pad and South | Tap |
| Back from a startup submenu | Esc or click Back | East (B / Circle) or select Back | Tap Back |
| Toggle FPS counter | FPS counter in startup Settings or the pause menu | FPS counter in startup Settings or the pause menu | Tap FPS counter in startup Settings or the pause menu |
| Restart the same city after death | Mouse, Enter or Space | South or West (X / Square) | Tap |
| Return to the main menu from pause or death | Click Main Menu, or select it with the arrows and press Enter | Select Main Menu with the D-pad and press South | Tap Main Menu |

Crates come in cardboard, plastic, wood and metal, in three sizes, from 2 to 300 kg. Walking into one of up to 20 kg pushes it. You can carry up to 60 kg: the heavier the crate, the slower you walk, and you can still crouch and slide but not sprint, jump or grab an edge. Warehouses and factories have the most crates.

Power plants have a builder's hoist, an open platform between the hall and the first upper floor. Its button sends it up or down, a post at either end calls it, and it needs no power.

The mouse is captured while playing and released while paused. Losing window focus also pauses.
The touch controls appear on the first touch.

The top-left HUD shows health above energy. The health fill shifts from cyan through amber to red as health drops. Sprinting spends 10 percentage points of energy per second. Energy starts full on spawn and respawn. Its fill is white at full, yellow at low levels and orange near empty.

The pause menu shows your stats, each from 1 to 10. They start at 5, and nothing changes them yet.

| Stat | Sets | At 1 | At 5 | At 10 |
|---|---|---|---|---|
| Agility | Jump height | 0.62 m | 0.74 m | 0.90 m |
| | Highest edge you can grab, above your feet | 1.94 m | 2.10 m | 2.30 m |
| Strength | Speed of throwing a 12 kg crate | 1 m/s | 5 m/s | 10 m/s |
| Speed | Sprinting | 8.4 m/s | 10 m/s | 12 m/s |
| | Crouching (walking is always 6 m/s) | 1.2 m/s | 2 m/s | 3 m/s |

When a scan's wave touches the main server, it splashes there and an amber arrow around the crosshair points to the server for 2 seconds.

A translucent red arrow around the crosshair points towards the nearest red enemy within five tiles. The arrow becomes more opaque as that enemy gets farther away.

The top-right FPS counter starts on each launch. It shows average FPS and 1% low FPS over the last two seconds of play. The 1% low converts the average duration of the slowest 1% of frames to FPS. The stutter total counts frames that take at least 50 ms and at least twice as long as the recent average. Timing stops while paused.

## Settings

Options live in `settings.toml` in the repository root, next to `assets/` (beside the executable in a shipped build). It is read once at startup. A missing file or key means the default. A malformed file or an unknown key logs an error, and all defaults are used.

| Key | Values | Effect |
|---|---|---|
| `sprint` | `"hold"` (default), `"toggle"` | How Left Shift sprints. With `"toggle"`, press it while moving forward to start; press it again, stop moving forward or crouch to end. |
| `difficulty` | `"junior"`, `"middle"` (default), `"senior"` | The level walkr starts with, see below. |

The gamepad stick click always toggles.

The Difficulty button in startup **Settings** changes the level for the current session. `--seed`, `--map` and debug runs skip the menu and use the level from the file.

| Difficulty | Fall damage | Full view before a chase |
|---|---|---|
| Junior | 75% | 2.5 s |
| Middle | 100% | 2 s |
| Senior | 125% | 1.5 s |

## Android

`tools/android/build.ps1` builds `target/android/arm64-v8a/walkr.apk`, debug-signed and locked to landscape, for Android 12 or later. `-Abi x86_64` builds for the emulator instead, and `-Install` installs the result on the connected device.

It needs `ANDROID_HOME` with an NDK, build tools and a platform, a JDK, and the Rust targets:

```
rustup target add aarch64-linux-android x86_64-linux-android
powershell -ExecutionPolicy Bypass -File tools/android/build.ps1 -Install
```

On Android, `settings.toml` and `recent-seeds.txt` live in the app's private folder, so the defaults apply unless a file is put there. Command-line options do not exist.

## Layout

Each concern is a plugin registered in `src/lib.rs`.

- `input/mod.rs`: devices to `PlayerInput`. Add new actions and bindings here; gameplay never reads devices.
- `core/storage.rs`: the folder for files the game reads and writes itself.
- `core/settings.rs`: parses `settings.toml` into the `Settings` resource; defaults live in its `Default` impls. Add new user options there.
- `input/touch/`: on-screen joystick, jump, crouch, use, throw, scan and menu buttons and drag to look (pushing the joystick far forward sprints); adds to `PlayerInput`. Gesture handling lives in `mod.rs` and the overlay lives in `controls.rs`.
- `ui/pause.rs`: `PauseState` and the pause menu, including the player's stats and Main Menu. Pausing stops virtual time, which halts physics.
- `ui/death_screen.rs`: pixelated blood runs down the screen for a second after death, then Restart and Main Menu appear. Restart reloads the same map with fresh gameplay state.
- `ui/fps.rs` measures wall-clock frame times and draws the FPS, 1% low, and stutter readout. The startup and pause menus share its visibility setting.
- `ui/main_menu/` draws Play, Settings and Quit, handles their submenus, and saves recent seeds. `glitch.rs` animates the title and signals submenu transitions while the controls stay steady. City generation starts after seed selection.
- `ui/loading_screen.rs`: a progress bar while the city's map, collider and meshes are built on a background thread.
- `ui/hud/` draws both translucent 3D strips in a single panel on an overlay camera. They have the same full length, and the energy strip is 1.5 pixels thick compared with 4 pixels for health. The panel stays nearly still during slow and moderate turns, trails fast turns, and eases back to its resting position. `panel.rs` renders the strips and `lag.rs` drives the motion. `threat.rs` draws the nearby enemy arrow, with the chevron from `arrow.rs`.
- `core/awake.rs`: blocks display and system sleep while playing, not while paused.
- `player/`: the body and camera (`mod.rs`), `look.rs`, `movement.rs` (tuning in `MovementSettings`; walking and sprint inertia), `crouch.rs` (crouching: shorter body, slower walk, vignette), `slide.rs` (sliding out of a fast sprint), `grab.rs` (hanging on edges and climbing up), `stats.rs` (agility, strength and speed, and what they change), `carry.rs` (picking up, carrying and throwing crates), `health.rs` (fall damage and delayed regeneration), `energy.rs` (sprint drain), `death.rs` (falling and respawn).
- `world/`: the city. `map.rs` is `HyperMap`, a chunked grid of tiles with heights and walls (2.7 m high, on the outer fifth of a tile's side); `generator.rs` fills it: the districts of `zones/` first, then the chaotic zone around them, sometimes building rooms on squares (paved only, 4 to 6 tiles a side, no roof, one 2-tile doorway away from the corners) and then scattering wall runs, all of which can be walked around; `faces.rs` merges voxel faces into large quads, one mesh per wall material, shaded by the textures in `material.rs`; `mesh.rs` builds the voxel meshes and the collider (mitring walls that meet on a tile, so the player does not catch on the corner); `mod.rs` spawns them from the seed selected in the menu or assigned by the command line.
- `world/zones/`: 3 to 5 zones per city, out of chaotic, office, warehouse, powerplant, factory, street and plaza. `mod.rs` draws the districts, `building.rs` has the tools they share (walls, stairs, lifts, placing furniture), `office.rs`, `industry.rs` and `outdoors.rs` build them, and `furniture.rs` lists and spawns their 40 models, 12 of them crates, which `tools/blender/zones.py` regenerates.
- `world/lifts.rs`: the lifts inside buildings. F at the post calls one, and F at the panel inside sends it up or down, while the building's main panel has power.
- `world/hoists.rs`: the builder's hoists of power plants.
- `world/crates.rs`: the crates' masses, what can be pushed and lifted, and their physics bodies.
- `world/mode.rs`: the map modes. `world/structure/`: what holds the city up in the wall and ground modes, as data (`mod.rs`: what rests on what, and the load on it) and as entities (`spawn.rs`: pylons, columns and the giant wall).
- `world/power/`: the power grid of poles, transformers, boxes and wires. `generator.rs` lays it out, `trunks.rs` brings power in along pylons and columns, `lights.rs` places lamp posts, short lights and ceiling lights, `buildings.rs` gives each building a main panel that feeds its lights and lifts, `grid.rs` keeps the live state (switches, intact wires, what is powered), `switch.rs` flips switches on `Interact` and updates lamps, LEDs and prompts, and `spawn.rs` builds the models, lamps, the wire mesh and one shared collider.
- `enemies/` contains the patrolling spheres. `mod.rs` handles moods, chasing, and catching. `sight.rs` measures player exposure. `path.rs` finds routes over floors and stairs, and `spawn.rs` picks patrols from the seed.
- `interaction/`: aiming at an `Interactable`, the `Focus`, the `Interact` message, and the crosshair and prompt (`prompt.rs`).
- `world/pipes/`: seeded random 3D pipelines of voxel segments (straight, elbow, open end, single or a stacked pair), mostly overhead, running through wall tops and straight up through platforms, each cell with box colliders. `generator.rs` builds the pure `PipeMap`; the models `pipe*.glb` come from `tools/blender/props.py`.
- `world/props.rs`: voxel models scattered over the city, chairs, trash cans, toilets, hydrants, crates and (rarely) tables on paved tiles of the chaotic zone, away from walls and doorways, one prop per tile, each with a box collider (fixed in place, except for the crates). Models live in `assets/models/` as `.glb`, built at 10x10 voxels per tile (the map itself is 5x5); `tools/blender/chair.py` and `tools/blender/props.py` (trash can, toilet, hydrant, table, doors and the pipe segments) regenerate them with `blender -b --factory-startup -P tools/blender/<file>.py`.
- `world/stations/`: the elevators and monorail cabs the player arrives in and leaves by. `generator.rs` places them and the central server, `cab.rs` moves the cabs and their doors and carries the player, and `spawn.rs` builds the cabs, shafts, rails and call posts.
- `objective/`: the level's objective: the central server, hacked by holding use at it for 3 seconds. `scan/` outlines the exits and the server through walls as its wave (`wave.rs`, `assets/shaders/scan_wave.wesl`) reaches them.
- `ui/level_complete.rs`: the "Level completed" screen after leaving in a cab, with a statistics placeholder and a Next button.
- `world/doors/`: the doors of the rooms, their 12 models (`MODELS`), how they move, and the prompts.
- `world/parts/`: `MapPart`, a map as a TOML file, for tests. See [Custom maps](#custom-maps).
- `rendering/fallback.rs`: a model that fails to load is drawn as a red block of its size (put `FallbackBox` next to its `WorldAssetRoot`), and an image that fails to load becomes solid purple under the same handle. Both log an error.
- `rendering/palette.rs` picks one of six dominant hues from the world seed. The palette colors the sky, distance fog, voxel terrain and large wall panels.
- `rendering/lighting.rs` uses the palette for ambient light and moonlight; all other lights belong to the power grid.
- `rendering/camera_effects.rs` adds screen-space ambient occlusion, HDR bloom and chromatic aberration to the player camera. The radial color fringe grows with actual speed and caps at sprint speed.
- `debug/`: loads and plays debug scripts. The runner lives in `mod.rs`, parsing in `steps.rs`, synthetic input in `device.rs`, and screenshot and state reporting in `diagnostics.rs`. See [Debugging](#debugging).
- `tools/debug_scripts/`: example scripts that can run individually or in sequence.
- `tools/debug_maps/`: example maps for `--map`: `door_room.toml`, and `hoist.toml` with a hoist and every crate.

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
| `info` | Prints frame, position, velocity, grounded (also true while hanging on an edge), yaw and pitch, pause state, entity count and average wall-clock frame time since the last `info`. |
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
extras = ["props"]          # what --seed adds: "pipes", "power", "props", "enemies", "stations"; nothing by default

[[tiles]]                   # a rectangle of equal tiles; later ones replace earlier ones
at = [-8, -12]              # lowest corner, in tiles of 0.9 m
size = [16, 16]             # default [1, 1]
ground = "Paving"           # or Asphalt, Cobble, Dirt, Carpet, Concrete, Roof
height = 0                  # in subheights, 10 to 0.9 m
# stairs = "+x"             # uphill side; climbs 5 subheights per tile
# walls = ["-y"]            # on every tile of the rectangle
# drops = [0, 0, 5, 0]      # walls hanging below the tile: +x, -x, +y, -y, in subheights
# material = "Glass"        # or Concrete (default), Brick, Metal, Wood

[[doors]]
at = [0, -4]                # first of two flat tiles; the second follows along +x or +y
side = "+y"                 # the edge it stands on, which must have no wall
model = "door_planks"       # a file name in assets/models

[[furniture]]
kind = "desk"               # a model of world/zones/furniture.rs
at = [3, 2]                 # its lowest corner
height = 0
turn = 0                    # quarter turns; 0 looks towards +y

[[lifts]]                   # 3 tiles wide and 2 deep, towards +y of `front`
front = [0, 5]              # the tile before its doors
floors = [0, 40]            # heights

[[hoists]]                  # 2 by 2 tiles, up to the floor 40 subheights above
at = [4, -7]                # lowest corner; these tiles must be 1 subheight lower than the floor
height = 0                  # of the lower floor
turn = 0                    # quarter turns; at 0 the upper floor lies towards -y
```

The player spawns on tile `[0, 0]` at height 0, so a tile must be there. Sliding doors need a wall tile on either side to slide into. `--mode` cannot be combined with `--map`. A mistake in a file is reported and ends the game with a nonzero exit code. Headless tests load the same files with `MapPart::from_toml` and insert the result as a resource.
