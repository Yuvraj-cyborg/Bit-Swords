//! Dynamic camera: midpoint targeting, fit-to-fighters zoom, exponential
//! smoothing and event-driven screen shake. The parallax stage layers read
//! the smoothed camera state from here (see `view::stage`).
//!
//! Pure derived view — reads sim state (fighter transforms) and `SimEvent`s,
//! never feeds anything back into the simulation.

use bevy::prelude::*;

use crate::game::core::consts::{ARENA_LEFT, ARENA_RIGHT, GROUND_Y};
use crate::game::sim::events::SimEvent;
use crate::game::sim::fighter::{Fighter, MOVE_FINISHER};

/// Reference view size (window resolution; ortho scale 1.0 shows exactly this).
const VIEW_W: f32 = 1280.0;
const VIEW_H: f32 = 720.0;

/// Horizontal margin kept around the fighters when fitting the zoom.
const MARGIN_X: f32 = 280.0;
/// Vertical fit margin (smaller: the arena is much wider than it is tall —
/// 280px on both vertical sides would lock the zoom-in floor above 0.55).
const MARGIN_Y: f32 = 200.0;
const SCALE_MIN: f32 = 0.55;
const SCALE_MAX: f32 = 1.0;

/// Exponential smoothing rate: `alpha = 1 - exp(-8 * dt)`.
const SMOOTH_RATE: f32 = 8.0;

/// Shake amplitudes (world px) and per-second exponential decay rate.
const SHAKE_HIT: f32 = 6.0;
const SHAKE_HEAVY: f32 = 14.0;
const SHAKE_DECAY: f32 = 9.0;

/// Camera rest height during a fight. The knight's visual body spans roughly
/// `[-200, +46]` world units while standing (feet anchored at `GROUND_Y -
/// 100`, see `animation::FIGHTER_ANCHOR`), so the camera sits below 0 to
/// frame the fighters with floor under their feet and headroom for jumps.
pub(crate) const CAM_BASE_Y: f32 = -60.0;
/// Camera vertical travel above the rest height (rise with airborne fighters).
const CAM_Y_MAX: f32 = 80.0;
/// Fraction of the fighters' height above ground that the camera follows.
const CAM_Y_FOLLOW: f32 = 0.35;

#[derive(Component)]
pub struct MainCamera;

/// Disjoint query aliases (camera / fighters never overlap).
type CameraQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Transform, &'static mut Projection),
    (With<MainCamera>, Without<Fighter>),
>;
type FighterTransforms<'w, 's> =
    Query<'w, 's, &'static Transform, (With<Fighter>, Without<MainCamera>)>;

/// Smoothed camera state. The smoothed position/scale live here — the shake
/// offset is applied only when writing the camera `Transform`, so it can
/// never feed back into the smoothing.
#[derive(Resource)]
pub struct CamState {
    pos: Vec2,
    scale: f32,
    shake_amp: f32,
    frame: u32,
}

impl Default for CamState {
    fn default() -> Self {
        Self {
            pos: Vec2::ZERO,
            scale: 1.0,
            shake_amp: 0.0,
            frame: 0,
        }
    }
}

impl CamState {
    /// Smoothed camera position (no shake) — the parallax anchor.
    pub fn smoothed_pos(&self) -> Vec2 {
        self.pos
    }
}

/// Cheap integer hash (Wang-style) used for the shake direction and all
/// view-side "random" variation. No `rand`: the view stays dependency-free
/// and the variation is deterministic per counter value.
pub(crate) fn frame_hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

pub fn setup_camera(mut commands: Commands) {
    commands.spawn((Camera2d, MainCamera));
}

/// Per-frame camera update: shake intake/decay, target computation, exp
/// smoothing, then transform/projection write-out.
pub fn update_camera(
    time: Res<Time>,
    mut events: EventReader<SimEvent>,
    mut cam: ResMut<CamState>,
    fighters: FighterTransforms,
    mut camera: CameraQuery,
) {
    let dt = time.delta_secs();

    // Shake intake from sim events. Finishers are recognised by damage.
    for event in events.read() {
        let amp = match event {
            SimEvent::Hit { damage, .. } if *damage >= MOVE_FINISHER.damage => SHAKE_HEAVY,
            SimEvent::Hit { .. } => SHAKE_HIT,
            SimEvent::Ko { .. } => SHAKE_HEAVY,
            _ => continue,
        };
        cam.shake_amp = cam.shake_amp.max(amp);
    }

    // Target: fighters' midpoint clamped to the arena; zoom fits both
    // fighters plus the margins, clamped to [SCALE_MIN, SCALE_MAX].
    let mut min = Vec2::MAX;
    let mut max = Vec2::MIN;
    let mut count = 0u32;
    for t in &fighters {
        let p = t.translation.truncate();
        min = min.min(p);
        max = max.max(p);
        count += 1;
    }
    let (target_pos, target_scale) = if count == 0 {
        (Vec2::ZERO, 1.0)
    } else {
        let mid = (min + max) * 0.5;
        let span = max - min;
        let tx = mid.x.clamp(ARENA_LEFT, ARENA_RIGHT);
        let ty = CAM_BASE_Y + ((mid.y - GROUND_Y) * CAM_Y_FOLLOW).clamp(0.0, CAM_Y_MAX);
        let scale_x = (span.x + 2.0 * MARGIN_X) / VIEW_W;
        let scale_y = (span.y + 2.0 * MARGIN_Y) / VIEW_H;
        (
            Vec2::new(tx, ty),
            scale_x.max(scale_y).clamp(SCALE_MIN, SCALE_MAX),
        )
    };

    // Exponential smoothing (frame-rate independent).
    let alpha = 1.0 - (-SMOOTH_RATE * dt).exp();
    let pos_step = (target_pos - cam.pos) * alpha;
    cam.pos += pos_step;
    let scale_step = (target_scale - cam.scale) * alpha;
    cam.scale += scale_step;

    // Shake: exponential decay, direction from a frame-counter hash. Applied
    // as a post-smoothing offset only.
    cam.frame = cam.frame.wrapping_add(1);
    cam.shake_amp *= (-SHAKE_DECAY * dt).exp();
    if cam.shake_amp < 0.05 {
        cam.shake_amp = 0.0;
    }
    let shake = if cam.shake_amp > 0.0 {
        let angle = frame_hash(cam.frame) as f32 / u32::MAX as f32 * std::f32::consts::TAU;
        Vec2::from_angle(angle) * cam.shake_amp
    } else {
        Vec2::ZERO
    };

    if let Ok((mut transform, mut projection)) = camera.single_mut() {
        transform.translation.x = cam.pos.x + shake.x;
        transform.translation.y = cam.pos.y + shake.y;
        if let Projection::Orthographic(ortho) = projection.as_mut() {
            ortho.scale = cam.scale;
        }
    }
}

/// Back to the neutral menu framing when leaving a match.
pub fn reset_camera(mut cam: ResMut<CamState>, mut camera: CameraQuery) {
    *cam = CamState::default();
    if let Ok((mut transform, mut projection)) = camera.single_mut() {
        transform.translation.x = 0.0;
        transform.translation.y = 0.0;
        if let Projection::Orthographic(ortho) = projection.as_mut() {
            ortho.scale = 1.0;
        }
    }
}
