use crate::game::{
    fighter::fighter::{Fighter, FighterState, Hitbox, PlayerID},
    game::GameState,
};
use bevy::prelude::*;

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (update_hitboxes, detect_hits, check_round_end).run_if(in_state(GameState::Fighting)),
        );
    }
}

fn update_hitboxes(mut fighters: Query<(&mut Fighter, &mut Hitbox, &Sprite)>) {
    for (fighter, mut hitbox, sprite) in fighters.iter_mut() {
        // Activate hitbox during attack animation frames 1-3 (attack has 4 frames total)
        if fighter.state == FighterState::Attacking {
            if let Some(atlas) = &sprite.texture_atlas {
                let current_frame = atlas.index;
                hitbox.active = current_frame >= 1 && current_frame <= 3;
                if hitbox.active {
                    info!(
                        "Hitbox ACTIVE for {:?} at frame {}",
                        fighter.player_id, current_frame
                    );
                }
            } else {
                hitbox.active = false;
            }
        } else {
            hitbox.active = false;
        }

        // Update hitbox offset based on facing direction (scaled for 4x sprites)
        if fighter.facing_right {
            hitbox.offset.x = 160.0;
        } else {
            hitbox.offset.x = -160.0;
        }
    }
}

fn detect_hits(mut fighters: Query<(&mut Fighter, &Transform, &Hitbox)>) {
    let mut hits: Vec<(PlayerID, f32)> = Vec::new();

    // Check all fighter pairs for collisions
    let mut iter = fighters.iter_combinations_mut();
    while let Some([attacker, defender]) = iter.fetch_next() {
        let (attacker_fighter, attacker_transform, attacker_hitbox) = attacker;
        let (defender_fighter, defender_transform, _) = defender;

        if !attacker_hitbox.active {
            continue;
        }

        // Simple distance-based collision between fighters
        let attacker_pos = attacker_transform.translation.xy();
        let defender_pos = defender_transform.translation.xy();
        let distance = attacker_pos.distance(defender_pos);

        // Hit if within range (characters are close enough)
        let hit_range = 400.0; // Range for attack to connect

        info!(
            "Attack check: {:?} -> {:?}, distance: {}, range: {}",
            attacker_fighter.player_id, defender_fighter.player_id, distance, hit_range
        );

        if distance < hit_range {
            hits.push((attacker_fighter.player_id, attacker_hitbox.damage));
            info!(
                "HIT REGISTERED! {:?} hits {:?}",
                attacker_fighter.player_id, defender_fighter.player_id
            );
        }
    }

    // Apply damage
    for (attacker_id, damage) in hits {
        for (mut fighter, _, _) in fighters.iter_mut() {
            if fighter.player_id != attacker_id
                && fighter.state != FighterState::Dead
                && fighter.state != FighterState::Hit
            {
                info!(
                    ">>> DAMAGE APPLIED! Player {:?} takes {} damage. Health: {} -> {}",
                    fighter.player_id,
                    damage,
                    fighter.health,
                    fighter.health - damage
                );
                fighter.health -= damage;
                fighter.state = FighterState::Hit;
                fighter.hit_stun.reset();

                if fighter.health <= 0.0 {
                    fighter.health = 0.0;
                    fighter.state = FighterState::Dead;
                    info!("Player {:?} is defeated!", fighter.player_id);
                }
            }
        }
    }
}

fn check_round_end(fighters: Query<&Fighter>, mut next_state: ResMut<NextState<GameState>>) {
    let dead_count = fighters
        .iter()
        .filter(|f| f.state == FighterState::Dead)
        .count();

    if dead_count > 0 {
        next_state.set(GameState::RoundEnd);
    }
}
