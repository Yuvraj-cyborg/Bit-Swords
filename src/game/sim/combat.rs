//! Hitbox/hurtbox geometry, hit resolution, blocking, chip damage and body
//! push. Pure sim: everything derives from fighter state + transforms.

use bevy::prelude::*;

use crate::game::core::consts::*;
use crate::game::sim::events::{SimEvent, SimEventQueue};
use crate::game::sim::fighter::{
    AttackStage, Fighter, FighterState, attack_move_data, enter_state,
};
use crate::game::sim::round::{MatchPhase, MatchState};

/// Axis-aligned rect in world space (center + half extents).
#[derive(Debug, Clone, Copy)]
pub struct HitRect {
    pub center: Vec2,
    pub half: Vec2,
}

impl HitRect {
    pub fn overlaps(&self, other: &HitRect) -> bool {
        (self.center.x - other.center.x).abs() <= self.half.x + other.half.x
            && (self.center.y - other.center.y).abs() <= self.half.y + other.half.y
    }
}

/// The attack hitbox a fighter exposes this tick, if any.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ActiveHitbox(pub Option<HitRect>);

/// Hurtbox: (70, 200) centered standing; (70, 130) lowered 35 when
/// crouching/sliding/rolling.
pub fn hurtbox(f: &Fighter, pos: Vec2) -> HitRect {
    if matches!(
        f.state,
        FighterState::Crouch
            | FighterState::CrouchAttack
            | FighterState::Slide
            | FighterState::Roll
    ) {
        HitRect {
            center: pos - Vec2::new(0.0, HURT_LOW_DROP),
            half: Vec2::new(HURT_LOW_W * 0.5, HURT_LOW_H * 0.5),
        }
    } else {
        HitRect {
            center: pos,
            half: Vec2::new(HURT_STAND_W * 0.5, HURT_STAND_H * 0.5),
        }
    }
}

/// Roll i-frames t4-t28, knockdown wakeup and corpses can't be hit.
fn invulnerable(f: &Fighter) -> bool {
    matches!(f.state, FighterState::Knockdown | FighterState::Dead)
        || (f.state == FighterState::Roll
            && f.state_frame >= ROLL_IFRAME_START
            && f.state_frame <= ROLL_IFRAME_END)
}

/// Push grounded, overlapping fighters apart so they can't stand inside each
/// other. Skipped entirely during hitstop so frozen fighters stay frozen.
pub fn body_push(mut q: Query<(&Fighter, &mut Transform)>) {
    let mut pushable = [false; 2];
    let mut x = [0.0f32; 2];
    let mut any = 0;
    for (f, t) in q.iter() {
        pushable[f.player] = f.grounded
            && f.freeze_frames == 0
            && !matches!(f.state, FighterState::Dead | FighterState::Knockdown);
        x[f.player] = t.translation.x;
        any += 1;
    }
    if any != 2 || !pushable[0] || !pushable[1] {
        return;
    }

    let dx = x[1] - x[0];
    let overlap = HURT_STAND_W - dx.abs();
    if overlap <= 0.0 {
        return;
    }
    let push = (overlap * 0.5).min(BODY_PUSH_MAX_PER_TICK);
    // Deterministic tie-break: P1 goes left when perfectly stacked.
    let left_player = if dx >= 0.0 { 0 } else { 1 };
    for (f, mut t) in q.iter_mut() {
        let d = if f.player == left_player { -push } else { push };
        t.translation.x = (t.translation.x + d).clamp(ARENA_LEFT, ARENA_RIGHT);
    }
}

/// Computes the active hitbox for each attacking fighter: rect of size
/// (130, 110) offset (95, 0) from center in the facing direction, only inside
/// the move's active window and only until the move has connected once.
pub fn hitboxes(ms: Res<MatchState>, mut q: Query<(&Fighter, &Transform, &mut ActiveHitbox)>) {
    for (f, t, mut hb) in q.iter_mut() {
        hb.0 = None;
        if ms.phase != MatchPhase::Fighting || f.freeze_frames > 0 || f.has_hit {
            continue;
        }
        let Some(md) = attack_move_data(f.state) else {
            continue;
        };
        if f.state_frame < md.active_start || f.state_frame > md.active_end {
            continue;
        }
        let dir = if f.facing_right { 1.0 } else { -1.0 };
        hb.0 = Some(HitRect {
            center: t.translation.truncate() + Vec2::new(dir * HITBOX_OFFSET_X, 0.0),
            half: Vec2::new(HITBOX_W * 0.5, HITBOX_H * 0.5),
        });
    }
}

struct PendingHit {
    blocked: bool,
    damage: i32,
    stun: u32,
    freeze: u32,
    def_vel: Vec2,
    launch: bool,
    atk_push: f32,
    contact: Vec2,
}

/// Resolves hitbox-vs-hurtbox contacts. Both fighters are evaluated against a
/// pre-resolution snapshot so simultaneous hits trade symmetrically.
pub fn resolve_hits(
    ms: Res<MatchState>,
    mut events: ResMut<SimEventQueue>,
    mut q: Query<(&mut Fighter, &Transform, &ActiveHitbox)>,
) {
    if ms.phase != MatchPhase::Fighting {
        return;
    }

    let mut snap: Vec<(Fighter, Vec2, Option<HitRect>)> = q
        .iter()
        .map(|(f, t, hb)| (f.clone(), t.translation.truncate(), hb.0))
        .collect();
    if snap.len() != 2 {
        return;
    }
    snap.sort_by_key(|(f, _, _)| f.player);

    let mut pending: [Option<PendingHit>; 2] = [None, None];
    for atk in 0..2usize {
        let def = 1 - atk;
        let Some(hb) = snap[atk].2 else {
            continue;
        };
        let af = &snap[atk].0;
        let (df, dpos) = (&snap[def].0, snap[def].1);
        if invulnerable(df) || !hb.overlaps(&hurtbox(df, dpos)) {
            continue;
        }
        let Some(md) = attack_move_data(af.state) else {
            continue;
        };
        let dir = if af.facing_right { 1.0 } else { -1.0 };
        let finisher = af.state == FighterState::Attack(AttackStage::Finisher);
        let blocked =
            matches!(df.state, FighterState::Block | FighterState::BlockStun) && df.grounded;

        pending[atk] = Some(if blocked {
            PendingHit {
                blocked: true,
                // 25% chip damage, at least 1.
                damage: (md.damage / 4).max(1),
                stun: md.blockstun,
                freeze: FREEZE_BLOCK,
                // Half pushback to the defender, small pushback to attacker.
                def_vel: Vec2::new(dir * md.knockback.x * 0.5, 0.0),
                launch: false,
                atk_push: -dir * BLOCK_ATTACKER_PUSHBACK,
                contact: hb.center,
            }
        } else {
            // Finisher or any airborne hit launches the defender.
            let launch = finisher || !df.grounded;
            PendingHit {
                blocked: false,
                damage: md.damage,
                stun: md.hitstun,
                freeze: if finisher {
                    FREEZE_FINISHER
                } else {
                    FREEZE_HIT
                },
                def_vel: Vec2::new(
                    dir * md.knockback.x,
                    if launch { md.knockback.y } else { 0.0 },
                ),
                launch,
                atk_push: 0.0,
                contact: hb.center,
            }
        });
    }

    if pending[0].is_none() && pending[1].is_none() {
        return;
    }

    for (mut f, _t, _hb) in q.iter_mut() {
        let me = f.player;
        // Attacker-side effects.
        if let Some(p) = &pending[me] {
            f.has_hit = true;
            f.freeze_frames = f.freeze_frames.max(p.freeze);
            if p.blocked {
                f.velocity.x = p.atk_push;
            }
        }
        // Defender-side effects.
        if let Some(p) = &pending[1 - me] {
            f.freeze_frames = f.freeze_frames.max(p.freeze);
            f.velocity = p.def_vel;
            f.stun_ticks = p.stun;
            if p.blocked {
                // Chip can never kill: floor at 1 HP.
                f.health = (f.health - p.damage).max(1);
                enter_state(&mut f, FighterState::BlockStun);
                events.0.push(SimEvent::Block {
                    player: me,
                    pos: p.contact,
                });
            } else {
                f.health = (f.health - p.damage).max(0);
                if p.launch {
                    f.grounded = false;
                }
                events.0.push(SimEvent::Hit {
                    player: me,
                    damage: p.damage,
                    pos: p.contact,
                });
                if f.health <= 0 {
                    enter_state(&mut f, FighterState::Dead);
                    events.0.push(SimEvent::Ko { player: me });
                } else {
                    enter_state(&mut f, FighterState::HitStun);
                }
            }
        }
    }
}
