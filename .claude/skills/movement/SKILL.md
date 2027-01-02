---
name: movement
description: Mandatory before tuning or changing player movement in walkr. Covers walking, sprinting, sliding, crouching, jumping, grabbing edges, inertia, acceleration, air control, gravity, ground detection, stairs, body size, mass, and the input that drives them. Use it for feel requests too ("too floaty", "less inertia", "jump higher", "faster sprint"), for new moves such as mantling, dashing or leaning, and whenever a change touches src/player/movement.rs, slide.rs, crouch.rs, grab.rs or the movement part of src/input/mod.rs or src/input/touch/mod.rs.
---

# Movement

The values live in the code; read them there. This file holds what the code does not show: what each value affects, what limits it, and how to check a change. The behaviour itself is described under "Player" in `CLAUDE.md` and `AGENTS.md`.

## Intended feel

The user asked for this. Do not trade it away to make a test pass.

- Inertia is smallest crouching, almost unnoticeable walking, and noticeable sprinting, as in Dishonored.
- Sprinting picks up speed quickly.
- Crouching during a fast sprint slides. A slide is lower than a crouch.
- One jump press gets out of a crouch or slide and jumps.
- The jump is modest, and the crouch vignette is light.
- Climbing up from an edge and moving along it are slow.

If a request conflicts with this list, the request wins: update the list. If a request is vague, change one value by 20-30% and report old and new. Ask only when it could mean different mechanics.

## Where to change what

| To change | Edit |
|---|---|
| Speeds (walk, sprint, crouch), acceleration, slide braking, air control, jump, edge reach, max slope | `MovementSettings::default()` in `src/player/movement.rs` |
| Energy spent per second of sprinting | `SPRINT_DRAIN_PER_SECOND` in `src/player/energy.rs` |
| Speed needed to start a slide | `MIN_SPEED_RATIO` in `src/player/slide.rs` |
| What a point of agility, strength or speed is worth | `Stats::movement` and `throw_speed` in `src/player/stats.rs` |
| How carrying slows the player, how crates are held | constants in `src/player/carry.rs` |
| Crouch and slide height, transition time, vignette | constants in `src/player/crouch.rs` |
| Lowest edge, hand spread, climb and sideways speed, letting go | constants in `src/player/grab.rs` |
| Fall speed that starts to hurt, and that kills | `SAFE_FALL_SPEED` and `LETHAL_FALL_SPEED` in `src/player/health.rs`; the first is also the fastest fall that can grab |
| Body size, mass, eye height, field of view | constants in `src/player/mod.rs` |
| Keys, gamepad, hold or toggle sprint | `src/input/mod.rs`, `src/core/settings.rs`, `settings.toml` |
| Touch sprint distance | `SPRINT_DISTANCE` in `src/input/touch/mod.rs` |

`MASS` does not change how the player walks, jumps or falls, because movement sets the velocity directly. It matters only when pushing dynamic bodies. For a "heavier" feel, lower the accelerations.

## Work out the effect first

With speeds in m/s, accelerations in m/s² and g = 9.81:

- Jump height: `jump_speed² / 2g`. Time in the air on flat ground: `2 * jump_speed / g`.
- Stopping distance from a walk: `walk_speed² / (2 * ground_acceleration)`.
- Stopping distance from a sprint: `(sprint_speed² - walk_speed²) / (2 * sprint_acceleration)` plus the walking distance.
- Slide length from speed `v`: `(v² - c²) / (2 * slide_deceleration)`, where `c` is `crouch_speed`.
- Time from standing to a speed above walking: `walk_speed / ground_acceleration + (v - walk_speed) / sprint_acceleration`.

Ground acceleration also does the braking, so less inertia always means a faster start too.

## Limits

- `ground_acceleration` also recovers the speed lost at kerbs and at the foot of stairs. At 40 the kerb and stairs tests failed; 60 passes.
- A jump of 0.9 m (about 4.2 m/s) reaches the next height layer, and the player's head reaches the 2.7 m headroom kept over streets. Crossing that changes where the player can go: tell the user.
- `grab_reach` (2.1 m) plus the 0.74 m jump is 2.84 m: 2.7 m walls can be climbed, and the 3.6 m level above cannot be reached from the floor. Agility moves the sum from 2.56 m at 1 to 3.20 m at 10; below 4 the 2.7 m walls are out of reach. Changing `jump_speed`, `grab_reach` or a point of agility across those values changes where the player can go: tell the user.
- The user's rules for speed: it changes sprinting (8.4 to 12 m/s) and crouching (1.2 to 3.0 m/s), never walking, and crouching never reaches walking speed. A test in `stats.rs` checks every value from 1 to 10.
- The capsule cannot be lower than `2 * RADIUS` (0.8 m), so `SLIDE_HEIGHT_SCALE` cannot go below 0.445.
- Crouching speed must stay below the speed that starts a slide, or slides end as they begin.
- Keep `sprint_speed * MIN_SPEED_RATIO` above `walk_speed`, or crouching from a walk slides.

## Rules for the code

- Gameplay reads `PlayerInput`, never devices. Latch a one-shot action with `|=` and clear it in `clear_pressed_actions`; a held one is rewritten every frame. Cover keyboard, gamepad and touch.
- Movement runs in `FixedUpdate`, in this order: `keep_hands_on, walk, follow_ground, grab, jump, crouch, slide, resize_body, carry`; `keep_hands_on` drops sprint and jump presses while a crate is carried, and `carry` comes last because it follows the player's final velocity; `walk`, `follow_ground` and `jump` rest while an edge is held (`hands_free`). Each step relies on the earlier ones: `crouch` repeats the jump condition, and `slide` expects this tick's crouch press to be applied. Place a new step deliberately and say why in a comment.
- Spend sprint energy in `walk` only when it selects sprint speed for that tick.
- Inertia depends on the current speed, not on the sprint key, so momentum outlasts the key.
- While the player is held to the ground, `follow_ground` owns vertical velocity and gravity is off. Anything that launches the player must set `GravityScale` back to 1, as `jump` does, or it is pulled back down. `grab` also turns gravity off while an edge is held, so `GravityScale` 0 means held to the ground or to an edge.
- Use `Crouch::height()` for the body's height, never `HEIGHT`. Only `resize_body` resizes it; it keeps the feet in place. Anything that makes the body taller must check for a ceiling.
- A component that play changes belongs in `initial_state()`, or it survives a respawn.
- A new move gets its own file in `src/player/`, like `slide.rs`. Decide how it combines with sprinting, crouching, sliding, jumping, being in the air and low ceilings. Ask the user about combinations that the request leaves open.

## Check

1. Before editing, run `graphify callers NAME` for each function you change.
2. Update or add tests in `src/player/tests/mod.rs`. Drive `PlayerInput` and measure a result the player would notice: metres, m/s or height. Cover both sides of a threshold. When a test fails after tuning, first find out whether it caught a real regression. Move its range only if the new number is the one you worked out above.
3. Run:

   ```
   cargo fmt
   cargo test
   cargo clippy --all-targets
   graphify update .
   ```

   While iterating, `cargo test player::tests` is enough. Stairs, kerbs and ledges break most often.
4. For walking, crouching or jumping, you can also measure the real game with a debug script (see "Debugging" in `README.md`). A script holds one key at a time, so it cannot sprint or slide; use tests for those.
5. Search `README.md`, `CLAUDE.md`, `AGENTS.md`, this file and code comments for the old number or behaviour, and update them together.

## Report

Give old and new values with their effect in metres or seconds, and any limit above that the change comes near. Tests cannot judge feel: unless someone played it, say that it was not playtested and name what to try.
