pub mod ai;
pub mod audio;
pub mod core;
pub mod sim;
pub mod ui;
pub mod view;

use bevy::prelude::*;

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            core::CorePlugin,
            sim::SimPlugin,
            ai::AiPlugin,
            view::ViewPlugin,
            ui::UiPlugin,
            audio::GameAudioPlugin,
        ));
    }
}
