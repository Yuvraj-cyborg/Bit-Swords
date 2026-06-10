//! Four-layer parallax stages (sky / far / mid / ground), alternated per
//! match. Replaces the old single stretched background.
//!
//! Each layer is a 480x270 texture drawn at 4x (1920x1080 world units) and
//! repositioned every frame relative to the smoothed camera:
//! `x = cam.x * factor` — the sky (factor 1.0) moves with the camera so it
//! appears fixed on screen, the ground (factor 0.0) is world-locked. Vertical
//! parallax is half as strong and measured from the camera's rest height so
//! the layers sit exactly as authored during normal ground-level fighting.

use bevy::prelude::*;

use crate::game::view::camera::{CAM_BASE_Y, CamState};

/// Stage folders under `assets/stages/`, used round-robin per match.
const STAGES: [&str; 2] = ["dusk_citadel", "moonlit_ruins"];

/// 480x270 textures at 4x => 1920x1080 world units per layer.
const LAYER_SCALE: f32 = 4.0;

/// World y of every layer's center at camera rest. The floor's top surface is
/// exactly texture row 200 (of 270), and the fighters' visual feet line is
/// `GROUND_Y - 100 = -200` (see `animation::FIGHTER_ANCHOR`), so:
/// `center = feet_y + (200 - 135) * LAYER_SCALE = -200 + 260 = 60`.
const LAYER_BASE_Y: f32 = 60.0;

/// (file, horizontal parallax factor, z). Fighters render at z = 1.
const LAYERS: [(&str, f32, f32); 4] = [
    ("sky.png", 1.0, -40.0),
    ("far.png", 0.7, -30.0),
    ("mid.png", 0.4, -20.0),
    ("ground.png", 0.0, -10.0),
];

#[derive(Component)]
pub struct StageLayer {
    factor: f32,
    file: &'static str,
}

/// Matches started so far; selects the stage for the next match. Local
/// cosmetic state — deliberately outside any rollback registration.
#[derive(Resource, Default)]
pub struct StageCounter(pub usize);

pub fn setup_stage_layers(mut commands: Commands, assets: Res<AssetServer>) {
    for (file, factor, z) in LAYERS {
        commands.spawn((
            StageLayer { factor, file },
            Sprite::from_image(assets.load(format!("stages/{}/{file}", STAGES[0]))),
            Transform::from_translation(Vec3::new(0.0, LAYER_BASE_Y, z))
                .with_scale(Vec3::splat(LAYER_SCALE)),
        ));
    }
}

/// `OnEnter(InGame)`: rotate to the next stage and reskin all four layers.
pub fn select_stage(
    assets: Res<AssetServer>,
    mut counter: ResMut<StageCounter>,
    mut layers: Query<(&StageLayer, &mut Sprite)>,
) {
    let stage = STAGES[counter.0 % STAGES.len()];
    counter.0 += 1;
    for (layer, mut sprite) in &mut layers {
        sprite.image = assets.load(format!("stages/{stage}/{}", layer.file));
    }
}

/// Per-frame parallax positioning (runs right after the camera update, off
/// the smoothed camera position so screen shake never rattles the stage).
pub fn position_stage_layers(cam: Res<CamState>, mut layers: Query<(&StageLayer, &mut Transform)>) {
    let pos = cam.smoothed_pos();
    for (layer, mut transform) in &mut layers {
        transform.translation.x = pos.x * layer.factor;
        transform.translation.y = LAYER_BASE_Y + (pos.y - CAM_BASE_Y) * layer.factor * 0.5;
    }
}
