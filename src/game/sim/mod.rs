//! Deterministic simulation core.
//!
//! All sim systems live in a custom [`SimSchedule`] executed at 60 Hz from
//! `FixedUpdate` (local modes; the netcode stage will run the same systems
//! from `GgrsSchedule`). System order is fixed:
//! `tick_freeze -> apply_inputs -> fighter_fsm -> physics -> body_push ->
//! hitboxes -> resolve_hits -> round_flow`.

pub mod combat;
pub mod events;
pub mod fighter;
pub mod round;

use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;

use crate::game::core::consts::*;
use crate::game::core::{AppState, GameMode, Paused, SimInputs};
use crate::game::sim::combat::ActiveHitbox;
use crate::game::sim::events::{SimEvent, SimEventQueue};
use crate::game::sim::fighter::Fighter;
use crate::game::sim::round::MatchState;
use crate::game::view::animation::{FighterSheets, SheetId};

#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SimSchedule;

pub struct SimPlugin;

impl Plugin for SimPlugin {
    fn build(&self, app: &mut App) {
        let mut schedule = Schedule::new(SimSchedule);
        schedule.add_systems(
            (
                fighter::tick_freeze,
                fighter::apply_inputs,
                fighter::fighter_fsm,
                fighter::physics,
                combat::body_push,
                combat::hitboxes,
                combat::resolve_hits,
                round::round_flow,
            )
                .chain(),
        );
        app.add_schedule(schedule)
            .insert_resource(Time::<Fixed>::from_hz(60.0))
            .init_resource::<SimEventQueue>()
            .init_resource::<MatchState>()
            .add_event::<SimEvent>()
            .add_systems(FixedUpdate, run_sim.run_if(in_state(AppState::InGame)))
            .add_systems(
                Update,
                (events::bridge_sim_events, events::debug_log_sim_events).chain(),
            )
            .add_systems(OnEnter(AppState::InGame), setup_match)
            .add_systems(OnExit(AppState::InGame), teardown_match);
    }
}

/// Drives one sim tick for the local modes. Online (GGRS) gets its own driver
/// in the netcode stage; pause halts the sim entirely.
pub fn run_sim(world: &mut World) {
    if world.resource::<Paused>().0 {
        return;
    }
    if *world.resource::<GameMode>() == GameMode::Online {
        return;
    }
    world.run_schedule(SimSchedule);
}

fn setup_match(
    mut commands: Commands,
    sheets: Res<FighterSheets>,
    mut inputs: ResMut<SimInputs>,
    mut paused: ResMut<Paused>,
    mut queue: ResMut<SimEventQueue>,
) {
    *inputs = SimInputs::default();
    paused.0 = false;
    commands.insert_resource(MatchState::default());
    queue.0.push(SimEvent::RoundStart { round: 1 });

    for player in 0..2usize {
        let (image, layout) = sheets.get(player, SheetId::Idle);
        let x = if player == 0 { -SPAWN_X } else { SPAWN_X };
        commands.spawn((
            Fighter::new(player),
            ActiveHitbox::default(),
            Sprite {
                image,
                texture_atlas: Some(TextureAtlas { layout, index: 0 }),
                flip_x: player == 1,
                ..default()
            },
            Transform::from_translation(Vec3::new(x, GROUND_Y, 1.0))
                .with_scale(Vec3::splat(FIGHTER_SCALE)),
        ));
    }
}

fn teardown_match(mut commands: Commands, fighters: Query<Entity, With<Fighter>>) {
    for entity in &fighters {
        commands.entity(entity).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::core::{INPUT_ATTACK, INPUT_BLOCK, INPUT_ROLL};
    use crate::game::sim::fighter::FighterState;
    use crate::game::sim::round::MatchPhase;

    /// Bare world + SimSchedule: proves the sim runs without Time, input
    /// devices or render resources.
    fn sim_world() -> World {
        let mut world = World::new();
        world.init_resource::<SimEventQueue>();
        world.init_resource::<SimInputs>();
        world.insert_resource(MatchState::default());
        let mut schedule = Schedule::new(SimSchedule);
        schedule.add_systems(
            (
                fighter::tick_freeze,
                fighter::apply_inputs,
                fighter::fighter_fsm,
                fighter::physics,
                combat::body_push,
                combat::hitboxes,
                combat::resolve_hits,
                round::round_flow,
            )
                .chain(),
        );
        world.add_schedule(schedule);
        for player in 0..2usize {
            let x = if player == 0 { -SPAWN_X } else { SPAWN_X };
            world.spawn((
                Fighter::new(player),
                ActiveHitbox::default(),
                Transform::from_xyz(x, GROUND_Y, 1.0),
            ));
        }
        world
    }

    fn tick(world: &mut World, n: u32) {
        for _ in 0..n {
            world.run_schedule(SimSchedule);
        }
    }

    fn set_inputs(world: &mut World, p1: u16, p2: u16) {
        world.resource_mut::<SimInputs>().0 = [p1, p2];
    }

    fn fighter(world: &mut World, player: usize) -> Fighter {
        let mut q = world.query::<&Fighter>();
        q.iter(world).find(|f| f.player == player).unwrap().clone()
    }

    fn edit_fighter(world: &mut World, player: usize, f: impl Fn(&mut Fighter, &mut Transform)) {
        let mut q = world.query::<(&mut Fighter, &mut Transform)>();
        for (mut fighter, mut transform) in q.iter_mut(world) {
            if fighter.player == player {
                f(&mut fighter, &mut transform);
            }
        }
    }

    fn phase(world: &World) -> MatchPhase {
        world.resource::<MatchState>().phase
    }

    /// Fast-forward through the round intro and bring the fighters close.
    fn start_fight_close(world: &mut World) {
        tick(world, ROUND_INTRO_TICKS);
        assert_eq!(phase(world), MatchPhase::Fighting);
        edit_fighter(world, 0, |_, t| t.translation.x = -40.0);
        edit_fighter(world, 1, |_, t| t.translation.x = 40.0);
        // One neutral tick so auto-facing settles.
        tick(world, 1);
    }

    #[test]
    fn intro_counts_down_to_fighting() {
        let mut world = sim_world();
        assert!(matches!(phase(&world), MatchPhase::RoundIntro { .. }));
        tick(&mut world, ROUND_INTRO_TICKS);
        assert_eq!(phase(&world), MatchPhase::Fighting);
    }

    #[test]
    fn light_attack_hits_for_8() {
        let mut world = sim_world();
        start_fight_close(&mut world);
        set_inputs(&mut world, INPUT_ATTACK, 0);
        tick(&mut world, 1);
        set_inputs(&mut world, 0, 0);
        tick(&mut world, MOVE_LIGHT.active_end);
        let p2 = fighter(&mut world, 1);
        assert_eq!(p2.health, MAX_HEALTH - MOVE_LIGHT.damage);
        assert_eq!(p2.state, FighterState::HitStun);
        let p1 = fighter(&mut world, 0);
        assert!(p1.has_hit, "move must hit only once per activation");
    }

    #[test]
    fn hitstun_recovers_to_idle() {
        let mut world = sim_world();
        start_fight_close(&mut world);
        set_inputs(&mut world, INPUT_ATTACK, 0);
        tick(&mut world, 1);
        set_inputs(&mut world, 0, 0);
        // Move total + hitstop + hitstun is comfortably under 80 ticks.
        tick(&mut world, 80);
        assert_eq!(fighter(&mut world, 1).state, FighterState::Idle);
        assert_eq!(fighter(&mut world, 0).state, FighterState::Idle);
    }

    #[test]
    fn block_takes_chip_and_cannot_kill() {
        let mut world = sim_world();
        start_fight_close(&mut world);
        edit_fighter(&mut world, 1, |f, _| f.health = 2);
        set_inputs(&mut world, 0, INPUT_BLOCK);
        tick(&mut world, 2);
        assert_eq!(fighter(&mut world, 1).state, FighterState::Block);
        set_inputs(&mut world, INPUT_ATTACK, INPUT_BLOCK);
        tick(&mut world, 1);
        set_inputs(&mut world, 0, INPUT_BLOCK);
        tick(&mut world, MOVE_LIGHT.active_end);
        let p2 = fighter(&mut world, 1);
        assert_eq!(p2.state, FighterState::BlockStun);
        assert_eq!(p2.health, 1, "chip damage must floor at 1 HP");
        assert_eq!(phase(&world), MatchPhase::Fighting, "no chip kill");
    }

    #[test]
    fn roll_iframes_avoid_the_hit() {
        let mut world = sim_world();
        start_fight_close(&mut world);
        // Both press on the same tick: P2's roll i-frames (t4-t28) cover
        // P1's light active window (t6-t12).
        set_inputs(&mut world, INPUT_ATTACK, INPUT_ROLL);
        tick(&mut world, 1);
        set_inputs(&mut world, 0, 0);
        tick(&mut world, MOVE_LIGHT.active_end);
        assert_eq!(fighter(&mut world, 1).health, MAX_HEALTH);
    }

    #[test]
    fn attack_whiffs_when_facing_away() {
        let mut world = sim_world();
        start_fight_close(&mut world);
        set_inputs(&mut world, INPUT_ATTACK, 0);
        tick(&mut world, 1);
        set_inputs(&mut world, 0, 0);
        // Force the attacker to face away mid-move (facing is locked while
        // attacking, so this sticks).
        edit_fighter(&mut world, 0, |f, _| f.facing_right = false);
        tick(&mut world, MOVE_LIGHT.active_end);
        assert_eq!(
            fighter(&mut world, 1).health,
            MAX_HEALTH,
            "hitbox extends in the facing direction only"
        );
    }

    /// Ticks until the attacker is in `stage` with `state_frame` inside the
    /// chain window and not frozen by hitstop, then presses ATTACK for one
    /// FSM-visible tick.
    fn press_attack_in_chain_window(world: &mut World, stage: AttackStage, window: (u32, u32)) {
        for _ in 0..200 {
            let p1 = fighter(world, 0);
            if p1.state == FighterState::Attack(stage)
                && p1.freeze_frames == 0
                && p1.state_frame >= window.0
                && p1.state_frame < window.1
            {
                set_inputs(world, INPUT_ATTACK, 0);
                tick(world, 1);
                set_inputs(world, 0, 0);
                return;
            }
            tick(world, 1);
        }
        panic!("never reached the {stage:?} chain window");
    }

    #[test]
    fn combo_chains_light_combo2_finisher() {
        let mut world = sim_world();
        start_fight_close(&mut world);
        set_inputs(&mut world, INPUT_ATTACK, 0);
        tick(&mut world, 1);
        set_inputs(&mut world, 0, 0);
        assert_eq!(
            fighter(&mut world, 0).state,
            FighterState::Attack(AttackStage::Light)
        );

        press_attack_in_chain_window(
            &mut world,
            AttackStage::Light,
            (MOVE_LIGHT.chain_start, MOVE_LIGHT.chain_end),
        );
        let mut saw_combo2 = false;
        for _ in 0..80 {
            tick(&mut world, 1);
            if fighter(&mut world, 0).state == FighterState::Attack(AttackStage::Combo2) {
                saw_combo2 = true;
                break;
            }
        }
        assert!(saw_combo2, "light must chain into combo2");

        press_attack_in_chain_window(
            &mut world,
            AttackStage::Combo2,
            (MOVE_COMBO2.chain_start, MOVE_COMBO2.chain_end),
        );
        let mut saw_finisher = false;
        for _ in 0..80 {
            tick(&mut world, 1);
            if fighter(&mut world, 0).state == FighterState::Attack(AttackStage::Finisher) {
                saw_finisher = true;
                break;
            }
        }
        assert!(saw_finisher, "combo2 must chain into the finisher");

        // The finisher launches: the defender must end up knocked down.
        let mut saw_knockdown = false;
        for _ in 0..200 {
            tick(&mut world, 1);
            if fighter(&mut world, 1).state == FighterState::Knockdown {
                saw_knockdown = true;
                break;
            }
        }
        assert!(saw_knockdown, "finisher must launch into knockdown");
        assert_eq!(
            fighter(&mut world, 1).health,
            MAX_HEALTH - MOVE_LIGHT.damage - MOVE_COMBO2.damage - MOVE_FINISHER.damage
        );
    }

    #[test]
    fn ko_ends_round_and_two_rounds_end_match() {
        let mut world = sim_world();
        for round in 0..2 {
            start_fight_close(&mut world);
            edit_fighter(&mut world, 1, |f, _| f.health = 1);
            set_inputs(&mut world, INPUT_ATTACK, 0);
            tick(&mut world, 1);
            set_inputs(&mut world, 0, 0);
            tick(&mut world, MOVE_LIGHT.active_end);
            assert_eq!(fighter(&mut world, 1).state, FighterState::Dead);
            assert!(matches!(
                phase(&world),
                MatchPhase::RoundOver {
                    winner: Some(0),
                    timeout: false,
                    ..
                }
            ));
            assert_eq!(world.resource::<MatchState>().wins[0], round + 1);
            tick(&mut world, ROUND_OVER_TICKS);
        }
        assert_eq!(phase(&world), MatchPhase::MatchOver { winner: 0 });
    }

    #[test]
    fn timeout_awards_round_to_higher_hp() {
        let mut world = sim_world();
        tick(&mut world, ROUND_INTRO_TICKS);
        edit_fighter(&mut world, 1, |f, _| f.health = 50);
        world.resource_mut::<MatchState>().timer = 1;
        tick(&mut world, 2);
        assert!(matches!(
            phase(&world),
            MatchPhase::RoundOver {
                winner: Some(0),
                timeout: true,
                perfect: true,
                ..
            }
        ));
        // Fighters reset for the next round.
        tick(&mut world, ROUND_OVER_TICKS);
        assert!(matches!(phase(&world), MatchPhase::RoundIntro { .. }));
        assert_eq!(world.resource::<MatchState>().round, 2);
        let p2 = fighter(&mut world, 1);
        assert_eq!(p2.health, MAX_HEALTH);
        assert_eq!(p2.state, FighterState::Idle);
    }

    #[test]
    fn body_push_separates_overlapping_fighters() {
        let mut world = sim_world();
        tick(&mut world, ROUND_INTRO_TICKS);
        edit_fighter(&mut world, 0, |_, t| t.translation.x = -5.0);
        edit_fighter(&mut world, 1, |_, t| t.translation.x = 5.0);
        tick(&mut world, 60);
        let mut q = world.query::<(&Fighter, &Transform)>();
        let mut xs = [0.0f32; 2];
        for (f, t) in q.iter(&world) {
            xs[f.player] = t.translation.x;
        }
        assert!(
            (xs[1] - xs[0]) >= HURT_STAND_W - 0.5,
            "fighters must not stand inside each other (dx = {})",
            xs[1] - xs[0]
        );
    }

    #[test]
    fn roll_dash_slide_durations_resolve_to_idle() {
        let mut world = sim_world();
        start_fight_close(&mut world);
        set_inputs(&mut world, INPUT_ROLL, 0);
        tick(&mut world, 1);
        set_inputs(&mut world, 0, 0);
        assert_eq!(fighter(&mut world, 0).state, FighterState::Roll);
        tick(&mut world, ROLL_TOTAL + 1);
        assert_eq!(fighter(&mut world, 0).state, FighterState::Idle);
    }

    use crate::game::sim::fighter::{AttackStage, MOVE_COMBO2, MOVE_FINISHER, MOVE_LIGHT};
}
