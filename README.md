# Bit Swords

A fast-paced 2D fighting game built with Bevy game engine, inspired by classic pixel-art fighters.

## Features

- **Two-player local multiplayer combat**
- **Dynamic health bar system** with visual feedback
- **Smooth animations** using FreeKnight character sprites
- **Physics-based movement** with gravity, jumping, and ground detection
- **Hit detection and combo system**
- **Round-based gameplay** with automatic winner detection
- **Arena boundaries** to keep fighters in the action

## Game Mechanics

- **Health**: Each fighter starts with 100 HP
- **Damage**: Attacks deal 10 HP damage
- **Attack Frames**: Hitboxes are active during frames 3-6 of the attack animation
- **Hit Stun**: 0.3 seconds after being hit
- **Attack Cooldown**: 0.5 seconds between attacks
- **Movement Speed**: 200 units/second
- **Jump Force**: 400 units
- **Gravity**: 800 units/second²

## Character States

1. **Idle** - Standing still
2. **Walking** - Moving left or right
3. **Jumping** - In the air (ascending)
4. **Falling** - In the air (descending)
5. **Attacking** - Executing an attack
6. **Hit** - Taking damage (stun state)
7. **Dead** - Knocked out (round ends)

## Assets

The game uses the **FreeKnight v1** sprite pack with various animations:
- Idle animation (10 frames)
- Run animation (10 frames)
- Jump animation (3 frames)
- Attack animation (10 frames)
- Hit animation (3 frames)
- Death animation (10 frames)

## How to Play

1. Build and run the game:
   ```bash
   cargo run
   ```

2. The game starts immediately in Fighting state with both characters spawned

3. Use your respective controls to:
   - Move around the arena
   - Jump to avoid attacks or reposition
   - Attack when in range (watch for the attack cooldown)

4. Reduce your opponent's health to 0 to win the round

5. Press SPACE to restart and play again

## Technical Details

- **Engine**: Bevy 0.16.0
- **Resolution**: 1280x720
- **Target FPS**: 60 (Bevy default)
- **Physics**: Fixed timestep for consistent movement
- **Arena Bounds**: -600 to +600 on X-axis, -280 ground level

## Game States

1. **MainMenu** - (Not implemented yet, goes directly to Fighting)
2. **Fighting** - Active gameplay
3. **RoundEnd** - Victory screen with restart option

## Code Structure

```
src/
├── main.rs              # Entry point
└── game/
    ├── mod.rs           # Module declarations
    ├── game.rs          # Game plugin and arena setup
    ├── animation/       # Sprite animation system
    ├── fighter/         # Fighter logic and controls
    ├── combat/          # Hit detection and damage
    └── ui/              # Health bars and UI elements
```

## Future Enhancements

Potential features to add:
- Special moves and combos
- Round counter (best of 3)
- Character selection screen
- Different characters with unique movesets
- Sound effects and music
- Particle effects for hits
- Stage variations
- AI opponent for single-player mode
- Online multiplayer

## Credits

- **Character Sprites**: FreeKnight v1 asset pack
- **Game Engine**: Bevy Engine
- **Inspired by**: Classic fighting games like Street Fighter, Mortal Kombat

---
