//! App-level state, game mode, input encoding and local input collection.
//!
//! The sim never reads the keyboard/gamepads directly: every frontend (local
//! keyboard, gamepads, CPU AI, and later GGRS) writes `u16` bitmasks into the
//! [`SimInputs`] resource before the sim schedule runs.

use bevy::prelude::*;

/// Top-level application flow.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppState {
    #[default]
    MainMenu,
    /// Online matchmaking screen (UI in `ui::menu`; the netcode stage adds
    /// the socket/session systems and the transition to `InGame`).
    Connecting,
    InGame,
}

/// Which frontend drives the two fighters.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameMode {
    #[default]
    LocalVersus,
    VsCpu,
    /// Selected from the menu; gameplay arrives in the netcode stage (the
    /// local sim driver skips this mode).
    Online,
}

/// Local-only pause flag (online play has no pause).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct Paused(pub bool);

/// Per-player input bitmasks for the current sim tick. Index 0 = P1, 1 = P2.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct SimInputs(pub [u16; 2]);

pub const INPUT_LEFT: u16 = 1 << 0;
pub const INPUT_RIGHT: u16 = 1 << 1;
pub const INPUT_UP: u16 = 1 << 2;
pub const INPUT_DOWN: u16 = 1 << 3;
pub const INPUT_ATTACK: u16 = 1 << 4;
pub const INPUT_BLOCK: u16 = 1 << 5;
pub const INPUT_DASH: u16 = 1 << 6;
pub const INPUT_ROLL: u16 = 1 << 7;

/// All tunables of the deterministic simulation. Durations are integer sim
/// ticks at 60 ticks/sec; speeds are world units per second (divided by 60
/// per tick inside the sim).
pub mod consts {
    pub const MAX_HEALTH: i32 = 100;

    pub const ROUND_TICKS: u32 = 5940; // 99 seconds
    pub const ROUND_INTRO_TICKS: u32 = 90;
    pub const FIGHT_BANNER_TICKS: u32 = 30;
    pub const ROUND_OVER_TICKS: u32 = 120;
    pub const WINS_NEEDED: u32 = 2; // best of 3

    pub const SIM_DT: f32 = 1.0 / 60.0;

    pub const WALK_SPEED: f32 = 250.0;
    pub const JUMP_VELOCITY: f32 = 500.0;
    pub const GRAVITY: f32 = 900.0;

    pub const DASH_SPEED: f32 = 600.0;
    pub const DASH_TOTAL: u32 = 12;
    pub const DASH_CANCEL_FROM: u32 = 6;

    pub const ROLL_SPEED: f32 = 400.0;
    pub const ROLL_TOTAL: u32 = 36;
    pub const ROLL_IFRAME_START: u32 = 4;
    pub const ROLL_IFRAME_END: u32 = 28;

    pub const SLIDE_TOTAL: u32 = 24;
    pub const SLIDE_DECAY: f32 = 0.95;

    pub const KNOCKDOWN_TICKS: u32 = 20;

    pub const ARENA_LEFT: f32 = -600.0;
    pub const ARENA_RIGHT: f32 = 600.0;
    pub const GROUND_Y: f32 = -100.0;
    pub const SPAWN_X: f32 = 250.0;
    pub const FIGHTER_SCALE: f32 = 6.0;

    pub const BODY_PUSH_MAX_PER_TICK: f32 = 150.0 / 60.0;
    pub const GROUND_FRICTION: f32 = 0.85;

    pub const HITBOX_OFFSET_X: f32 = 95.0;
    pub const HITBOX_W: f32 = 130.0;
    pub const HITBOX_H: f32 = 110.0;
    pub const HURT_STAND_W: f32 = 70.0;
    pub const HURT_STAND_H: f32 = 200.0;
    pub const HURT_LOW_W: f32 = 70.0;
    pub const HURT_LOW_H: f32 = 130.0;
    pub const HURT_LOW_DROP: f32 = 35.0;

    pub const FREEZE_HIT: u32 = 6;
    pub const FREEZE_FINISHER: u32 = 10;
    pub const FREEZE_BLOCK: u32 = 3;
    pub const BLOCK_ATTACKER_PUSHBACK: f32 = 80.0;
}

pub struct CorePlugin;

impl Plugin for CorePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<AppState>()
            .init_resource::<GameMode>()
            .init_resource::<Paused>()
            .init_resource::<SimInputs>()
            .add_systems(
                PreUpdate,
                collect_local_inputs.run_if(in_state(AppState::InGame)),
            );
    }
}

/// Reads keyboard + gamepads into [`SimInputs`]. P2 is only written from
/// local devices when the CPU does not own that slot.
fn collect_local_inputs(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<(Entity, &Gamepad)>,
    mode: Res<GameMode>,
    mut inputs: ResMut<SimInputs>,
) {
    // P1: A/D move, W jump, S crouch, G attack, H block, Space roll, LShift dash.
    let mut p1 = 0u16;
    if keys.pressed(KeyCode::KeyA) {
        p1 |= INPUT_LEFT;
    }
    if keys.pressed(KeyCode::KeyD) {
        p1 |= INPUT_RIGHT;
    }
    if keys.pressed(KeyCode::KeyW) {
        p1 |= INPUT_UP;
    }
    if keys.pressed(KeyCode::KeyS) {
        p1 |= INPUT_DOWN;
    }
    if keys.pressed(KeyCode::KeyG) {
        p1 |= INPUT_ATTACK;
    }
    if keys.pressed(KeyCode::KeyH) {
        p1 |= INPUT_BLOCK;
    }
    if keys.pressed(KeyCode::Space) {
        p1 |= INPUT_ROLL;
    }
    if keys.pressed(KeyCode::ShiftLeft) {
        p1 |= INPUT_DASH;
    }

    // P2: arrows move/jump/crouch, K attack, L block, M roll, RShift dash.
    let mut p2 = 0u16;
    if keys.pressed(KeyCode::ArrowLeft) {
        p2 |= INPUT_LEFT;
    }
    if keys.pressed(KeyCode::ArrowRight) {
        p2 |= INPUT_RIGHT;
    }
    if keys.pressed(KeyCode::ArrowUp) {
        p2 |= INPUT_UP;
    }
    if keys.pressed(KeyCode::ArrowDown) {
        p2 |= INPUT_DOWN;
    }
    if keys.pressed(KeyCode::KeyK) {
        p2 |= INPUT_ATTACK;
    }
    if keys.pressed(KeyCode::KeyL) {
        p2 |= INPUT_BLOCK;
    }
    if keys.pressed(KeyCode::KeyM) {
        p2 |= INPUT_ROLL;
    }
    if keys.pressed(KeyCode::ShiftRight) {
        p2 |= INPUT_DASH;
    }

    // Gamepads: pad 0 -> P1, pad 1 -> P2 (stable assignment by entity id).
    let mut sorted: Vec<(Entity, &Gamepad)> = pads.iter().collect();
    sorted.sort_by_key(|(e, _)| *e);
    for (i, (_, pad)) in sorted.iter().take(2).enumerate() {
        let mask = gamepad_mask(pad);
        if i == 0 {
            p1 |= mask;
        } else {
            p2 |= mask;
        }
    }

    inputs.0[0] = p1;
    if *mode != GameMode::VsCpu {
        inputs.0[1] = p2;
    }
}

/// D-pad/left stick move + crouch, South jump, West attack, East roll,
/// right bumper dash, left bumper block.
fn gamepad_mask(pad: &Gamepad) -> u16 {
    let mut m = 0u16;
    let stick = pad.left_stick();
    if pad.pressed(GamepadButton::DPadLeft) || stick.x < -0.4 {
        m |= INPUT_LEFT;
    }
    if pad.pressed(GamepadButton::DPadRight) || stick.x > 0.4 {
        m |= INPUT_RIGHT;
    }
    if pad.pressed(GamepadButton::DPadDown) || stick.y < -0.4 {
        m |= INPUT_DOWN;
    }
    if pad.pressed(GamepadButton::South) {
        m |= INPUT_UP;
    }
    if pad.pressed(GamepadButton::West) {
        m |= INPUT_ATTACK;
    }
    if pad.pressed(GamepadButton::East) {
        m |= INPUT_ROLL;
    }
    if pad.pressed(GamepadButton::RightTrigger) {
        m |= INPUT_DASH;
    }
    if pad.pressed(GamepadButton::LeftTrigger) {
        m |= INPUT_BLOCK;
    }
    m
}
