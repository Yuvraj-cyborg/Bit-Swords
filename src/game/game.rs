use bevy::prelude::*;

use crate::game::{
    animation::animation::AtlasAnimationPlugin,
    fighter::fighter::FighterPlugin,
    combat::combat::CombatPlugin,
    ui::ui::UIPlugin,
};

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, States)]
pub enum GameState {
    #[default]
    Fighting,
    RoundEnd,
}

pub struct GamePlugin;
impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app
            .init_state::<GameState>()
            .add_plugins((
                AtlasAnimationPlugin,
                FighterPlugin,
                CombatPlugin,
                UIPlugin,
            ))
            .add_systems(Startup, setup_arena);
    }
}

fn setup_arena(mut commands: Commands, asset_server: Res<AssetServer>) {
    info!("Setting up arena...");
    
    // Spawn camera
    commands.spawn((
        Camera2d,
        Transform::from_translation(Vec3::new(0., 0., 0.)),
    ));
    
    info!("Camera spawned");
    
    // Spawn background - fit exactly to window size (1280x720)
    commands.spawn((
        Sprite {
            image: asset_server.load("background5.png"),
            custom_size: Some(Vec2::new(1280.0, 720.0)), // Fit to window
            ..default()
        },
        Transform::from_translation(Vec3::new(0., 0., -10.0)),
    ));
    
    info!("Background spawned");
    
    // Add arena bounds (invisible walls) - adjusted to match the land in background
    commands.spawn(ArenaBounds {
        left: -600.0,
        right: 600.0,
        ground: -100.0, // Ground level for fighters
    });
    
    info!("Arena setup complete");
}

#[derive(Component)]
pub struct ArenaBounds {
    pub left: f32,
    pub right: f32,
    pub ground: f32,
}
