use bevy::prelude::*;

use crate::game::game::GamePlugin;
pub mod game;

fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: String::from("Shadow vs Simone - Fighting Game"),
                        resolution: (1280.0, 720.0).into(),
                        ..Default::default()
                    }),
                    ..default()
                })
                .set(ImagePlugin::default_nearest()),
        )
        .insert_resource(ClearColor(Color::srgb(0.15, 0.15, 0.2)))
        .add_plugins(GamePlugin)
        .run();
}
