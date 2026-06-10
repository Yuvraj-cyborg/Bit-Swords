//! Fighter component, state machine and frame-data tables.
//!
//! Everything here is pure sim: integer frame counters only, no `Time`, no
//! input devices — fighters read the per-tick input masks copied into their
//! `cur_inputs` field by [`apply_inputs`].

use bevy::prelude::*;

use crate::game::core::consts::*;
use crate::game::core::{
    INPUT_ATTACK, INPUT_BLOCK, INPUT_DASH, INPUT_DOWN, INPUT_LEFT, INPUT_RIGHT, INPUT_ROLL,
    INPUT_UP, SimInputs,
};
use crate::game::sim::events::{SimEvent, SimEventQueue};
use crate::game::sim::round::{MatchPhase, MatchState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackStage {
    Light,
    Combo2,
    Finisher,
}

impl AttackStage {
    pub fn next(self) -> Option<AttackStage> {
        match self {
            AttackStage::Light => Some(AttackStage::Combo2),
            AttackStage::Combo2 => Some(AttackStage::Finisher),
            AttackStage::Finisher => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FighterState {
    Idle,
    Run,
    Jump,
    Fall,
    Attack(AttackStage),
    CrouchAttack,
    AirAttack,
    Crouch,
    Slide,
    Dash,
    Roll,
    Block,
    BlockStun,
    HitStun,
    Knockdown,
    Dead,
}

/// Frame data for one move. All windows are inclusive tick ranges measured in
/// `state_frame` ticks since the move started.
#[derive(Debug, Clone, Copy)]
pub struct MoveData {
    pub total: u32,
    pub active_start: u32,
    pub active_end: u32,
    pub damage: i32,
    pub hitstun: u32,
    pub blockstun: u32,
    pub knockback: Vec2,
    /// Chain-into-next-stage window; `chain_end == 0` means no chain.
    pub chain_start: u32,
    pub chain_end: u32,
}

pub const MOVE_LIGHT: MoveData = MoveData {
    total: 20,
    active_start: 6,
    active_end: 12,
    damage: 8,
    hitstun: 16,
    blockstun: 8,
    knockback: Vec2::new(160.0, 0.0),
    chain_start: 8,
    chain_end: 20,
};

pub const MOVE_COMBO2: MoveData = MoveData {
    total: 28,
    active_start: 8,
    active_end: 16,
    damage: 10,
    hitstun: 18,
    blockstun: 8,
    knockback: Vec2::new(200.0, 0.0),
    chain_start: 10,
    chain_end: 28,
};

pub const MOVE_FINISHER: MoveData = MoveData {
    total: 44,
    active_start: 16,
    active_end: 28,
    damage: 14,
    hitstun: 28,
    blockstun: 12,
    knockback: Vec2::new(380.0, 220.0),
    chain_start: 0,
    chain_end: 0,
};

pub const MOVE_CROUCH_ATTACK: MoveData = MoveData {
    total: 22,
    active_start: 8,
    active_end: 14,
    damage: 6,
    hitstun: 14,
    blockstun: 6,
    knockback: Vec2::new(120.0, 0.0),
    chain_start: 0,
    chain_end: 0,
};

pub const MOVE_AIR_ATTACK: MoveData = MoveData {
    total: 20,
    active_start: 4,
    active_end: 14,
    damage: 8,
    hitstun: 16,
    blockstun: 8,
    knockback: Vec2::new(140.0, -80.0),
    chain_start: 0,
    chain_end: 0,
};

/// Frame data for the move a fighter is currently performing, if any.
pub fn attack_move_data(state: FighterState) -> Option<&'static MoveData> {
    match state {
        FighterState::Attack(AttackStage::Light) => Some(&MOVE_LIGHT),
        FighterState::Attack(AttackStage::Combo2) => Some(&MOVE_COMBO2),
        FighterState::Attack(AttackStage::Finisher) => Some(&MOVE_FINISHER),
        FighterState::CrouchAttack => Some(&MOVE_CROUCH_ATTACK),
        FighterState::AirAttack => Some(&MOVE_AIR_ATTACK),
        _ => None,
    }
}

#[derive(Component, Debug, Clone)]
pub struct Fighter {
    pub player: usize,
    pub state: FighterState,
    pub state_frame: u32,
    pub prev_inputs: u16,
    /// Inputs for the current tick, written by [`apply_inputs`].
    pub cur_inputs: u16,
    pub velocity: Vec2,
    pub grounded: bool,
    pub facing_right: bool,
    pub health: i32,
    pub freeze_frames: u32,
    pub has_hit: bool,
    pub air_attack_used: bool,
    pub combo_chain_queued: bool,
    /// Remaining hitstun/blockstun duration for the current stun state.
    pub stun_ticks: u32,
}

impl Fighter {
    pub fn new(player: usize) -> Self {
        Self {
            player,
            state: FighterState::Idle,
            state_frame: 0,
            prev_inputs: 0,
            cur_inputs: 0,
            velocity: Vec2::ZERO,
            grounded: true,
            facing_right: player == 0,
            health: MAX_HEALTH,
            freeze_frames: 0,
            has_hit: false,
            air_attack_used: false,
            combo_chain_queued: false,
            stun_ticks: 0,
        }
    }
}

/// Transition into a new state, resetting the per-state frame counter and
/// per-attack flags.
pub fn enter_state(f: &mut Fighter, state: FighterState) {
    f.state = state;
    f.state_frame = 0;
    if matches!(
        state,
        FighterState::Attack(_) | FighterState::CrouchAttack | FighterState::AirAttack
    ) {
        f.has_hit = false;
        f.combo_chain_queued = false;
    }
}

/// Round reset: position, health and state back to round-start values.
pub fn reset_fighter(f: &mut Fighter, transform: &mut Transform) {
    f.state = FighterState::Idle;
    f.state_frame = 0;
    f.prev_inputs = 0;
    f.cur_inputs = 0;
    f.velocity = Vec2::ZERO;
    f.grounded = true;
    f.facing_right = f.player == 0;
    f.health = MAX_HEALTH;
    f.freeze_frames = 0;
    f.has_hit = false;
    f.air_attack_used = false;
    f.combo_chain_queued = false;
    f.stun_ticks = 0;
    transform.translation.x = if f.player == 0 { -SPAWN_X } else { SPAWN_X };
    transform.translation.y = GROUND_Y;
}

fn horiz(mask: u16) -> f32 {
    let mut h = 0.0;
    if mask & INPUT_LEFT != 0 {
        h -= 1.0;
    }
    if mask & INPUT_RIGHT != 0 {
        h += 1.0;
    }
    h
}

/// Hitstop: decrement freeze before any other per-fighter logic. Fighters
/// with `freeze_frames > 0` after this are skipped by the rest of the tick.
pub fn tick_freeze(mut q: Query<&mut Fighter>) {
    for mut f in &mut q {
        if f.freeze_frames > 0 {
            f.freeze_frames -= 1;
        }
    }
}

/// Copies the `SimInputs` masks into each fighter. Inputs are ignored (zeroed)
/// outside the `Fighting` phase.
pub fn apply_inputs(inputs: Res<SimInputs>, ms: Res<MatchState>, mut q: Query<&mut Fighter>) {
    for mut f in &mut q {
        f.cur_inputs = if ms.phase == MatchPhase::Fighting {
            inputs.0[f.player]
        } else {
            0
        };
    }
}

/// The full fighter state machine. Runs once per sim tick per fighter.
pub fn fighter_fsm(mut events: ResMut<SimEventQueue>, mut q: Query<(&mut Fighter, &Transform)>) {
    // Opponent positions for auto-facing.
    let mut xs = [0.0f32; 2];
    for (f, t) in q.iter() {
        xs[f.player] = t.translation.x;
    }

    for (mut f, t) in q.iter_mut() {
        if f.freeze_frames > 0 {
            continue;
        }

        // Facing auto-updates toward the opponent only when grounded and in a
        // neutral state.
        if f.grounded
            && matches!(
                f.state,
                FighterState::Idle | FighterState::Run | FighterState::Crouch
            )
        {
            f.facing_right = xs[1 - f.player] >= t.translation.x;
        }

        let cur = f.cur_inputs;
        let pressed = cur & !f.prev_inputs;
        let fr = f.state_frame;
        let dir = if f.facing_right { 1.0 } else { -1.0 };
        let prev_state = f.state;
        let prev_frame = f.state_frame;

        match f.state {
            FighterState::Dead => {
                // Terminal within a round; round_flow resets between rounds.
            }
            FighterState::Knockdown => {
                if fr >= KNOCKDOWN_TICKS {
                    f.velocity.x = 0.0;
                    enter_state(&mut f, FighterState::Idle);
                }
            }
            FighterState::HitStun => {
                // Airborne hitstun ends via landing -> Knockdown (physics).
                if f.grounded && fr >= f.stun_ticks {
                    f.velocity.x = 0.0;
                    enter_state(&mut f, FighterState::Idle);
                }
            }
            FighterState::BlockStun => {
                if fr >= f.stun_ticks {
                    f.velocity.x = 0.0;
                    if cur & INPUT_BLOCK != 0 {
                        enter_state(&mut f, FighterState::Block);
                    } else {
                        enter_state(&mut f, FighterState::Idle);
                    }
                }
            }
            FighterState::Block => {
                f.velocity.x = 0.0;
                if cur & INPUT_BLOCK == 0 {
                    enter_state(&mut f, FighterState::Idle);
                }
            }
            FighterState::Roll => {
                // Cannot act until finished.
                if fr >= ROLL_TOTAL {
                    f.velocity.x = 0.0;
                    enter_state(&mut f, FighterState::Idle);
                }
            }
            FighterState::Dash => {
                if pressed & INPUT_ATTACK != 0 && fr >= DASH_CANCEL_FROM {
                    // Dash-cancel into attack from t6+.
                    f.velocity.x = 0.0;
                    enter_state(&mut f, FighterState::Attack(AttackStage::Light));
                } else if fr >= DASH_TOTAL {
                    f.velocity.x = 0.0;
                    enter_state(&mut f, FighterState::Idle);
                }
            }
            FighterState::Slide => {
                if fr >= SLIDE_TOTAL {
                    f.velocity.x = 0.0;
                    if cur & INPUT_DOWN != 0 {
                        enter_state(&mut f, FighterState::Crouch);
                    } else {
                        enter_state(&mut f, FighterState::Idle);
                    }
                }
            }
            FighterState::Crouch => {
                f.velocity.x = 0.0;
                if pressed & INPUT_ATTACK != 0 {
                    enter_state(&mut f, FighterState::CrouchAttack);
                } else if cur & INPUT_BLOCK != 0 {
                    enter_state(&mut f, FighterState::Block);
                } else if cur & INPUT_DOWN == 0 {
                    enter_state(&mut f, FighterState::Idle);
                }
            }
            FighterState::Attack(stage) => {
                let md = attack_move_data(f.state).expect("attack stage has move data");
                if let Some(_next) = stage.next()
                    && pressed & INPUT_ATTACK != 0
                    && fr >= md.chain_start
                    && fr <= md.chain_end
                {
                    f.combo_chain_queued = true;
                }
                if fr >= md.total {
                    if f.combo_chain_queued
                        && let Some(next) = stage.next()
                    {
                        enter_state(&mut f, FighterState::Attack(next));
                    } else {
                        enter_state(&mut f, FighterState::Idle);
                    }
                }
            }
            FighterState::CrouchAttack => {
                if fr >= MOVE_CROUCH_ATTACK.total {
                    if cur & INPUT_DOWN != 0 {
                        enter_state(&mut f, FighterState::Crouch);
                    } else {
                        enter_state(&mut f, FighterState::Idle);
                    }
                }
            }
            FighterState::AirAttack => {
                // Landing -> Idle is handled in physics.
                if fr >= MOVE_AIR_ATTACK.total {
                    enter_state(&mut f, FighterState::Fall);
                }
            }
            FighterState::Jump | FighterState::Fall => {
                let h = horiz(cur);
                if h != 0.0 {
                    f.velocity.x = h * WALK_SPEED;
                }
                if pressed & INPUT_ATTACK != 0 && !f.air_attack_used {
                    // Air attack: once per airtime.
                    f.air_attack_used = true;
                    enter_state(&mut f, FighterState::AirAttack);
                } else if f.state == FighterState::Jump && f.velocity.y <= 0.0 {
                    enter_state(&mut f, FighterState::Fall);
                }
            }
            FighterState::Idle | FighterState::Run => {
                let h = horiz(cur);
                if pressed & INPUT_ROLL != 0 {
                    f.velocity.x = dir * ROLL_SPEED;
                    enter_state(&mut f, FighterState::Roll);
                    events.0.push(SimEvent::Roll { player: f.player });
                } else if pressed & INPUT_DASH != 0 {
                    f.velocity.x = dir * DASH_SPEED;
                    enter_state(&mut f, FighterState::Dash);
                    events.0.push(SimEvent::Dash { player: f.player });
                } else if pressed & INPUT_ATTACK != 0 {
                    f.velocity.x = 0.0;
                    enter_state(&mut f, FighterState::Attack(AttackStage::Light));
                } else if cur & INPUT_BLOCK != 0 {
                    f.velocity.x = 0.0;
                    enter_state(&mut f, FighterState::Block);
                } else if pressed & INPUT_UP != 0 {
                    f.velocity.y = JUMP_VELOCITY;
                    f.velocity.x = h * WALK_SPEED;
                    f.grounded = false;
                    enter_state(&mut f, FighterState::Jump);
                    events.0.push(SimEvent::Jump { player: f.player });
                } else if cur & INPUT_DOWN != 0 {
                    if f.state == FighterState::Run {
                        // Crouch while running -> slide, keeping momentum.
                        enter_state(&mut f, FighterState::Slide);
                        events.0.push(SimEvent::Slide { player: f.player });
                    } else {
                        f.velocity.x = 0.0;
                        enter_state(&mut f, FighterState::Crouch);
                    }
                } else if h != 0.0 {
                    f.velocity.x = h * WALK_SPEED;
                    if f.state != FighterState::Run {
                        enter_state(&mut f, FighterState::Run);
                    }
                } else {
                    f.velocity.x = 0.0;
                    if f.state != FighterState::Idle {
                        enter_state(&mut f, FighterState::Idle);
                    }
                }
            }
        }

        // Advance the per-state clock unless a transition reset it this tick.
        if f.state == prev_state && f.state_frame == prev_frame {
            f.state_frame = f.state_frame.saturating_add(1);
        }
        f.prev_inputs = cur;
    }
}

/// Fixed-point-in-time integration: gravity, friction, slide decay, arena
/// clamping and landing transitions.
pub fn physics(mut events: ResMut<SimEventQueue>, mut q: Query<(&mut Fighter, &mut Transform)>) {
    for (mut f, mut t) in q.iter_mut() {
        if f.freeze_frames > 0 {
            continue;
        }

        if !f.grounded {
            f.velocity.y -= GRAVITY * SIM_DT;
        }
        if f.state == FighterState::Slide {
            f.velocity.x *= SLIDE_DECAY;
        }
        // Knockback/pushback decay while grounded in stun or attack states.
        if f.grounded
            && matches!(
                f.state,
                FighterState::HitStun
                    | FighterState::BlockStun
                    | FighterState::Attack(_)
                    | FighterState::CrouchAttack
                    | FighterState::Knockdown
                    | FighterState::Dead
            )
        {
            f.velocity.x *= GROUND_FRICTION;
            if f.velocity.x.abs() < 5.0 {
                f.velocity.x = 0.0;
            }
        }

        t.translation.x = (t.translation.x + f.velocity.x * SIM_DT).clamp(ARENA_LEFT, ARENA_RIGHT);
        t.translation.y += f.velocity.y * SIM_DT;

        if t.translation.y <= GROUND_Y {
            t.translation.y = GROUND_Y;
            f.velocity.y = 0.0;
            if !f.grounded {
                f.grounded = true;
                f.air_attack_used = false;
                match f.state {
                    FighterState::HitStun => {
                        // Launched and landed during hitstun -> knockdown.
                        f.velocity.x = 0.0;
                        enter_state(&mut f, FighterState::Knockdown);
                    }
                    FighterState::Jump | FighterState::Fall | FighterState::AirAttack => {
                        f.velocity.x = 0.0;
                        enter_state(&mut f, FighterState::Idle);
                        events.0.push(SimEvent::Land { player: f.player });
                    }
                    _ => {}
                }
            }
        } else {
            f.grounded = false;
        }
    }
}
