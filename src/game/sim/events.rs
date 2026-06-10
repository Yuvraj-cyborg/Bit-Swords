//! Sim -> view event bridge.
//!
//! Sim systems push [`SimEvent`]s into the [`SimEventQueue`] resource (a plain
//! `Vec`, NOT rollback-registered — duplicate cosmetic events during rollback
//! re-simulation are acceptable). A bridge system early in `Update` drains the
//! queue into Bevy `Events<SimEvent>` so any number of view/audio consumers
//! can read them with independent `EventReader`s.

use bevy::prelude::*;

#[derive(Event, Debug, Clone, Copy)]
pub enum SimEvent {
    Hit {
        player: usize,
        damage: i32,
        pos: Vec2,
    },
    Block {
        player: usize,
        pos: Vec2,
    },
    Jump {
        player: usize,
    },
    Land {
        player: usize,
    },
    Dash {
        player: usize,
    },
    Roll {
        player: usize,
    },
    Slide {
        player: usize,
    },
    Ko {
        player: usize,
    },
    RoundStart {
        round: u32,
    },
    Fight,
    MatchOver {
        winner: usize,
    },
    MenuMove,
    MenuSelect,
}

/// Per-tick scratch queue the sim systems push into.
#[derive(Resource, Debug, Default)]
pub struct SimEventQueue(pub Vec<SimEvent>);

/// Drains the sim queue into `Events<SimEvent>`; runs early in `Update`.
pub fn bridge_sim_events(mut queue: ResMut<SimEventQueue>, mut writer: EventWriter<SimEvent>) {
    for event in queue.0.drain(..) {
        writer.write(event);
    }
}

/// Debug-level trace of every sim event (also keeps event payloads "read"
/// until the fx/audio stages land their consumers).
pub fn debug_log_sim_events(mut reader: EventReader<SimEvent>) {
    for event in reader.read() {
        debug!("sim event: {event:?}");
    }
}
