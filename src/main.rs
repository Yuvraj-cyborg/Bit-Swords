use bevy::prelude::*;

use crate::game::GamePlugin;
pub mod game;

fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: String::from("Bit Swords"),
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
