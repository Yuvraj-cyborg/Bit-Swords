//! Match flow: round intro -> fighting -> round over -> next round or match
//! over, best of 3, 99-second round timer, PERFECT/timeout/draw handling.

use bevy::prelude::*;

use crate::game::core::consts::*;
use crate::game::sim::events::{SimEvent, SimEventQueue};
use crate::game::sim::fighter::{Fighter, FighterState, enter_state, reset_fighter};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MatchPhase {
    /// "ROUND N" then "FIGHT!" — counts down from [`ROUND_INTRO_TICKS`].
    RoundIntro {
        ticks_left: u32,
    },
    Fighting,
    /// K.O./TIME UP/PERFECT banner; losers play their death anim.
    RoundOver {
        ticks_left: u32,
        winner: Option<usize>,
        perfect: bool,
        timeout: bool,
    },
    MatchOver {
        winner: usize,
    },
}

#[derive(Resource, Debug, Clone)]
pub struct MatchState {
    pub phase: MatchPhase,
    /// 1-based round number (draws replay the same number).
    pub round: u32,
    pub wins: [u32; 2],
    /// Remaining Fighting ticks in the current round.
    pub timer: u32,
}

impl Default for MatchState {
    fn default() -> Self {
        Self {
            phase: MatchPhase::RoundIntro {
                ticks_left: ROUND_INTRO_TICKS,
            },
            round: 1,
            wins: [0, 0],
            timer: ROUND_TICKS,
        }
    }
}

/// Last system of the sim tick: advances the match phase counters and detects
/// round ends from fighter state.
pub fn round_flow(
    mut ms: ResMut<MatchState>,
    mut events: ResMut<SimEventQueue>,
    mut q: Query<(&mut Fighter, &mut Transform)>,
) {
    match ms.phase {
        MatchPhase::RoundIntro { ticks_left } => {
            let t = ticks_left.saturating_sub(1);
            if t == FIGHT_BANNER_TICKS {
                events.0.push(SimEvent::Fight);
            }
            ms.phase = if t == 0 {
                MatchPhase::Fighting
            } else {
                MatchPhase::RoundIntro { ticks_left: t }
            };
        }
        MatchPhase::Fighting => {
            let mut dead = [false; 2];
            let mut hp = [0i32; 2];
            for (f, _) in q.iter() {
                dead[f.player] = f.state == FighterState::Dead;
                hp[f.player] = f.health;
            }

            if dead[0] || dead[1] {
                // K.O. (or double K.O. -> draw, replay round).
                let winner = match (dead[0], dead[1]) {
                    (true, true) => None,
                    (true, false) => Some(1),
                    (false, true) => Some(0),
                    (false, false) => unreachable!(),
                };
                if let Some(w) = winner {
                    ms.wins[w] += 1;
                }
                ms.phase = MatchPhase::RoundOver {
                    ticks_left: ROUND_OVER_TICKS,
                    winner,
                    perfect: winner.is_some_and(|w| hp[w] == MAX_HEALTH),
                    timeout: false,
                };
            } else if ms.timer == 0 {
                // Time up: higher HP wins; equal HP -> draw, replay round.
                let winner = match hp[0].cmp(&hp[1]) {
                    std::cmp::Ordering::Greater => Some(0),
                    std::cmp::Ordering::Less => Some(1),
                    std::cmp::Ordering::Equal => None,
                };
                if let Some(w) = winner {
                    ms.wins[w] += 1;
                    // Loser plays the death anim during the banner.
                    for (mut f, _) in q.iter_mut() {
                        if f.player != w {
                            enter_state(&mut f, FighterState::Dead);
                        }
                    }
                }
                ms.phase = MatchPhase::RoundOver {
                    ticks_left: ROUND_OVER_TICKS,
                    winner,
                    perfect: winner.is_some_and(|w| hp[w] == MAX_HEALTH),
                    timeout: true,
                };
            } else {
                ms.timer -= 1;
            }
        }
        MatchPhase::RoundOver {
            ticks_left, winner, ..
        } => {
            if ticks_left > 1 {
                ms.phase = match ms.phase {
                    MatchPhase::RoundOver {
                        winner,
                        perfect,
                        timeout,
                        ..
                    } => MatchPhase::RoundOver {
                        ticks_left: ticks_left - 1,
                        winner,
                        perfect,
                        timeout,
                    },
                    _ => unreachable!(),
                };
            } else if let Some(w) = winner
                && ms.wins[w] >= WINS_NEEDED
            {
                ms.phase = MatchPhase::MatchOver { winner: w };
                events.0.push(SimEvent::MatchOver { winner: w });
            } else {
                // Next round (draws replay the same round number).
                if winner.is_some() {
                    ms.round += 1;
                }
                ms.timer = ROUND_TICKS;
                ms.phase = MatchPhase::RoundIntro {
                    ticks_left: ROUND_INTRO_TICKS,
                };
                for (mut f, mut t) in q.iter_mut() {
                    reset_fighter(&mut f, &mut t);
                }
                events.0.push(SimEvent::RoundStart { round: ms.round });
            }
        }
        MatchPhase::MatchOver { .. } => {
            // Sim idles; the UI offers rematch / back-to-menu.
        }
    }
}
