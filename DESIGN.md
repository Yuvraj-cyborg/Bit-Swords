# Bit Swords — AAA Upgrade Design Document

This document is the binding spec for the v0.2 rewrite. It upgrades the game from a
single-round local prototype to a polished, online-capable 1v1 fighter.

## Goals

1. **Deterministic fixed-tick simulation core** — prerequisite for rollback netcode.
2. **Online multiplayer** — P2P rollback via `bevy_ggrs` + `bevy_matchbox`.
3. **Combat depth** — combos, blocking, crouch/air attacks, roll i-frames, knockback,
   hitstop, body push, real rect hitboxes.
4. **Game flow** — main menu, VS CPU / Local / Online modes, best-of-3 rounds, round
   timer, banners (ROUND 1 / FIGHT / K.O. / PERFECT), pause, rematch.
5. **Juice** — dynamic camera (midpoint + zoom + shake), particles, damage flash,
   floating damage numbers, animated HP drain, parallax.
6. **Audio** — procedurally generated SFX + chiptune music loop (committed WAVs +
   generator script under `tools/`).
7. **Input** — keyboard for both players + gamepad support.

## Hard rules for the simulation core (`src/game/sim/`)

The sim must be a pure function of `(state, inputs)` advanced at **60 ticks/sec**:

- **No `Time`, no `Timer`, no `Stopwatch`** — all durations are integer frame counters.
- **No `rand`** — the CPU AI uses a seeded deterministic PRNG (xorshift) stored in a
  rollback-registered resource (AI is local-only anyway, but keep it deterministic).
- **No HashMap iteration** in any order-sensitive sim logic.
- **No reading window/keyboard/gamepad inside sim systems** — sim systems read only
  the `SimInputs` resource (two `u16` bitmasks). Frontends (local keyboard/gamepad,
  AI, GGRS) populate `SimInputs` before the sim schedule runs.
- All sim components/resources derive `Clone` and are registered for rollback.
- Visual systems (camera, particles, animation, UI) are **derived views** of sim
  state and run in `Update` — never the other way around.

### Input encoding (`u16` bitflags)

| bit | flag    |
|-----|---------|
| 0   | LEFT    |
| 1   | RIGHT   |
| 2   | UP (jump) |
| 3   | DOWN (crouch) |
| 4   | ATTACK  |
| 5   | BLOCK   |
| 6   | DASH    |
| 7   | ROLL    |

Edge detection (just-pressed) is computed inside the sim by storing each fighter's
previous-tick input mask in the `Fighter` component (rollback-safe).

### Keyboard mapping

- **P1**: A/D move, W jump, S crouch, **G attack, H block, Space roll, LShift dash**
- **P2**: ←/→ move, ↑ jump, ↓ crouch, **K attack, L block, M roll, RShift dash**
- **Pause**: Esc or P (local modes only). Menu navigation: arrows/WASD + Enter.
- **Gamepads**: pad 0 → P1, pad 1 → P2. D-pad/left stick move + crouch,
  South jump, West attack, East roll, Right bumper dash, Left bumper block.

## Frame data (60 sim fps; sprite anims play at listed frames-per-anim-frame)

Measured sheet frame counts (120×80 per frame, one row):
Idle 10, Run 10, Jump 3, Fall 3, Attack 4, Attack2 6, AttackCombo2hit 10,
CrouchAttack 4, Crouch 1, Hit 1, Death 10, Roll 12, Dash 2, Slide 2, TurnAround 3.
**Each animation needs its own `TextureAtlasLayout`** (the old shared 10-column
layout was a bug).

Health: **100**. Round timer: **99 seconds** (5940 ticks). Best of 3 (first to 2).

| Move          | sheet            | total | active window | damage | hitstun | blockstun | knockback (x, y) | notes |
|---------------|------------------|-------|---------------|--------|---------|-----------|------------------|-------|
| Light (1st)   | _Attack 4f       | 20t   | t6–t12        | 8      | 16t     | 8t        | (160, 0)         | chains → Combo2 if ATTACK pressed t8–t20 |
| Combo 2nd     | _Attack2 6f      | 28t   | t8–t16        | 10     | 18t     | 8t        | (200, 0)         | chains → Finisher if ATTACK pressed t10–t28 |
| Finisher      | _AttackCombo 10f | 44t   | t16–t28       | 14     | 28t     | 12t       | (380, 220)       | knocks down (defender enters Hit with airborne launch) |
| Crouch attack | _CrouchAttack 4f | 22t   | t8–t14        | 6      | 14t     | 6t        | (120, 0)         | only from crouch |
| Air attack    | _Attack 4f       | 20t   | t4–t14        | 8      | 16t     | 8t        | (140, -80)       | allowed while airborne, once per airtime |

- **Hitbox**: rect extending in facing direction: offset (95, 0) from fighter center,
  size (130, 110) world units (fighters are 120×80 sprites at 6× scale; the knight
  body occupies roughly the middle third). **Hurtbox**: size (70, 200) centered on
  fighter (standing); (70, 130) with center lowered 35 when crouching/sliding/rolling.
- A move hits **once** per activation (per-attack `has_hit` flag, reset on startup).
- **Hitstop**: on connect, both fighters freeze (`freeze_frames`) — 6t normal hit,
  10t finisher, 3t on block. Freeze decrements before any other per-fighter logic.
- **Block**: hold BLOCK while grounded and not attacking → Blocking state. Blocked
  hits deal 25% chip damage (no chip kill — chip can't reduce below 1 HP), apply
  blockstun + half pushback to defender and small pushback to the attacker.
- **Roll**: 36t total (12 anim frames × 3t). **I-frames t4–t28.** Speed 400 in
  facing direction. Cannot act until finished.
- **Dash**: 12t burst at 600. May cancel into attack from t6+.
- **Slide**: crouch while running — 24t, speed decays ×0.95/t, low profile hurtbox.
- **Body push**: when grounded hurtboxes overlap horizontally, push both apart
  equally (max push speed 150/t·s) — prevents fighters standing inside each other.
- **Movement**: walk 250, jump velocity 500, gravity 900 per second (per-tick:
  ÷60). Arena X ∈ [−600, 600], ground Y = −100. Facing auto-updates toward
  opponent **only when grounded and in a neutral state**.
- **Hit while airborne / launched**: defender becomes airborne with the knockback
  velocity; on landing during hitstun → brief knockdown (20t, invulnerable),
  then stands.
- **Timeout**: round timer hits 0 → higher HP wins round; equal → draw, replay round.
- **PERFECT** banner when round won at 100 HP.

### Fighter state machine

`Idle, Run, Jump, Fall, Attack{stage: Light|Combo2|Finisher}, CrouchAttack, AirAttack,
Crouch, Slide, Dash, Roll, Block, BlockStun, HitStun, Knockdown, Dead`

Each fighter stores: `state, state_frame (u32), prev_inputs (u16), velocity (Vec2),
grounded, facing_right, health (i32 ×1 per HP — integer, not f32), freeze_frames,
has_hit, air_attack_used, combo_chain_queued`. Animation is **derived**:
`anim frame = state_frame / per-anim tick divisor`, clamped or looped per animation.
No animator state to roll back.

### Match flow (rollback-registered `MatchState` resource)

`RoundIntro(t)` (90t: "ROUND N" then "FIGHT!") → `Fighting` → `RoundOver(t)`
(K.O./TIME UP/PERFECT banner, 120t, losers play Death anim) → next round or
`MatchOver(winner)`. Inputs ignored during non-Fighting phases (fighters forced
to Idle on round reset; positions reset to ±250, Y=ground).

### Animation mapping (state → sheet, ticks per anim frame, mode)

| State        | sheet                 | frames | t/frame | mode  | notes |
|--------------|-----------------------|--------|---------|-------|-------|
| Idle         | _Idle                 | 10     | 6       | loop  | |
| Run          | _Run                  | 10     | 5       | loop  | |
| Jump (rise)  | _Jump                 | 3      | 5       | clamp | |
| Fall         | _Fall                 | 3      | 5       | clamp | |
| Attack light | _Attack               | 4      | 5       | clamp | |
| Combo 2nd    | _Attack2              | 6      | 4       | clamp | holds last frame to 28t |
| Finisher     | _AttackCombo2hit      | 10     | 4       | clamp | |
| CrouchAttack | _CrouchAttack         | 4      | 5       | clamp | |
| AirAttack    | _Attack               | 4      | 5       | clamp | |
| Crouch       | _Crouch               | 1      | —       | hold  | |
| Slide        | _Slide                | 2      | 6       | clamp | |
| Dash         | _Dash                 | 2      | 6       | clamp | |
| Roll         | _Roll                 | 12     | 3       | clamp | 36t exact |
| Block        | _Hit                  | 1      | —       | hold  | tint light cyan |
| BlockStun    | _Hit                  | 1      | —       | hold  | tint cyan |
| HitStun      | _Hit                  | 1      | —       | hold  | white flash first 4t |
| Knockdown    | _DeathNoMovement      | 10     | 3       | clamp at idx 7 | lying pose |
| Dead         | _DeathNoMovement      | 10     | 6       | clamp | |

One `TextureAtlasLayout` per distinct sheet, built from the measured frame counts.

### Sim → view event bridge

`sim/events.rs` defines `SimEvent` and a `SimEventQueue(Vec<SimEvent>)` resource the
sim systems push into. A bridge system early in `Update` drains the queue into Bevy
`Events<SimEvent>`; all consumers (fx, audio, banners, shake) use independent
`EventReader<SimEvent>`s. The queue itself is NOT rollback-registered — duplicate
cosmetic events during rollback re-simulation are acceptable.

## App structure

```
AppState: Loading → MainMenu → Connecting (online only) → InGame
InGame sub: Paused (local only — overlay, sim halts; online has no pause)
GameMode resource: LocalVersus | VsCpu | Online
```

```
src/
├── main.rs                 # window setup, plugin registration
└── game/
    ├── mod.rs
    ├── core.rs             # AppState, GameMode, constants, SimInputs, input collection (kbd+pad)
    ├── sim/
    │   ├── mod.rs          # SimPlugin: SimSchedule (custom schedule label), system ordering
    │   ├── fighter.rs      # Fighter component, FighterState, frame-data tables
    │   ├── combat.rs       # hitboxes, hit resolution, block, push, knockback
    │   ├── round.rs        # MatchState, round/match progression, timer
    │   └── events.rs       # SimEvent enum (Hit, Block, Jump, Land, Dash, Roll, KO, RoundStart, …)
    ├── ai.rs               # CPU policy → P2 input bits (deterministic xorshift)
    ├── net.rs              # matchbox socket, ggrs session, Connecting screen logic
    ├── view/
    │   ├── mod.rs
    │   ├── animation.rs    # (state, state_frame) → sheet + atlas index; per-anim layouts
    │   ├── camera.rs       # midpoint+zoom dynamic camera, screen shake, parallax bg
    │   └── fx.rs           # particles, damage flash, floating damage numbers
    ├── audio.rs            # SFX from SimEvents, music per AppState
    └── ui/
        ├── mod.rs
        ├── menu.rs         # main menu, connecting screen, pause, match end / rematch
        └── hud.rs          # health bars (with damage-trail drain), round pips, timer, banners
tools/gen_audio.py          # procedural WAV generator (stdlib only); writes assets/audio/
```

### Sim scheduling

One set of sim systems, in a fixed order inside a custom `SimSchedule`:
`tick_freeze → apply_inputs → fighter_fsm → physics → body_push → hitboxes →
resolve_hits → round_flow`. Drivers:

- **Local / VS CPU**: run `SimSchedule` from `FixedUpdate` (60 Hz) after writing
  `SimInputs` from keyboard/gamepad (and AI for P2 in VsCpu).
- **Online**: `bevy_ggrs` runs the same systems in `GgrsSchedule`; a head system
  copies `PlayerInputs<Config>` → `SimInputs`. All sim components/resources
  registered for rollback with clone. Local inputs read in `ReadInputs`.

`SimEvent`s are emitted via a per-tick `Vec<SimEvent>` resource the view/audio layers
drain in `Update`. (During rollback re-simulation events may re-fire — acceptable
for cosmetic FX/SFX.)

## Juice spec (all visual-only, `Update`)

- **Camera**: target = fighters' midpoint (clamped); zoom = fit both fighters +
  280px margin, scale ∈ [0.55, 1.0] of 1280×720 view; exp-smoothed (`1−exp(−8Δt)`).
  Shake: decaying random offset on Hit (amp 6), Finisher/KO (amp 14).
- **Background**: scales to camera, translates at 0.85× camera (subtle parallax).
- **Hit FX**: 8–14 spark quads (oriented, additive-ish bright yellow/white) at
  contact point; block FX: blue-white ring of 6 quads; dust puffs on land/dash/roll;
  KO: 24-quad radial burst + 0.18s white screen flash + slow-mo (`Time::relative_speed
  0.35` for 0.5s — local modes only; online skips slow-mo to stay in sync... slow-mo is
  render-side via interpolation only, so online: skip).
- **Damage flash**: sprite tint white for first 4t of HitStun, red pulse during
  Knockdown — derived from state, no stored FX state.
- **Floating damage numbers**: rise 60px, fade over 0.6s, slight random x drift.
- **HP bars**: instant red fill + trailing white "recent damage" bar draining over
  0.5s; round pips (filled per round won); 99-sec timer center-top; "P1/P2" tags.
- **Banners**: ROUND N / FIGHT! / K.O.! / TIME UP / PERFECT / DOUBLE K.O. — scale-in
  (0.3 → 1.0 overshoot) + fade-out.

## Audio spec

`tools/gen_audio.py` (Python 3 stdlib: `wave`, `math`, `struct`) generates 44.1kHz
16-bit mono WAVs into `assets/audio/`:
`whoosh1.wav whoosh2.wav hit1.wav hit2.wav hit_heavy.wav block.wav jump.wav land.wav
roll.wav dash.wav ko.wav round_start.wav fight.wav victory.wav menu_move.wav
menu_select.wav countdown.wav music_battle.wav music_menu.wav`
— SFX are short (0.05–0.6s) synthesized layers (noise bursts with bandpass-ish
envelopes, square/saw blips, pitch sweeps). Music: ~16-bar chiptune loops (square
lead, triangle bass, noise hats; battle ≈ 150 BPM A-minor, menu ≈ 90 BPM, gentle).
Committed WAVs ship with the repo; the script is rerunnable.
Playback: `audio.rs` maps SimEvents → SFX (with per-event de-dup per tick), music on
state enter (loop, ~-12 dB under SFX).

## Online multiplayer (`net.rs`)

- `bevy_ggrs` P2P session (2 players) over `bevy_matchbox` WebRTC.
- Menu → "Online" → Connecting screen: opens `MatchboxSocket` to
  `<signaling>/bit_swords_v1?next=2`; signaling server URL from `MATCHBOX_URL` env
  var, default `ws://127.0.0.1:3536` (run `matchbox_server` locally; README documents
  `cargo install matchbox_server`). Show "Waiting for opponent…" + cancel (Esc).
- When 2 peers: build session (input delay 2), insert resource, `AppState::InGame`.
- Rollback-register: `Transform`, `Fighter`, `SimInputs` (prev masks), `MatchState`,
  frame counter. Fighters spawned with `add_rollback()`.
- Disconnect / socket error → back to MainMenu with a toast message.
- Local determinism validated via a hidden `--synctest` CLI flag that runs a GGRS
  SyncTestSession (2 local players, check distance 2) through the same code path.

## Out of scope (this pass)

Character select (one knight, two palettes), stages beyond the current background,
trainings mode, meters/supers, WASM build, matchmaking beyond a shared room.

## Acceptance checklist

- [ ] `cargo check` + `cargo clippy` clean (no new warnings)
- [ ] Menu → all three modes reachable; Esc pauses local play; rematch works
- [ ] Best-of-3 with banners, timer, round pips
- [ ] Combos chain, block/chip works, roll i-frames verified, no cross-arena hits,
      hits whiff when behind the attacker
- [ ] Per-animation atlas layouts — Roll's 12 frames all render
- [ ] SFX + music audible; generated WAVs committed
- [ ] `--synctest` runs ≥ 600 ticks with zero desync panics
- [ ] Online: two local instances connect via local matchbox_server and play
- [ ] README + CONTROLS updated to match reality
