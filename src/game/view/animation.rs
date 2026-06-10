//! Derived-view animation: maps `(FighterState, state_frame)` to a sprite
//! sheet, atlas index, flip and tint. No animator state exists to roll back —
//! the sim's integer counters fully determine what is drawn.
//!
//! Every sheet gets its own `TextureAtlasLayout` built from the measured
//! frame counts (the old shared 10-column layout was a bug).

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::game::sim::fighter::{AttackStage, Fighter, FighterState};

/// The knight's feet (lowest opaque pixels — texture row 80 of 80, verified
/// against `_Idle.png`) anchored 100 world units below the fighter transform,
/// i.e. exactly the sim hurtbox bottom (`GROUND_Y - HURT_STAND_H / 2`). With
/// the default centered anchor the visual feet would float 240 units below
/// the transform, far outside the camera framing and the hurtbox.
/// 100 / (80 px * 6x scale) - 0.5 = -0.2917 in normalized sprite coords.
pub const FIGHTER_ANCHOR: Anchor = Anchor::Custom(Vec2::new(0.0, 100.0 / 480.0 - 0.5));

/// Distinct sprite sheets used by the fighters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetId {
    Idle,
    Run,
    Jump,
    Fall,
    Attack,
    Attack2,
    AttackCombo,
    CrouchAttack,
    Crouch,
    Slide,
    Dash,
    Roll,
    Hit,
    Death,
}

const SHEET_COUNT: usize = 14;

/// (sheet, file name, measured frame count).
const SHEETS: [(SheetId, &str, u32); SHEET_COUNT] = [
    (SheetId::Idle, "_Idle.png", 10),
    (SheetId::Run, "_Run.png", 10),
    (SheetId::Jump, "_Jump.png", 3),
    (SheetId::Fall, "_Fall.png", 3),
    (SheetId::Attack, "_Attack.png", 4),
    (SheetId::Attack2, "_Attack2.png", 6),
    (SheetId::AttackCombo, "_AttackCombo2hit.png", 10),
    (SheetId::CrouchAttack, "_CrouchAttack.png", 4),
    (SheetId::Crouch, "_Crouch.png", 1),
    (SheetId::Slide, "_Slide.png", 2),
    (SheetId::Dash, "_Dash.png", 2),
    (SheetId::Roll, "_Roll.png", 12),
    (SheetId::Hit, "_Hit.png", 1),
    (SheetId::Death, "_DeathNoMovement.png", 10),
];

const fn sheet_index(id: SheetId) -> usize {
    id as usize
}

/// Preloaded images (both palettes) + per-sheet atlas layouts.
#[derive(Resource)]
pub struct FighterSheets {
    images: [[Handle<Image>; SHEET_COUNT]; 2],
    layouts: [Handle<TextureAtlasLayout>; SHEET_COUNT],
}

impl FighterSheets {
    pub fn get(
        &self,
        player: usize,
        sheet: SheetId,
    ) -> (Handle<Image>, Handle<TextureAtlasLayout>) {
        let i = sheet_index(sheet);
        (self.images[player][i].clone(), self.layouts[i].clone())
    }
}

/// Builds one `TextureAtlasLayout` per sheet and preloads all sheets for both
/// Colour1/Colour2 at startup.
pub fn load_fighter_sheets(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
    let layout_handles: [Handle<TextureAtlasLayout>; SHEET_COUNT] = std::array::from_fn(|i| {
        let (_, _, frames) = SHEETS[i];
        layouts.add(TextureAtlasLayout::from_grid(
            UVec2::new(120, 80),
            frames,
            1,
            None,
            None,
        ))
    });
    let images: [[Handle<Image>; SHEET_COUNT]; 2] = std::array::from_fn(|player| {
        let colour = if player == 0 { "Colour1" } else { "Colour2" };
        std::array::from_fn(|i| {
            let (id, mut file, _) = SHEETS[i];
            // The finisher sheet is named differently in the two palettes.
            if id == SheetId::AttackCombo && player == 1 {
                file = "_AttackCombo.png";
            }
            assets.load(format!(
                "FreeKnight_v1/{colour}/Outline/120x80_PNGSheets/{file}"
            ))
        })
    });
    commands.insert_resource(FighterSheets {
        images,
        layouts: layout_handles,
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AnimMode {
    Loop,
    /// Clamp at `max_index` (defaults to last frame).
    Clamp,
    /// Single-frame hold.
    Hold,
}

struct AnimSpec {
    sheet: SheetId,
    frames: u32,
    ticks_per_frame: u32,
    mode: AnimMode,
    /// Override for the clamp index (Knockdown holds the lying pose).
    max_index: Option<u32>,
    tint: Color,
}

const WHITE: Color = Color::WHITE;
const BLOCK_TINT: Color = Color::srgb(0.75, 1.0, 1.0);
const BLOCKSTUN_TINT: Color = Color::srgb(0.5, 0.95, 1.0);
const HITSTUN_TINT: Color = Color::srgb(1.0, 0.55, 0.5);
/// Over-bright multiplier: sprite tints multiply the texture, so a plain
/// white is a no-op — components > 1.0 blow the sprite out to a white flash.
const FLASH_WHITE: Color = Color::srgb(4.0, 4.0, 4.0);
const KNOCKDOWN_PULSE: Color = Color::srgb(1.0, 0.35, 0.35);

/// The animation-mapping table from the design doc.
fn anim_for(state: FighterState, state_frame: u32) -> AnimSpec {
    let spec = |sheet, frames, tpf, mode| AnimSpec {
        sheet,
        frames,
        ticks_per_frame: tpf,
        mode,
        max_index: None,
        tint: WHITE,
    };
    match state {
        FighterState::Idle => spec(SheetId::Idle, 10, 6, AnimMode::Loop),
        FighterState::Run => spec(SheetId::Run, 10, 5, AnimMode::Loop),
        FighterState::Jump => spec(SheetId::Jump, 3, 5, AnimMode::Clamp),
        FighterState::Fall => spec(SheetId::Fall, 3, 5, AnimMode::Clamp),
        FighterState::Attack(AttackStage::Light) => spec(SheetId::Attack, 4, 5, AnimMode::Clamp),
        FighterState::Attack(AttackStage::Combo2) => spec(SheetId::Attack2, 6, 4, AnimMode::Clamp),
        FighterState::Attack(AttackStage::Finisher) => {
            spec(SheetId::AttackCombo, 10, 4, AnimMode::Clamp)
        }
        FighterState::CrouchAttack => spec(SheetId::CrouchAttack, 4, 5, AnimMode::Clamp),
        FighterState::AirAttack => spec(SheetId::Attack, 4, 5, AnimMode::Clamp),
        FighterState::Crouch => spec(SheetId::Crouch, 1, 1, AnimMode::Hold),
        FighterState::Slide => spec(SheetId::Slide, 2, 6, AnimMode::Clamp),
        FighterState::Dash => spec(SheetId::Dash, 2, 6, AnimMode::Clamp),
        FighterState::Roll => spec(SheetId::Roll, 12, 3, AnimMode::Clamp),
        FighterState::Block => AnimSpec {
            tint: BLOCK_TINT,
            ..spec(SheetId::Hit, 1, 1, AnimMode::Hold)
        },
        FighterState::BlockStun => AnimSpec {
            tint: BLOCKSTUN_TINT,
            ..spec(SheetId::Hit, 1, 1, AnimMode::Hold)
        },
        FighterState::HitStun => AnimSpec {
            // White damage flash for the first 4 ticks, then a red hurt tint.
            tint: if state_frame < 4 {
                FLASH_WHITE
            } else {
                HITSTUN_TINT
            },
            ..spec(SheetId::Hit, 1, 1, AnimMode::Hold)
        },
        FighterState::Knockdown => AnimSpec {
            // Clamp at the lying-down pose; pulse red while down.
            max_index: Some(7),
            tint: if (state_frame / 3).is_multiple_of(2) {
                KNOCKDOWN_PULSE
            } else {
                WHITE
            },
            ..spec(SheetId::Death, 10, 3, AnimMode::Clamp)
        },
        FighterState::Dead => spec(SheetId::Death, 10, 6, AnimMode::Clamp),
    }
}

/// Applies the mapping to every fighter sprite. Runs in `Update`; purely a
/// derived view of sim state.
pub fn animate_fighters(sheets: Res<FighterSheets>, mut q: Query<(&Fighter, &mut Sprite)>) {
    for (f, mut sprite) in q.iter_mut() {
        let spec = anim_for(f.state, f.state_frame);
        let raw = f.state_frame / spec.ticks_per_frame.max(1);
        let index = match spec.mode {
            AnimMode::Loop => raw % spec.frames,
            AnimMode::Clamp => raw.min(spec.max_index.unwrap_or(spec.frames - 1)),
            AnimMode::Hold => 0,
        } as usize;

        let (image, layout) = sheets.get(f.player, spec.sheet);
        if sprite.image != image {
            sprite.image = image;
        }
        match sprite.texture_atlas.as_mut() {
            Some(atlas) => {
                atlas.layout = layout;
                atlas.index = index;
            }
            None => {
                sprite.texture_atlas = Some(TextureAtlas { layout, index });
            }
        }
        sprite.flip_x = !f.facing_right;
        sprite.color = spec.tint;
        sprite.anchor = FIGHTER_ANCHOR;
    }
}
