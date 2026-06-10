//! Audio playback: SFX from [`SimEvent`]s, music per [`AppState`].
//!
//! All handles are loaded once at startup into [`AudioAssets`]. SFX entities
//! are fire-and-forget (`PlaybackSettings::DESPAWN`); at most one instance of
//! the same SFX spawns per `Update` frame. Music is a single looping entity
//! tagged with [`MusicTrack`], swapped on state transitions and ducked while
//! the local game is paused.

use bevy::audio::Volume;
use bevy::prelude::*;

use crate::game::core::{AppState, Paused};
use crate::game::sim::events::{self, SimEvent};
use crate::game::sim::fighter::{Fighter, FighterState, MOVE_FINISHER};

const SFX_VOLUME: f32 = 0.9;
const MUSIC_VOLUME: f32 = 0.4;
const MUSIC_PAUSED_VOLUME: f32 = 0.12;

pub struct GameAudioPlugin;

impl Plugin for GameAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SfxState>()
            .add_systems(Startup, load_audio)
            .add_systems(Update, play_sfx.after(events::bridge_sim_events))
            .add_systems(Update, duck_music_on_pause)
            .add_systems(OnEnter(AppState::MainMenu), play_menu_music)
            .add_systems(OnEnter(AppState::Connecting), play_menu_music)
            .add_systems(OnEnter(AppState::InGame), play_battle_music);
    }
}

// ---------------------------------------------------------------------------
// Assets
// ---------------------------------------------------------------------------

/// Every short SFX, indexable into [`AudioAssets::sfx`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sfx {
    Whoosh1,
    Whoosh2,
    Hit1,
    Hit2,
    HitHeavy,
    Block,
    Jump,
    Land,
    Roll,
    Dash,
    Ko,
    RoundStart,
    Fight,
    Victory,
    MenuMove,
    MenuSelect,
}

const SFX_COUNT: usize = 16;

impl Sfx {
    const ALL: [(Sfx, &'static str); SFX_COUNT] = [
        (Sfx::Whoosh1, "audio/whoosh1.wav"),
        (Sfx::Whoosh2, "audio/whoosh2.wav"),
        (Sfx::Hit1, "audio/hit1.wav"),
        (Sfx::Hit2, "audio/hit2.wav"),
        (Sfx::HitHeavy, "audio/hit_heavy.wav"),
        (Sfx::Block, "audio/block.wav"),
        (Sfx::Jump, "audio/jump.wav"),
        (Sfx::Land, "audio/land.wav"),
        (Sfx::Roll, "audio/roll.wav"),
        (Sfx::Dash, "audio/dash.wav"),
        (Sfx::Ko, "audio/ko.wav"),
        (Sfx::RoundStart, "audio/round_start.wav"),
        (Sfx::Fight, "audio/fight.wav"),
        (Sfx::Victory, "audio/victory.wav"),
        (Sfx::MenuMove, "audio/menu_move.wav"),
        (Sfx::MenuSelect, "audio/menu_select.wav"),
    ];

    fn index(self) -> usize {
        self as usize
    }
}

/// Strong handles for every SFX + both music loops, loaded once at startup.
#[derive(Resource)]
struct AudioAssets {
    sfx: [Handle<AudioSource>; SFX_COUNT],
    music_menu: Handle<AudioSource>,
    music_battle: Handle<AudioSource>,
}

fn load_audio(mut commands: Commands, asset_server: Res<AssetServer>) {
    let mut sfx: [Handle<AudioSource>; SFX_COUNT] = Default::default();
    for (id, path) in Sfx::ALL {
        sfx[id.index()] = asset_server.load(path);
    }
    commands.insert_resource(AudioAssets {
        sfx,
        music_menu: asset_server.load("audio/music_menu.wav"),
        music_battle: asset_server.load("audio/music_battle.wav"),
    });
}

// ---------------------------------------------------------------------------
// SFX
// ---------------------------------------------------------------------------

/// Cross-frame SFX bookkeeping: hit/whoosh alternation and the previous
/// fighter states used to detect attack startup (purely cosmetic — never read
/// by the sim).
#[derive(Resource, Default)]
struct SfxState {
    hit_flip: bool,
    whoosh_flip: bool,
    prev_fighter_state: [Option<FighterState>; 2],
}

fn is_attacking(state: FighterState) -> bool {
    matches!(
        state,
        FighterState::Attack(_) | FighterState::CrouchAttack | FighterState::AirAttack
    )
}

/// Maps drained [`SimEvent`]s (plus attack-startup transitions observed on the
/// fighters) to SFX spawns, de-duplicated to one instance per sound per frame.
fn play_sfx(
    mut commands: Commands,
    assets: Option<Res<AudioAssets>>,
    mut state: ResMut<SfxState>,
    mut reader: EventReader<SimEvent>,
    fighters: Query<&Fighter>,
) {
    let Some(assets) = assets else {
        return;
    };

    let mut queued = [false; SFX_COUNT];

    for event in reader.read() {
        let sfx = match event {
            SimEvent::Hit { damage, .. } => {
                if *damage >= MOVE_FINISHER.damage {
                    Sfx::HitHeavy
                } else {
                    state.hit_flip = !state.hit_flip;
                    if state.hit_flip { Sfx::Hit1 } else { Sfx::Hit2 }
                }
            }
            SimEvent::Block { .. } => Sfx::Block,
            SimEvent::Jump { .. } => Sfx::Jump,
            SimEvent::Land { .. } => Sfx::Land,
            SimEvent::Roll { .. } => Sfx::Roll,
            // No dedicated slide asset; the dash burst reads correctly.
            SimEvent::Dash { .. } | SimEvent::Slide { .. } => Sfx::Dash,
            SimEvent::Ko { .. } => Sfx::Ko,
            SimEvent::RoundStart { .. } => Sfx::RoundStart,
            SimEvent::Fight => Sfx::Fight,
            SimEvent::MatchOver { .. } => Sfx::Victory,
            SimEvent::MenuMove => Sfx::MenuMove,
            SimEvent::MenuSelect => Sfx::MenuSelect,
        };
        queued[sfx.index()] = true;
    }

    // Attack startup -> whoosh. There is no SimEvent for swing startup, so we
    // observe state transitions into an attacking state (each combo stage is a
    // distinct state, so chained swings each whoosh).
    let mut cur: [Option<FighterState>; 2] = [None, None];
    for fighter in &fighters {
        if let Some(slot) = cur.get_mut(fighter.player) {
            *slot = Some(fighter.state);
        }
    }
    for (player, now) in cur.iter().enumerate() {
        if let Some(now) = *now
            && is_attacking(now)
            && state.prev_fighter_state[player] != Some(now)
        {
            state.whoosh_flip = !state.whoosh_flip;
            let whoosh = if state.whoosh_flip {
                Sfx::Whoosh1
            } else {
                Sfx::Whoosh2
            };
            queued[whoosh.index()] = true;
        }
    }
    state.prev_fighter_state = cur;

    for (id, _) in Sfx::ALL {
        if queued[id.index()] {
            commands.spawn((
                AudioPlayer(assets.sfx[id.index()].clone()),
                PlaybackSettings::DESPAWN.with_volume(Volume::Linear(SFX_VOLUME)),
            ));
        }
    }
}

// ---------------------------------------------------------------------------
// Music
// ---------------------------------------------------------------------------

/// Marker + identity of the single looping music entity.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum MusicTrack {
    Menu,
    Battle,
}

fn play_menu_music(
    commands: Commands,
    assets: Option<Res<AudioAssets>>,
    playing: Query<(Entity, &MusicTrack)>,
) {
    swap_music(commands, assets, playing, MusicTrack::Menu);
}

fn play_battle_music(
    commands: Commands,
    assets: Option<Res<AudioAssets>>,
    playing: Query<(Entity, &MusicTrack)>,
) {
    swap_music(commands, assets, playing, MusicTrack::Battle);
}

/// Ensures exactly one looping music entity for `desired`. A no-op when the
/// right track is already playing (e.g. MainMenu <-> Connecting both use the
/// menu loop, which keeps playing uninterrupted).
fn swap_music(
    mut commands: Commands,
    assets: Option<Res<AudioAssets>>,
    playing: Query<(Entity, &MusicTrack)>,
    desired: MusicTrack,
) {
    let Some(assets) = assets else {
        return;
    };
    let mut already_playing = false;
    for (entity, track) in &playing {
        if *track == desired && !already_playing {
            already_playing = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    if already_playing {
        return;
    }
    let source = match desired {
        MusicTrack::Menu => assets.music_menu.clone(),
        MusicTrack::Battle => assets.music_battle.clone(),
    };
    commands.spawn((
        AudioPlayer(source),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(MUSIC_VOLUME)),
        desired,
    ));
}

/// Ducks the music while the local game is paused, restores it on resume.
fn duck_music_on_pause(paused: Res<Paused>, mut music: Query<&mut AudioSink, With<MusicTrack>>) {
    if !paused.is_changed() {
        return;
    }
    let volume = if paused.0 {
        MUSIC_PAUSED_VOLUME
    } else {
        MUSIC_VOLUME
    };
    for mut sink in &mut music {
        sink.set_volume(Volume::Linear(volume));
    }
}
