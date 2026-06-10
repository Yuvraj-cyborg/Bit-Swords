//! Deterministic rule-based CPU opponent for VS CPU mode.
//!
//! Writes P2's input bits into [`SimInputs`] once per sim tick (FixedUpdate,
//! ordered before the sim driver). Uses a constant-seeded xorshift32 PRNG —
//! no `rand` — so the same match plays out identically given the same P1
//! inputs.

use bevy::prelude::*;

use crate::game::core::AppState;
use crate::game::core::{
    GameMode, INPUT_ATTACK, INPUT_BLOCK, INPUT_DASH, INPUT_DOWN, INPUT_LEFT, INPUT_RIGHT,
    INPUT_ROLL, INPUT_UP, Paused, SimInputs,
};
use crate::game::sim::fighter::{Fighter, FighterState};
use crate::game::sim::round::{MatchPhase, MatchState};
use crate::game::sim::run_sim;

const AI_SEED: u32 = 0xB5AD_4ECE;
/// Range (in world units) inside which the CPU mixes attacks instead of
/// approaching.
const ENGAGE_RANGE: f32 = 240.0;

#[derive(Resource, Debug, Clone)]
pub struct CpuAi {
    rng: u32,
    /// Current committed action mask, held for `plan_ticks` ticks.
    plan: u16,
    plan_ticks: u32,
}

impl Default for CpuAi {
    fn default() -> Self {
        Self {
            rng: AI_SEED,
            plan: 0,
            plan_ticks: 0,
        }
    }
}

impl CpuAi {
    fn next(&mut self) -> u32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }
}

pub struct AiPlugin;

impl Plugin for AiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CpuAi>()
            .add_systems(OnEnter(AppState::InGame), reset_ai)
            .add_systems(
                FixedUpdate,
                cpu_ai.before(run_sim).run_if(in_state(AppState::InGame)),
            );
    }
}

fn reset_ai(mut ai: ResMut<CpuAi>) {
    *ai = CpuAi::default();
}

fn cpu_ai(
    mode: Res<GameMode>,
    paused: Res<Paused>,
    ms: Res<MatchState>,
    mut ai: ResMut<CpuAi>,
    fighters: Query<(&Fighter, &Transform)>,
    mut inputs: ResMut<SimInputs>,
) {
    if *mode != GameMode::VsCpu || paused.0 {
        return;
    }
    if ms.phase != MatchPhase::Fighting {
        inputs.0[1] = 0;
        ai.plan = 0;
        ai.plan_ticks = 0;
        return;
    }

    let mut me: Option<(FighterState, u32, i32, f32)> = None;
    let mut foe: Option<(FighterState, u32, f32)> = None;
    for (f, t) in &fighters {
        if f.player == 1 {
            me = Some((f.state, f.state_frame, f.health, t.translation.x));
        } else {
            foe = Some((f.state, f.state_frame, t.translation.x));
        }
    }
    let (Some((_, _, my_hp, my_x)), Some((foe_state, foe_frame, foe_x))) = (me, foe) else {
        return;
    };

    let dist = (foe_x - my_x).abs();
    let toward = if foe_x > my_x {
        INPUT_RIGHT
    } else {
        INPUT_LEFT
    };
    let away = if foe_x > my_x {
        INPUT_LEFT
    } else {
        INPUT_RIGHT
    };

    // Commit to a plan for a handful of ticks so the CPU doesn't twitch.
    if ai.plan_ticks == 0 {
        let r = ai.next();
        if my_hp < 30 && dist < 250.0 && r % 8 < 2 {
            // Low health: roll out (i-frames carry it through the opponent).
            ai.plan = INPUT_ROLL;
            ai.plan_ticks = 10;
        } else if dist > ENGAGE_RANGE {
            // Approach; occasionally dash in or jump.
            let mut plan = toward;
            if r.is_multiple_of(16) {
                plan |= INPUT_DASH;
            }
            if r % 32 == 1 {
                plan |= INPUT_UP;
            }
            ai.plan = plan;
            ai.plan_ticks = 8 + ((r >> 8) % 10);
        } else {
            // In range: mix attacks, crouch pokes, blocks and footsies.
            match (r >> 4) % 16 {
                0..=4 => {
                    ai.plan = INPUT_ATTACK;
                    ai.plan_ticks = 16;
                }
                5..=6 => {
                    ai.plan = INPUT_DOWN;
                    ai.plan_ticks = 12;
                }
                7 => {
                    ai.plan = INPUT_DOWN | INPUT_ATTACK;
                    ai.plan_ticks = 18;
                }
                8 => {
                    ai.plan = INPUT_BLOCK;
                    ai.plan_ticks = 18;
                }
                9..=10 => {
                    ai.plan = toward;
                    ai.plan_ticks = 8;
                }
                11 => {
                    ai.plan = away;
                    ai.plan_ticks = 10;
                }
                12 => {
                    ai.plan = INPUT_UP | toward;
                    ai.plan_ticks = 10;
                }
                _ => {
                    ai.plan = 0;
                    ai.plan_ticks = 6;
                }
            }
        }
    } else {
        ai.plan_ticks -= 1;
    }

    let mut mask = ai.plan;
    // Pulse the attack bit so the sim sees fresh just-pressed edges — this is
    // what lets the CPU chain combos.
    if mask & INPUT_ATTACK != 0 && (ai.plan_ticks / 3) % 2 == 1 {
        mask &= !INPUT_ATTACK;
    }

    // Reaction: sometimes block when the opponent's attack is in startup.
    if matches!(
        foe_state,
        FighterState::Attack(_) | FighterState::CrouchAttack | FighterState::AirAttack
    ) && foe_frame < 6
    {
        let r = ai.next();
        if r % 4 < 2 {
            mask = INPUT_BLOCK;
        }
    }

    inputs.0[1] = mask;
}
