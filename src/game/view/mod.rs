//! Render-side view of the sim: dynamic camera, four-layer parallax stages,
//! sprite animation, retro sheet FX, damage numbers and slow-mo. Everything
//! here is a derived view — it reads sim state and `SimEvent`s and never
//! feeds anything back into the simulation.

pub mod animation;
pub mod camera;
pub mod fx;
pub mod stage;

use bevy::prelude::*;

use crate::game::core::AppState;
use crate::game::sim::events::bridge_sim_events;

pub struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<camera::CamState>()
            .init_resource::<stage::StageCounter>()
            .init_resource::<fx::FxCounter>()
            .init_resource::<fx::FxSheets>()
            .init_resource::<fx::SwingTracker>()
            .init_resource::<fx::LastHealth>()
            .init_resource::<fx::SlowMo>()
            .add_systems(
                Startup,
                (
                    camera::setup_camera,
                    stage::setup_stage_layers,
                    animation::load_fighter_sheets,
                ),
            )
            .add_systems(OnEnter(AppState::InGame), stage::select_stage)
            .add_systems(
                Update,
                (
                    animation::animate_fighters.run_if(in_state(AppState::InGame)),
                    camera::update_camera.after(bridge_sim_events),
                    stage::position_stage_layers.after(camera::update_camera),
                    // Spawners first (same-frame events), then health tracking
                    // for chip deltas, then integration/fading so freshly
                    // spawned FX are positioned before their first draw.
                    (
                        fx::spawn_slash_fx,
                        fx::spawn_event_fx,
                        fx::track_health,
                        fx::update_particles,
                        fx::update_damage_numbers,
                        fx::update_screen_flash,
                    )
                        .chain()
                        .after(bridge_sim_events)
                        .run_if(in_state(AppState::InGame)),
                    // Unconditional: slow-mo restoration must survive state
                    // changes (see fx::apply_slow_mo for the full guarantees).
                    fx::apply_slow_mo.after(bridge_sim_events),
                ),
            )
            .add_systems(
                OnExit(AppState::InGame),
                (camera::reset_camera, fx::cleanup_fx),
            );
        // Dev tool: BSW_SHOT=1 saves /tmp/bsw_shot_N.png every 120 render
        // frames for visual review of UI/stage/FX integration.
        if std::env::var_os("BSW_SHOT").is_some() {
            app.init_resource::<devshot::ShotState>()
                .add_systems(Update, devshot::take_periodic);
        }
    }
}

/// Env-gated periodic screenshots (`BSW_SHOT=1`), written to
/// `/tmp/bsw_shot_N.png` every 120 render frames (override the cadence with
/// `BSW_SHOT_EVERY=<frames>`). A value > 1 (e.g. `BSW_SHOT=16`) additionally
/// quits the app after that many shots, so unattended capture runs terminate
/// on their own.
mod devshot {
    use bevy::prelude::*;
    use bevy::render::view::screenshot::{Screenshot, save_to_disk};

    #[derive(Resource, Default)]
    pub struct ShotState {
        frames: u64,
        shots: u32,
    }

    fn env_u64(name: &str) -> Option<u64> {
        std::env::var(name).ok().and_then(|v| v.parse().ok())
    }

    pub fn take_periodic(
        mut commands: Commands,
        mut state: ResMut<ShotState>,
        mut app_exit: EventWriter<AppExit>,
    ) {
        let every = env_u64("BSW_SHOT_EVERY").unwrap_or(120).max(1);
        state.frames += 1;
        if !state.frames.is_multiple_of(every) {
            return;
        }
        let path = format!("/tmp/bsw_shot_{}.png", state.shots);
        state.shots += 1;
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));

        let max_shots = env_u64("BSW_SHOT").unwrap_or(0) as u32;
        if max_shots > 1 && state.shots > max_shots {
            app_exit.write(AppExit::Success);
        }
    }
}
