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

**Use the `movement` skill (mandatory).** Load it (`.claude/skills/movement/SKILL.md`) before tuning or changing anything about player movement, including the input that drives it. Subagents doing such work must load it too, so say so in their prompt. Keep it current when movement changes.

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
cargo run -- --windowed --seed 1 --debug-file tools/debug_scripts/spawn.txt tools/debug_scripts/walk.txt
cargo run -- --windowed --map tools/debug_maps/door_room.toml --debug-file tools/debug_scripts/door.txt
```

To see or measure the running game, write a temporary script file and pass its path to `--debug-file`. Pass multiple paths to run them in order in the same game. Always add `--windowed` and use `--seed N` for a reproducible city. The steps are in `README.md` under "Debugging". Write screenshots outside the repository or delete them afterwards.

Dependencies build at `opt-level = 3` even in dev, so the first build is slow and later ones are fast. On Windows, `.cargo/config.toml` links with `rust-lld`.

## Architecture

Each concern is a plugin registered in `src/main.rs`. Plugins communicate through shared types, not by calling each other: the `PlayerInput` resource and the `PauseState` and `LifeState` states.

**Input flow.** Devices → `PlayerInput` → gameplay. Gameplay never reads devices; only the pause menu does, for its own toggle and navigation.

- Writers run in the `GatherInput` set, in `RunFixedMainLoop` before the fixed loop. `gather_input` overwrites `movement` and `look` each frame; any other source (see `src/input/touch/mod.rs`) must run `.after(gather_input)` and add to the result.
- `look` is per frame and is consumed after `GatherInput`, outside the fixed loop. `movement` and `jump` are consumed in `FixedUpdate`. `sprint` is a held level that `gather_input` rewrites each frame like `movement`, not latched like `jump`; gameplay reads `PlayerInput::sprinting()`, which also requires forward movement. `src/core/settings.rs` (`SettingsPlugin`) reads `settings.toml` once at startup into the `Settings` resource, which picks hold or toggle for the keyboard sprint; add new user options there, with defaults in their `Default` impls (`InputPlugin` falls back to `Settings::default()`, so headless tests need no file).
- `jump` is latched until `FixedLast`, because a frame may contain no fixed tick. New one-shot actions need the same: set with `|=`, cleared in `clear_pressed_actions`.
- `GatherInput` does not run while paused, nor on the frame `PauseState` changes, so the press that resumes the game does not also jump.

**Pausing.** `PauseState::Paused` pauses `Time<Virtual>`, which stops physics, `FixedUpdate` and anything driven by `Res<Time>`. Systems in `Update` still run, so they must use `Time` or a run condition to stop. Other modules react with `OnEnter`/`OnExit(PauseState::…)`.

**Player.** The physics body never rotates; facing lives in `LookAngles`, and only the child camera is turned. Movement sets `LinearVelocity` directly and does all the braking, so the body has zero friction. Grounding comes from a `ShapeCaster` on the body. While grounded, vertical velocity follows the ground and gravity is off, so stairs and slopes feel smooth; a rising jump is exempt. Sprinting works only forwards; starting it while crouched stands up, and crouching ends it. `walk` gives the player inertia by current speed: `ground_acceleration` up to walking speed and the weaker `sprint_acceleration` above it, so momentum outlasts the sprint key, while crouching, the slowest, stops shortest. Pressing crouch on the ground at 75% of sprint speed or more slides; any slower it is an ordinary crouch. `player/slide.rs` owns the `Slide` component (when a slide starts and ends), and `walk` slows it evenly by `MovementSettings::slide_deceleration`, only on the ground and without steering; that value is the same on every floor for now but is meant to depend on the floor later. A slide ends in a crouch at crouching speed, or early, standing up, on another crouch press, a new sprint or a jump; `player/crouch.rs` eases the body to 0.81 m while sliding (crouching is 1.08 m), and a low ceiling keeps it there afterwards. Jumping from the ground while crouched or sliding stands up and jumps in the same press; under a low ceiling the body stays crouched. `player/crouch.rs` toggles crouching with eased progress: it swaps the collider and ground caster for a shorter body while keeping the feet in place, scales walking speed, and drives the camera's eye height and `Vignette`, interpolated between fixed ticks. Standing up casts upwards each tick; a ceiling in the way turns the attempt back into a crouch, so the player sees the try. Code that needs the body's height must use `Crouch::height`, not `HEIGHT`. `player/health.rs` owns `Health`: drops past one platform level deal fall damage, reaching zero sets `LifeState::Dead`, and health regenerates after a safe delay. `player/death.rs` owns `LifeState`: running out of `Health` or falling below `DeathHeight` makes the player `Dead` (`src/ui/death_screen.rs` shows the blood and a Restart button); setting `Respawning` makes the next fixed tick insert `initial_state()` again and return to `Alive`, so any player component that play changes belongs in that bundle. `GatherInput` runs only while `Alive`, and skips the frame `LifeState` changes.

**Startup menu.** `src/ui/main_menu/` selects a random, typed, or recent seed and persists the seven most recently played distinct seeds in `recent-seeds.txt`. `GamePhase` goes `Menu` → `Loading` → `Playing`; `--seed N` and debug scripts skip `Menu`. In `Loading`, `WorldPlugin` builds the map, its collider and chunk meshes on `AsyncComputeTaskPool`, ticking the shared `LoadProgress` per step, and `src/ui/loading_screen.rs` (`LoadingScreenPlugin`) draws its bar. When the task is done, the gameplay plugins start in `OnEnter(GamePhase::Playing)` (`game_start`); pipes, power and props are quick and generate there. Without a `GamePhase` state, as in headless tests, everything builds at once in `Startup`.

**HUD.** `src/ui/hud/` (`HudPlugin`) renders health and energy as two thin, translucent 3D strips on one panel in the top-left corner, using an overlay `Camera3d`. The energy strip sits below health, has the same full length, and uses 1.5 pixels of thickness compared with 4 pixels for health. Health shifts from cyan through amber to red as it drops. `src/player/energy.rs` owns `Energy`. Sprinting drains it by 10 percentage points per second, down to zero. Spawn and respawn start at full energy. Its palette is white at full, yellow at low levels, and orange near empty. One underdamped spring makes the panel trail fast camera rotations with slight overshoot. Camera translations leave it in place.

- `src/ui/hud/threat.rs` draws a translucent arrow around the crosshair towards the nearest red enemy within five tiles of the player. It follows player yaw and hides during pause or death.

**World.** `WorldPlugin` inserts a generated `HyperMap` resource and spawns one mesh per chunk, but a single static collider for the whole map, because chunk seams would trip the player.

- `world/map.rs` is pure data, modelled on the map in the sibling project `crowd2x` with height added: sparse 16x16-tile chunks of `Tile { ground, height, stairs, thickness, walls }`, addressed by `IVec2` (x is world X, y is world Z). A column holds any number of tiles, at most one per height layer.
- A tile is 0.9 m wide and a layer 0.9 m high (`TILE_SIZE` = `LAYER_HEIGHT` = half the player's height). A tile is 5x5 subtiles, the minimum width of anything; change that only through `SUBTILES`.
- Heights are integers in subheights, 10 per layer (`2 * SUBTILES`). A stairs tile climbs `STAIRS_RISE` (half a layer, about 27 degrees); `height` is its low edge and `stairs` points uphill.
- Tiles are slabs, usually `THICKNESS` thick, with open air below. Platform levels are `LEVEL` subheights (4 layers, 3.6 m) apart. `HyperMap::joined` says whether a neighbour's surface continues a tile; it is geometry only and ignores walls, while `HyperMap::walkable` also requires that no wall stands between the two.
- `walls` is `[bool; 4]`, one flag per side in the order of `DIRECTIONS`; read it with `Tile::has_wall(side)` and add with `Tile::walled(side)`. A wall is part of its tile: it fills the outermost row of subtiles on that side (1/5 of the tile, 0.18 m) and rises `WALL_HEIGHT` (3 layers, 2.7 m, the headroom the generator guarantees) above the surface, in the tile's `material`; on stairs it follows the slope. Walls are part of the chunk meshes and the single map trimesh collider, not separate entities. Where two walls of one tile meet, `world/mesh.rs` mitres them in the collider, so the player does not catch on the corner.
- `world/generator.rs` builds a seeded city. The seed is `WorldConfig::seed`, selected in the startup menu or supplied by the command line. It is logged when the city is generated. The city has squares on 5x5 blocks and 5 levels, linked by streets. A street or square is only built where every column keeps 3 layers of headroom, and building continues until each level has enough squares. The spawn square is at the origin, level 0, height 0. After the city is built, straight runs of 2 to 6 walls go at random places and sides on flat tiles of squares and streets, from the same seed, so the street and square layout per seed is unchanged. Each run claims the tiles on both sides plus one more at each end, and no two runs share tiles, so a run can always be walked around and every tile stays reachable. The four tiles around spawn stay free. Before the wall runs, the generator sometimes builds rooms on squares (Paving only), from the same seed: rectangles of 4 to 6 tiles a side, walled all round on the room's own outer tiles, with no roof and one doorway 2 tiles wide that is never at a corner. Each room claims its tiles and the full ring of tiles around it, which must all exist, so it can be walked around and entered. Runs and rooms never share tiles.
- `WorldPlugin` also inserts `DeathHeight`, 10 platform levels below the lowest tile.
- `world/mesh.rs` draws stairs as voxel steps, while the trimesh collider makes them smooth slopes. The two differ on purpose.
- `world/faces.rs` merges the voxel faces of a chunk that share a plane and ground into as few quads as it can, which made frames 1.4 to 3.2 times faster, most of all in ground cities. The shade of each voxel therefore comes from a repeating texture from `world/material.rs`, and vertex colours hold only the ground's colour. Anything that varies from voxel to voxel belongs in that texture: put in the vertices, it would split the quads again.
- `world/material.rs` holds how the ground and the wall materials look. `Tile::material` is a `WallMaterial` (concrete, brick, metal, wood or frosted glass), one for each room and wall run. The seed gives a city 2 to 4 of the five. Each chunk has one mesh per material in it. Glass is only alpha-blended, without blur, by the user's choice; faces behind it must be drawn (`Tile::skin`), and enemies cannot see through it. Materials and door models come from the `looks` random stream in `generator.rs`: anything that only changes looks belongs there, because drawing from the main stream would change the layout of every seed.
- `world/parts/` (`MapPart`) is the TOML form of a map, for tests: blocks of tiles, doors, and the `extras` (pipes, power, props, enemies) that the seed adds, none by default. `--map FILE ...` plays the files put together instead of a generated city, in floating mode; headless tests insert a `MapPart` resource before `WorldPlugin` starts. `MapPart::from(&HyperMap)` writes any map back. New fields of `Tile` or `Doorway` must be added there too, and a new seeded generator needs an `Extra` and the run condition `wants`.
- Measured and rejected, because neither paid off: removing all static bodies (the most that physics only near the player could save) gained nothing, and removing all lamp lights (the most that baking them could save) gained 1 ms of 5 at best, while baked light could not follow the switches or the planned destruction.

**Map modes.** `world/mode.rs` holds `Mode`, part of `WorldConfig`. `--mode floating|wall|ground` sets it; otherwise `Mode::from_seed` picks it from the seed with its own random stream, so the city of a seed and mode is the same either way. A test pins the layout of floating cities per seed.

- *Floating*: everything hangs in the air.
- *Wall*: a city of 7x3 blocks at an endless wall (`GIANT_WALL`), with spawn against it. Two horizontal pylons per block column and level carry every square. Their offset keeps them clear of streets, which works only because squares here are at least 9 tiles wide and never raised by half a layer. Pylons are solid and can be walked on, but no route needs them.
- *Ground*: level 0 is a ground platform of map tiles with four levels above it. Four columns per square stand on the square below or on the ground, where no street ever runs. The feet of stairways are solid down to the ground, through `Tile::thickness`; use that, not `THICKNESS`, for the underside of a tile.
- `world/structure/` records the supports in `Structure`: every square and street is a `Part` held by a `Member`, another part or the anchor (giant wall or ground). Loads run down to the anchor and pick each member's `Kind` (girder or truss; pillar, column or lattice mast). In the wall and ground modes nothing may hang in the air, pipelines included; tests check it, and that no platform depends on a single member. Use `Structure::fills` to keep new things out of the supports.

**Destruction is planned.** Some parts of the map will be destructible in the future. Only the groundwork exists: `Structure` says what rests on what, and each member is an entity with its own collider. Still missing: removing parts at run time, and splitting or rebuilding the shared colliders of the map and the power grid (splitting the map's would bring back seams that trip the player). Do not add code that assumes the map or its supports never change after startup.

**Props.** `src/world/props.rs` (`PropsPlugin`, using the seed in `WorldConfig`) scatters voxel models from `assets/models/*.glb` over paved, flat tiles, keeping 2 tiles around spawn free; props go only on tiles with no wall on them or on the eight tiles around (`near_wall`), so they never seal a doorway or the way around a wall, and one roll per tile picks at most one (chair, trash can, toilet, hydrant, rare table). Map elements are 5x5 subtiles, but 3D objects are 10x10 voxels per tile (9 cm voxels), so a model is never aligned to the map's subtile grid. Each prop is a static body with one box collider, no mesh collider. Models are made headless with Blender scripts in `tools/blender/` (origin at the feet, centred); Bevy loads them through `GltfAssetLabel::Scene(0)` into a `WorldAssetRoot`. Spots are sorted before random choice, because the map is a hash map and only the seed may decide.

**Pipes.** `world/pipes/` (`PipesPlugin`, using the seed in `WorldConfig` after map generation) generates a `PipeMap` of cells one tile wide and one layer (0.9 m) high, addressed by `IVec3` (tile x, tile y, layer; `z` is up here, unlike in the world). A cell is one pipe: one port is an open end, two opposite ports a straight, two others an elbow; it may be a stacked pair along a horizontal axis, and a pair turns only in the plane across that axis. Random walks start above a tile's headroom and turn now and then. A cell is `Free` (overhead, at least the player's height above every surface below, so pipes may pierce the top of a wall), `Post` (inside a platform or its headroom: only straight up or down, only on flat wall-free paving outside the spawn area) or `Blocked`; a pipeline must end in a `Free` cell. Each cell is a static body with box colliders per port and a model child, origin at the cell centre (`pipe*.glb` from `tools/blender/props.py`); props skip tile columns that hold pipes.

**Doors.** `world/doors/` (`DoorsPlugin`) puts a door in the doorway of every room (`HyperMap::doors`). `MODELS` lists the 12 models, `door_*.glb` from `tools/blender/props.py`; the seed gives a city 2 to 4 of them. A model is one leaf, used twice, or for shutters one slat, used 13 times, and has a `Motion`: swing, slide into the walls, or roll up into the lintel. F or an enemy on its way opens a door.

- `Panel::pose` places every moving part from `Door::progress`; leaves are kinematic bodies, and a shutter has one shrinking collider behind its slats.
- A door that would move into the player waits. Swinging leaves open away from the player, so nobody can hold a door shut against an enemy.
- Doors count as open for `enemies/path.rs`, and an enemy at a closed one opens it and waits. Open swinging leaves block the steps beside the doorway (`Doorway::leaf_steps`). Doors block sight, glass ones too.
- Pipes and hanging wires keep out of the doorway up to `WALL_HEIGHT` (`HyperMap::is_doorway`).

**City palette.** `src/rendering/palette.rs` (`CityPalettePlugin`) derives one of six dominant hues from `WorldConfig::seed`, independently of the city layout. `CityPalette` sets the sky at world start and supplies colors for distance fog, ambient light, moonlight and the short lights. It also supplies tints for voxel terrain and the large wall panels.

**Power.** `world/power/` (`PowerPlugin`) builds a `PowerMap` after the pipes: a network of trees, each rooted at a transformer or a trunk cable.

- Poles stand on rim tiles, about every 5 tiles, with two sagging cables between neighbours. Each group of linked poles gets one `TransformerPole`; a rare `TransformerPad` on open paving feeds a pole underground.
- Boxes and panels hang on wall faces, joined by a wire along the face. Drop cables from poles and spans between facing walls feed those wires. A seeded spanning forest from the roots picks which candidate links become wires; what stays unfed is dropped.
- `trunks.rs` brings power from outside in the wall and ground modes: cables out of the giant wall along the pylons, or out of the ground up the columns, branching off below the platforms to poles on their rims.
- Free-hanging wires keep out of headroom, slabs, walls, pipes and supports (`span_clear`).
- Fixtures and wires share one static compound collider: a box per fixture and capsules per wire (3 per sagging wire). Props skip `PowerMap::claimed`.
- Lights: about a third of the plain poles are `LampPost`s, cabled like poles. `lights.rs` adds `ShortLight`s on open paving and `CeilingLight`s under slabs (above head height, no collider). Neither has a wire: each draws from its *area*: flat tiles at one height that `HyperMap::joined` connects with no wall between them, cut at block edges (`lights::block`), so an area is a square plus the level halves of its streets, or a block-sized piece of the ground platform. Rooms share their square's area through the doorway. Both go only on areas that have a box or panel. Every lamp is a shadowless `PointLight` with an emissive bulb drawn by Bevy, not the model, so it can go dark. These are the city's only lights besides the moon and ambient light.
- `grid.rs` holds the live state in the `Grid` resource: a switch per fixture, an intact flag per wire, and what is energized. Wires join where their ends meet within 1 mm, and a fixture joins its `terminals`, so the generator must end every joint on a shared point (a test checks it). Sources are the trunk `feeds` and switched-on transformers; a live box or panel feeds its area; a lamp glows when energized and on. Every change recomputes the whole grid with one search, never per frame. `Grid::cut` exists for the planned destruction; the player can only flip switches.
- `switch.rs` toggles a fixture on `Interact` and keeps the scene in step whenever `Grid` changes: prompts, lamp lights and bulbs, and the status LED on boxes, panels and transformers (green live, red switched off, dark without power). Plain poles have no switch.

**Interaction.** `src/interaction/` (`InteractionPlugin`) lets the player use things. An entity with `Interactable` (a prompt and an aim box in its local frame) becomes the `Focus` when the camera ray enters its box within 2.2 m and nothing solid is in front of it. `PlayerInput::interact` (F, gamepad West, the touch Use button shown only while something is in focus) then sends an `Interact` message. Unlike `jump`, it is read in `Update` and cleared in `Last`. The module knows nothing about what it points at: owners read `Interact` and rewrite their prompt. `prompt.rs` draws the crosshair dot and the `[F] …` prompt.

**Enemies.** `src/enemies/` (`EnemiesPlugin`) spawns up to 12 glowing spheres that hover 1 m over floors and stairs, each on a fixed patrol that the seed picks (`spawn.rs`), walked back and forth and never within view range of the spawn point.

- `mod.rs` runs enemy behaviour in `FixedUpdate` while `Alive`. `sight.rs` checks five points on the player's capsule within 12 m and 45 degrees of the enemy's facing. Any visible point makes an enemy turn amber and stop to stare. The fraction of visible points times the current height as a fraction of standing height sets how fast it builds towards a chase. Full exposure takes 2 seconds to turn the enemy red. A chase goes to the last place it saw the player. After 4 seconds of looking around there it walks home. Catching the player takes all their `Health`. `OnEnter(LifeState::Respawning)` puts every enemy back at the start of its patrol.
- `path.rs` is A* over `HyperMap::walkable`, so it goes from level to level by the stairs; diagonals only over open flat tiles. A tile is open if a sphere at hover height touches no collider there other than the map's (`MapCollider`, whose open mesh gives false hits), asked of the physics world during each search, so props, pipes, poles and supports (and later their removal) need no extra bookkeeping. That is also why enemies spawn after the first physics tick.
- Enemies have no collider. They replan only at tile centres, because turning between two could cut a wall's corner. `SEARCH_LIMIT` caps a chase search, which otherwise takes up to 110 ms in a dev build; a player beyond it is only watched.

**Failed assets.** `src/rendering/fallback.rs` (`FallbackPlugin`) makes missing assets visible: a model with a `FallbackBox` next to its `WorldAssetRoot` becomes a red unlit block of that size, and any `Image` that fails to load is replaced in place, under the same handle, with a purple one. New props must add `FallbackBox`.

**Debug runs.** `src/debug/` activates with `--debug-file` or `--debug`. Its `run_script` runs in `First`, before time advances, and only once `GamePhase::Playing` is reached, so frame counts start with the city; and sends ordinary keyboard and touch messages, so scripted input takes the same path as real input, which it drops. Time is frozen while a screenshot is pending, to keep runs reproducible. Gameplay code must not depend on the `Script` resource; only `pause_on_focus_loss` and `capture_cursor` check it, so a debug run neither pauses on focus loss nor takes the cursor. It runs without vsync, so frame times show the real cost.

## Tests

For small, isolated changes such as a HUD readout or menu toggle, run only the directly relevant tests, using filters such as `cargo test ui::`. Run the full suite for these changes only when the user explicitly requests it.

Tests are headless: each builds an `App` from `MinimalPlugins` plus only the plugins it needs, and drives it with `app.update()`. A plugin that starts using a new resource or message may need it added to the `app()` helpers in `src/ui/pause.rs`, `src/input/touch/tests.rs`, and `src/player/tests/mod.rs`. State changes apply on the next `update()`, so pause tests run two frames per key press. Player tests use real physics with a manual clock of one 1/64 s tick per update.
