# Netcode integration reference (verified 2026-06-09)

Verified facts and code patterns for adding rollback netcode to Bit Swords
(bevy 0.16). Sources: crates.io dependency metadata resolved with real cargo,
bevy_ggrs 0.18 / bevy_matchbox 0.12 source and examples, extreme_bevy tutorial
(API-translated to these versions). Treat this as the contract for `net.rs`.

## Pinned versions (do not bump while on bevy 0.16)

```toml
bevy_ggrs = "0.18"                                          # 0.19+ needs bevy 0.17
bevy_matchbox = { version = "0.12", features = ["ggrs"] }   # 0.13+ needs bevy 0.17; "ggrs" feature REQUIRED
serde = { version = "1", features = ["derive"] }            # for the input type
```

Resolution proof: single bevy 0.16.1 in graph; bevy_ggrs 0.18.0 and
matchbox_socket 0.12.0 both use ggrs 0.11.1, so the socket implements
bevy_ggrs's `NonBlockingSocket` with no version-mismatch type errors.

## Config type

```rust
use bevy_ggrs::GgrsConfig;
use bevy_matchbox::prelude::PeerId;
use serde::{Deserialize, Serialize};

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NetInput(pub u16); // our existing input bitmask

pub type Config = GgrsConfig<NetInput, PeerId>; // State type param unused; defaults to u8
```

Same `Config` works for SyncTest sessions (Address irrelevant there).

## Plugin + schedule

```rust
app.add_plugins(GgrsPlugin::<Config>::default())
   .set_rollback_schedule_fps(60); // MUST match SessionBuilder::with_fps
```

- bevy_ggrs drives everything from `PreUpdate` (after InputSystem): it
  accumulates time and per 1/60 step runs the `ReadInputs` schedule then
  `advance_frame()`, which runs `GgrsSchedule` (0..N times per render frame —
  N>1 during rollback or catch-up; 0 when no `Session<Config>` resource exists).
- **GgrsSchedule has ambiguity_detection = Error in 0.18.** All sim systems in
  it must be totally ordered (`.chain()` / `.after()`); unordered shared access
  errors at startup.
- Inside GgrsSchedule, `Res<Time>` is `Time<GgrsTime>`: exactly 1/60 per tick,
  integer-nanosecond math, snapshot/rolled-back automatically. Outside systems
  see normal Virtual time.
- When ahead of the remote peer the step stretches 1.1×; under packet loss
  "Skipping a frame" (PredictionThreshold) is logged at info — both normal.

## Reading inputs

```rust
use bevy::platform::collections::HashMap; // bevy 0.16 path
use bevy_ggrs::{LocalInputs, LocalPlayers};

fn read_local_inputs(mut commands: Commands, keys: Res<ButtonInput<KeyCode>>,
                     local_players: Res<LocalPlayers>) {
    let mut local_inputs = HashMap::new();
    for handle in &local_players.0 {
        // P2P: LocalPlayers holds exactly our one handle → read OUR keys (P1 mapping)
        // SyncTest: LocalPlayers holds ALL handles → branch: handle 0 = P1 keys, handle 1 = P2 keys
        local_inputs.insert(*handle, NetInput(collect_bits_for(*handle)));
    }
    commands.insert_resource(LocalInputs::<Config>(local_inputs));
}
app.add_systems(ReadInputs, read_local_inputs);
```

Forgetting this system ⇒ panic "No local player inputs found." Consume inside
GgrsSchedule via `Res<PlayerInputs<Config>>` (`Vec<(Input, InputStatus)>`
indexed by handle). NEVER read ButtonInput/Events/Local<T>/Time<Real|Virtual>/
GlobalTransform inside GgrsSchedule — none are snapshotted.

## Rollback registration (traits RollbackApp + GgrsApp in prelude)

```rust
app.rollback_component_with_clone::<Transform>()   // NOT automatic — must register
   .rollback_component_with_clone::<Sprite>()      // respawned entities only get registered components back
   .rollback_component_with_clone::<Fighter>()
   .rollback_resource_with_clone::<MatchState>()
   .rollback_resource_with_clone::<SimInputs>()
   // desync detection coverage (separate from rollback registration!):
   .checksum_component::<Transform>(checksum_transform) // f32 → hash to_bits(); assert is_finite
   .checksum_component_with_hash::<SomeHashType>();
```

- Fighters: `commands.spawn((...)).add_rollback()` (`AddRollbackCommandExtension`).
  The `#[require(Rollback)]` pattern from the main-branch README does NOT exist
  in 0.18 — `Rollback` there has a private constructor.
- Automatic without registration: entity spawn/despawn (Rollback-marked),
  ChildOf/Children hierarchy, `Time<GgrsTime>`. Everything else: register.
- Entity IDs are not stable across rollback respawns: never store `Entity` in a
  rollback component without `update_component_with_map_entities::<T>()`.
- Sort any order-dependent iteration (e.g. simultaneous-hit resolution) by
  player handle — query order is non-deterministic and is the #1 desync source.
- Rollback restores re-trigger `Changed<T>` — Changed-based FX re-fires; key
  cosmetics off state instead, or accept duplicates.
- Bevy `States` are NOT rollback-safe; round flow must be a hand-rolled
  rollback-registered resource (our `MatchState` already is).

## Session setup (matchbox)

```rust
const FPS: usize = 60;

fn start_matchbox_socket(mut commands: Commands) {
    // ?next=2 pairs every 2 joiners into their own mesh — perfect for 1v1.
    // Version-scope the room id so mismatched builds never meet.
    let room_url = format!("{signaling}/bit_swords_v020?next=2");
    commands.insert_resource(MatchboxSocket::new_unreliable(room_url)); // unreliable = correct for GGRS
}

fn wait_for_players(mut commands: Commands, mut socket: ResMut<MatchboxSocket>, ...) {
    if socket.get_channel(0).is_err() { return; } // channel taken ⇒ session already started
    socket.update_peers();                        // MUST call every frame while waiting
    let players = socket.players();               // sorted identically on all peers
    if players.len() < 2 { return; }

    let mut sb = SessionBuilder::<Config>::new()
        .with_num_players(2)
        .with_desync_detection_mode(ggrs::DesyncDetection::On { interval: 10 })
        .with_max_prediction_window(12)
        .with_input_delay(2)              // fighting-game sweet spot 2–3
        .with_fps(FPS).expect("invalid fps");
    for (i, player) in players.into_iter().enumerate() {
        sb = sb.add_player(player, i).expect("failed to add player");
    }
    let channel = socket.take_channel(0).unwrap();
    let session = sb.start_p2p_session(channel).expect("failed to start session");
    commands.insert_resource(bevy_ggrs::Session::P2P(session));
    // → enter InGame
}
```

bevy_matchbox 0.12: `MatchboxSocket` is non-generic (older tutorials show
`MatchboxSocket<SingleChannel>` — gone) and is itself a Resource.

Which fighter am I: `Res<LocalPlayers>` (one handle in P2P). Shared RNG seed if
ever needed: XOR the `as_u64_pair()` of own + connected peer ids.

## SyncTest session (offline determinism canary, same code path)

```rust
let mut sb = SessionBuilder::<Config>::new()
    .with_num_players(2)
    .with_check_distance(2)
    .with_input_delay(2);
for i in 0..2 { sb = sb.add_player(PlayerType::Local, i).expect("add player"); }
commands.insert_resource(bevy_ggrs::Session::SyncTest(sb.start_synctest_session().expect("start")));
```

Resimulates the last 2 frames every frame and compares checksums of
checksum-registered types; mismatches surface as `MismatchedChecksum` warnings.
Gate behind a `--synctest` CLI flag.

## Events, errors, cleanup

```rust
fn handle_ggrs_events(mut session: ResMut<Session<Config>>) {
    if let Session::P2P(s) = session.as_mut() {
        for event in s.events() {
            match event {
                GgrsEvent::Disconnected { .. } => { /* tear down, back to menu */ }
                GgrsEvent::DesyncDetected { frame, local_checksum, remote_checksum, .. } =>
                    error!("Desync frame {frame}: {local_checksum:X} vs {remote_checksum:X}"),
                _ => info!("GGRS event: {event:?}"),
            }
        }
    }
}
```

Disconnect teardown: remove `Session<Config>` + `MatchboxSocket` resources
(dropping the socket closes it), despawn all Rollback entities, return to menu.
Never reuse a socket after `take_channel(0)` — rematch opens a fresh socket.
With no Session resource, bevy_ggrs idles and resets its frame counters.

## Signaling server

- Local/dev: `cargo install matchbox_server --version 0.12.0`, runs on
  `0.0.0.0:3536`; health check at GET /health. Client URL:
  `ws://127.0.0.1:3536/<room>?next=2`.
- Public community instances (responding as of 2026-06-09, no uptime
  guarantee): `wss://match-0-7.helsing.studio`, `wss://match-0-6.helsing.studio`,
  `wss://match-0-13.helsing.studio`. Self-host for anything real (single small
  axum binary; wss:// needs TLS termination by a reverse proxy).
- ggrs 0.11.1 defaults: input_delay 0, max_prediction 8, fps 60, desync
  detection Off, disconnect_timeout 2 s.

## Determinism caveats

- Same binary, same platform: f32 `+ - * / sqrt` deterministic. Cross-platform
  transcendentals (sin/cos/powf) can differ — avoid them in sim (we do).
  NaN poisons checksums (assert `is_finite`).
- Our sim already uses integer frame counters and no RNG in the online path
  (AI is offline-only); keep it that way.
