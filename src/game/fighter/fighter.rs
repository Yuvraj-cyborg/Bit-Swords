use crate::game::{
    animation::animation::{Animation, Animator},
    game::{ArenaBounds, GameState},
};
use bevy::prelude::*;
use std::collections::HashMap;

const MOVE_SPEED: f32 = 250.0;
const JUMP_FORCE: f32 = 500.0;
const GRAVITY: f32 = 900.0;
const DASH_SPEED: f32 = 600.0;
const ROLL_SPEED: f32 = 400.0;

pub struct FighterPlugin;

impl Plugin for FighterPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::Fighting), spawn_fighters)
            .add_systems(
                Update,
                (
                    handle_fighter_input,
                    apply_physics,
                    update_fighter_animations,
                    face_opponent,
                    check_animation_finished,
                )
                    .run_if(in_state(GameState::Fighting)),
            );
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub enum PlayerID {
    Player1,
    Player2,
}

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub enum FighterState {
    Idle,
    Running,
    Jumping,
    Falling,
    Attacking,
    Hit,
    Dead,
    Rolling,
    Dashing,
    Crouching,
    Sliding,
}

#[derive(Component)]
pub struct Fighter {
    pub player_id: PlayerID,
    pub state: FighterState,
    pub velocity: Vec2,
    pub is_grounded: bool,
    pub facing_right: bool,
    pub health: f32,
    pub max_health: f32,
    pub attack_cooldown: Timer,
    pub hit_stun: Timer,
    pub dash_timer: Timer,
    pub roll_timer: Timer,
    pub slide_timer: Timer,
}

impl Default for Fighter {
    fn default() -> Self {
        Self {
            player_id: PlayerID::Player1,
            state: FighterState::Idle,
            velocity: Vec2::ZERO,
            is_grounded: false,
            facing_right: true,
            health: 129.0,
            max_health: 129.0,
            attack_cooldown: Timer::from_seconds(0.4, TimerMode::Once),
            hit_stun: Timer::from_seconds(0.3, TimerMode::Once),
            dash_timer: Timer::from_seconds(0.2, TimerMode::Once),
            roll_timer: Timer::from_seconds(0.5, TimerMode::Once),
            slide_timer: Timer::from_seconds(0.3, TimerMode::Once),
        }
    }
}

#[derive(Component)]
pub struct Hitbox {
    pub size: Vec2,
    pub offset: Vec2,
    pub damage: f32,
    pub active: bool,
}

fn spawn_fighters(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut texture_atlas_layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
    info!("Spawning fighters...");

    // Create texture atlas layout for FreeKnight sprites (120x80)
    let layout = TextureAtlasLayout::from_grid(UVec2::new(120, 80), 10, 1, None, None);
    let texture_atlas_layout = texture_atlas_layouts.add(layout);

    info!("Created texture atlas layout");

    // Setup animations - note: Animation uses 1-based indexing
    let mut animations = HashMap::new();

    // Idle: 10 frames from _Idle.png
    animations.insert(
        "idle".to_string(),
        Animation {
            start: 1,
            end: 10,
            frame_duration: 0.1,
            looping: true,
        },
    );

    // Run: 10 frames from _Run.png
    animations.insert(
        "run".to_string(),
        Animation {
            start: 1,
            end: 10,
            frame_duration: 0.08,
            looping: true,
        },
    );

    // Jump: 3 frames from _Jump.png
    animations.insert(
        "jump".to_string(),
        Animation {
            start: 1,
            end: 3,
            frame_duration: 0.15,
            looping: false,
        },
    );

    // Attack: 4 frames from _Attack.png
    animations.insert(
        "attack".to_string(),
        Animation {
            start: 1,
            end: 4,
            frame_duration: 0.1,
            looping: false,
        },
    );

    // Hit: 1 frame from _Hit.png
    animations.insert(
        "hit".to_string(),
        Animation {
            start: 1,
            end: 1,
            frame_duration: 0.2,
            looping: false,
        },
    );

    // Death: 10 frames from _Death.png
    animations.insert(
        "death".to_string(),
        Animation {
            start: 1,
            end: 10,
            frame_duration: 0.1,
            looping: false,
        },
    );

    // Roll: 12 frames from _Roll.png
    animations.insert(
        "roll".to_string(),
        Animation {
            start: 1,
            end: 12,
            frame_duration: 0.05,
            looping: false,
        },
    );

    // Dash: 2 frames from _Dash.png
    animations.insert(
        "dash".to_string(),
        Animation {
            start: 1,
            end: 2,
            frame_duration: 0.1,
            looping: false,
        },
    );

    // Crouch: 1 frame from _Crouch.png
    animations.insert(
        "crouch".to_string(),
        Animation {
            start: 1,
            end: 1,
            frame_duration: 0.1,
            looping: true,
        },
    );

    // Slide: 2 frames from _Slide.png
    animations.insert(
        "slide".to_string(),
        Animation {
            start: 1,
            end: 2,
            frame_duration: 0.1,
            looping: false,
        },
    );

    // Spawn Player 1 (left side)
    info!("Spawning Player 1...");
    commands.spawn((
        Sprite {
            image: asset_server.load("FreeKnight_v1/Colour1/Outline/120x80_PNGSheets/_Idle.png"),
            texture_atlas: Some(TextureAtlas {
                layout: texture_atlas_layout.clone(),
                index: 0,
            }),
            ..Default::default()
        },
        Transform::from_translation(Vec3::new(-250.0, 50.0, 1.0)).with_scale(Vec3::splat(6.0)),
        Fighter {
            player_id: PlayerID::Player1,
            facing_right: true,
            ..default()
        },
        Animator {
            animation: "idle".to_string(),
            animations: animations.clone(),
            ..default()
        },
        Hitbox {
            size: Vec2::new(240.0, 160.0),
            offset: Vec2::new(160.0, 0.0),
            damage: 10.0,
            active: false,
        },
    ));

    info!("Spawned Player 1");

    // Spawn Player 2 (right side) - Use Colour2
    info!("Spawning Player 2...");
    commands.spawn((
        Sprite {
            image: asset_server.load("FreeKnight_v1/Colour2/Outline/120x80_PNGSheets/_Idle.png"),
            texture_atlas: Some(TextureAtlas {
                layout: texture_atlas_layout,
                index: 0,
            }),
            flip_x: true,
            ..Default::default()
        },
        Transform::from_translation(Vec3::new(250.0, 50.0, 1.0)).with_scale(Vec3::splat(6.0)),
        Fighter {
            player_id: PlayerID::Player2,
            facing_right: false,
            ..default()
        },
        Animator {
            animation: "idle".to_string(),
            animations,
            ..default()
        },
        Hitbox {
            size: Vec2::new(240.0, 160.0),
            offset: Vec2::new(-160.0, 0.0),
            damage: 10.0,
            active: false,
        },
    ));

    info!("Spawned both fighters!");
}

fn handle_fighter_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut fighters: Query<(&mut Fighter, &mut Sprite)>,
) {
    for (mut fighter, mut _sprite) in fighters.iter_mut() {
        // Skip input if in hit stun, dead, or in a locked state
        if fighter.state == FighterState::Hit
            || fighter.state == FighterState::Dead
            || fighter.state == FighterState::Rolling
            || fighter.state == FighterState::Dashing
            || fighter.state == FighterState::Sliding
            || !fighter.hit_stun.finished()
        {
            continue;
        }

        let mut move_input = 0.0;
        let mut jump_pressed = false;
        let mut attack_pressed = false;
        let mut dash_pressed = false;
        let mut roll_pressed = false;
        let mut crouch_pressed = false;

        match fighter.player_id {
            PlayerID::Player1 => {
                // WASD controls for Player 1
                if keyboard.pressed(KeyCode::KeyA) {
                    move_input -= 1.0;
                }
                if keyboard.pressed(KeyCode::KeyD) {
                    move_input += 1.0;
                }
                if keyboard.just_pressed(KeyCode::KeyW) {
                    jump_pressed = true;
                }
                if keyboard.pressed(KeyCode::KeyS) {
                    crouch_pressed = true;
                }
                if keyboard.just_pressed(KeyCode::KeyG) || keyboard.just_pressed(KeyCode::KeyH) {
                    attack_pressed = true;
                }
                // Shift for dash, Space for roll
                if keyboard.just_pressed(KeyCode::ShiftLeft) {
                    dash_pressed = true;
                }
                if keyboard.just_pressed(KeyCode::Space) {
                    roll_pressed = true;
                }
            }
            PlayerID::Player2 => {
                // Arrow keys for Player 2
                if keyboard.pressed(KeyCode::ArrowLeft) {
                    move_input -= 1.0;
                }
                if keyboard.pressed(KeyCode::ArrowRight) {
                    move_input += 1.0;
                }
                if keyboard.just_pressed(KeyCode::ArrowUp) {
                    jump_pressed = true;
                }
                if keyboard.pressed(KeyCode::ArrowDown) {
                    crouch_pressed = true;
                }
                if keyboard.just_pressed(KeyCode::KeyK) || keyboard.just_pressed(KeyCode::KeyL) {
                    attack_pressed = true;
                }
                // Right shift for dash, M for roll
                if keyboard.just_pressed(KeyCode::ShiftRight) {
                    dash_pressed = true;
                }
                if keyboard.just_pressed(KeyCode::KeyM) {
                    roll_pressed = true;
                }
            }
        }

        // Handle dash (quick forward burst)
        if dash_pressed && fighter.is_grounded && fighter.state != FighterState::Attacking {
            fighter.state = FighterState::Dashing;
            fighter.dash_timer = Timer::from_seconds(0.2, TimerMode::Once);
            let dash_direction = if fighter.facing_right { 1.0 } else { -1.0 };
            fighter.velocity.x = dash_direction * DASH_SPEED;
        }

        // Handle roll (invincibility frames)
        if roll_pressed && fighter.is_grounded && fighter.state != FighterState::Attacking {
            fighter.state = FighterState::Rolling;
            fighter.roll_timer = Timer::from_seconds(0.6, TimerMode::Once);
            let roll_direction = if fighter.facing_right { 1.0 } else { -1.0 };
            fighter.velocity.x = roll_direction * ROLL_SPEED;
        }

        // Handle crouch and slide
        if crouch_pressed && fighter.is_grounded {
            if fighter.velocity.x.abs() > MOVE_SPEED * 0.5
                && fighter.state != FighterState::Crouching
            {
                // Slide when crouching while running
                fighter.state = FighterState::Sliding;
                fighter.slide_timer = Timer::from_seconds(0.4, TimerMode::Once);
            } else if fighter.state != FighterState::Attacking {
                fighter.state = FighterState::Crouching;
                fighter.velocity.x = 0.0; // Stop movement while crouching
            }
        } else if fighter.state == FighterState::Crouching {
            // Release crouch
            fighter.state = FighterState::Idle;
        }

        // Handle movement (only if not in special state)
        if fighter.state != FighterState::Attacking
            && fighter.state != FighterState::Crouching
            && fighter.state != FighterState::Dashing
            && fighter.state != FighterState::Rolling
            && fighter.state != FighterState::Sliding
        {
            fighter.velocity.x = move_input * MOVE_SPEED;
        }

        // Handle jumping
        if jump_pressed
            && fighter.is_grounded
            && fighter.state != FighterState::Attacking
            && fighter.state != FighterState::Crouching
        {
            fighter.velocity.y = JUMP_FORCE;
            fighter.is_grounded = false;
            fighter.state = FighterState::Jumping;
        }

        // Handle attacking
        if attack_pressed
            && fighter.is_grounded
            && fighter.attack_cooldown.finished()
            && fighter.state != FighterState::Attacking
            && fighter.state != FighterState::Crouching
        {
            fighter.state = FighterState::Attacking;
            fighter.attack_cooldown.reset();
        }
    }
}

fn apply_physics(
    time: Res<Time>,
    arena_bounds: Query<&ArenaBounds>,
    mut fighters: Query<(&mut Fighter, &mut Transform)>,
) {
    let Ok(bounds) = arena_bounds.single() else {
        return;
    };

    for (mut fighter, mut transform) in fighters.iter_mut() {
        // Update timers
        fighter.attack_cooldown.tick(time.delta());
        fighter.hit_stun.tick(time.delta());
        fighter.dash_timer.tick(time.delta());
        fighter.roll_timer.tick(time.delta());
        fighter.slide_timer.tick(time.delta());

        // Check if special movement states finished
        if fighter.state == FighterState::Dashing && fighter.dash_timer.finished() {
            fighter.state = FighterState::Idle;
            fighter.velocity.x = 0.0;
        }
        if fighter.state == FighterState::Rolling && fighter.roll_timer.finished() {
            fighter.state = FighterState::Idle;
            fighter.velocity.x = 0.0;
        }
        if fighter.state == FighterState::Sliding && fighter.slide_timer.finished() {
            fighter.state = FighterState::Crouching;
            fighter.velocity.x = 0.0;
        }

        // Apply slide friction
        if fighter.state == FighterState::Sliding {
            fighter.velocity.x *= 0.95; // Slow down during slide
        }

        // Apply gravity
        if !fighter.is_grounded {
            fighter.velocity.y -= GRAVITY * time.delta_secs();
        }

        // Update position
        transform.translation.x += fighter.velocity.x * time.delta_secs();
        transform.translation.y += fighter.velocity.y * time.delta_secs();

        // Ground collision
        if transform.translation.y <= bounds.ground {
            transform.translation.y = bounds.ground;
            fighter.velocity.y = 0.0;
            fighter.is_grounded = true;

            if fighter.state == FighterState::Jumping || fighter.state == FighterState::Falling {
                fighter.state = FighterState::Idle;
            }
        } else {
            fighter.is_grounded = false;
        }

        // Arena side boundaries
        if transform.translation.x < bounds.left {
            transform.translation.x = bounds.left;
        }
        if transform.translation.x > bounds.right {
            transform.translation.x = bounds.right;
        }

        // Update state based on velocity (only for movement states)
        if fighter.state != FighterState::Attacking
            && fighter.state != FighterState::Hit
            && fighter.state != FighterState::Dead
            && fighter.state != FighterState::Dashing
            && fighter.state != FighterState::Rolling
            && fighter.state != FighterState::Sliding
            && fighter.state != FighterState::Crouching
        {
            if !fighter.is_grounded {
                if fighter.velocity.y > 0.0 {
                    fighter.state = FighterState::Jumping;
                } else {
                    fighter.state = FighterState::Falling;
                }
            } else if fighter.velocity.x.abs() > 10.0 {
                fighter.state = FighterState::Running;
            } else {
                fighter.state = FighterState::Idle;
            }
        }
    }
}

fn update_fighter_animations(
    mut fighters: Query<(&Fighter, &mut Animator, &mut Sprite)>,
    asset_server: Res<AssetServer>,
) {
    for (fighter, mut animator, mut sprite) in fighters.iter_mut() {
        // Update sprite flip based on facing direction
        sprite.flip_x = !fighter.facing_right;

        // Change animation and sprite sheet based on state
        let (new_anim, sprite_path) = match fighter.state {
            FighterState::Idle => ("idle", "_Idle.png"),
            FighterState::Running => ("run", "_Run.png"),
            FighterState::Jumping | FighterState::Falling => ("jump", "_Jump.png"),
            FighterState::Attacking => ("attack", "_Attack.png"),
            FighterState::Hit => ("hit", "_Hit.png"),
            FighterState::Dead => ("death", "_Death.png"),
            FighterState::Rolling => ("roll", "_Roll.png"),
            FighterState::Dashing => ("dash", "_Dash.png"),
            FighterState::Crouching => ("crouch", "_Crouch.png"),
            FighterState::Sliding => ("slide", "_Slide.png"),
        };

        // Use correct color folder based on player
        let color_folder = match fighter.player_id {
            PlayerID::Player1 => "Colour1",
            PlayerID::Player2 => "Colour2",
        };

        if animator.animation != new_anim {
            animator.animation = new_anim.to_string();
            sprite.image = asset_server.load(format!(
                "FreeKnight_v1/{}/Outline/120x80_PNGSheets/{}",
                color_folder, sprite_path
            ));
        }
    }
}

fn face_opponent(mut fighters: Query<(&mut Fighter, &Transform)>) {
    let positions: Vec<(PlayerID, Vec3)> = fighters
        .iter()
        .map(|(f, t)| (f.player_id, t.translation))
        .collect();

    if positions.len() != 2 {
        return;
    }

    let p1_pos = positions
        .iter()
        .find(|(id, _)| *id == PlayerID::Player1)
        .unwrap()
        .1;
    let p2_pos = positions
        .iter()
        .find(|(id, _)| *id == PlayerID::Player2)
        .unwrap()
        .1;

    for (mut fighter, _) in fighters.iter_mut() {
        match fighter.player_id {
            PlayerID::Player1 => {
                fighter.facing_right = p2_pos.x > p1_pos.x;
            }
            PlayerID::Player2 => {
                fighter.facing_right = p2_pos.x < p1_pos.x;
            }
        }
    }
}

fn check_animation_finished(mut fighters: Query<(&mut Fighter, &Sprite, &Animator)>) {
    for (mut fighter, sprite, animator) in fighters.iter_mut() {
        // Check if attack animation finished
        if fighter.state == FighterState::Attacking {
            if let Some(atlas) = &sprite.texture_atlas {
                let attack_anim = &animator.animations["attack"];
                if atlas.index >= (attack_anim.end - 1) {
                    fighter.state = FighterState::Idle;
                }
            }
        }

        // Check if hit stun finished
        if fighter.state == FighterState::Hit && fighter.hit_stun.finished() {
            fighter.state = FighterState::Idle;
        }
    }
}
