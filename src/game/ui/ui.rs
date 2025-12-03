use crate::game::{
    fighter::fighter::{Fighter, PlayerID},
    game::GameState,
};
use bevy::prelude::*;

pub struct UIPlugin;

impl Plugin for UIPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::Fighting), setup_ui)
            .add_systems(
                Update,
                (update_health_bars, update_health_text).run_if(in_state(GameState::Fighting)),
            )
            .add_systems(OnEnter(GameState::RoundEnd), show_winner)
            .add_systems(Update, handle_restart.run_if(in_state(GameState::RoundEnd)));
    }
}

#[derive(Component)]
struct HealthBar {
    #[allow(dead_code)]
    player_id: PlayerID,
}

#[derive(Component)]
struct HealthBarFill {
    player_id: PlayerID,
}

#[derive(Component)]
struct HealthText {
    player_id: PlayerID,
}

#[derive(Component)]
struct PlayerNameText {
    #[allow(dead_code)]
    player_id: PlayerID,
}

#[derive(Component)]
struct WinnerText;

// Colors matching the reference image style
const BANNER_GOLD: Color = Color::srgb(0.85, 0.65, 0.25);
const BANNER_DARK_GOLD: Color = Color::srgb(0.6, 0.45, 0.15);
const HEALTH_RED: Color = Color::srgb(0.75, 0.15, 0.15);
const HEALTH_BG: Color = Color::srgb(0.15, 0.1, 0.1);
const TEXT_GOLD: Color = Color::srgb(0.95, 0.85, 0.5);

fn setup_ui(mut commands: Commands) {
    // Root UI container
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::SpaceBetween,
                flex_direction: FlexDirection::Column,
                ..default()
            },
            BackgroundColor(Color::NONE),
        ))
        .with_children(|parent| {
            // Top bar container for both health bars
            parent
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(120.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Start,
                        padding: UiRect::new(
                            Val::Px(20.0),
                            Val::Px(20.0),
                            Val::Px(15.0),
                            Val::Px(0.0),
                        ),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                ))
                .with_children(|top_bar| {
                    // ========== PLAYER 1 HEALTH BANNER (LEFT) ==========
                    top_bar
                        .spawn((
                            Node {
                                width: Val::Px(450.0),
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Start,
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                        ))
                        .with_children(|banner| {
                            // Portrait frame
                            banner
                                .spawn((
                                    Node {
                                        width: Val::Px(70.0),
                                        height: Val::Px(70.0),
                                        border: UiRect::all(Val::Px(4.0)),
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgb(0.1, 0.08, 0.05)),
                                    BorderColor(BANNER_GOLD),
                                ))
                                .with_children(|portrait| {
                                    portrait
                                        .spawn((
                                            Node {
                                                width: Val::Px(58.0),
                                                height: Val::Px(58.0),
                                                justify_content: JustifyContent::Center,
                                                align_items: AlignItems::Center,
                                                ..default()
                                            },
                                            BackgroundColor(BANNER_DARK_GOLD),
                                        ))
                                        .with_children(|inner| {
                                            inner.spawn((
                                                Text::new("P1"),
                                                TextFont {
                                                    font_size: 24.0,
                                                    ..default()
                                                },
                                                TextColor(Color::WHITE),
                                            ));
                                        });
                                });

                            // Health section
                            banner
                                .spawn((
                                    Node {
                                        flex_direction: FlexDirection::Column,
                                        width: Val::Px(360.0),
                                        margin: UiRect::left(Val::Px(8.0)),
                                        ..default()
                                    },
                                    BackgroundColor(Color::NONE),
                                ))
                                .with_children(|health_section| {
                                    // Name banner
                                    health_section
                                        .spawn((
                                            Node {
                                                width: Val::Percent(100.0),
                                                height: Val::Px(28.0),
                                                justify_content: JustifyContent::FlexStart,
                                                align_items: AlignItems::Center,
                                                padding: UiRect::horizontal(Val::Px(10.0)),
                                                ..default()
                                            },
                                            BackgroundColor(BANNER_GOLD),
                                        ))
                                        .with_children(|name_bar| {
                                            name_bar.spawn((
                                                Text::new("SHADOW"),
                                                TextFont {
                                                    font_size: 18.0,
                                                    ..default()
                                                },
                                                TextColor(Color::srgb(0.15, 0.1, 0.05)),
                                                PlayerNameText {
                                                    player_id: PlayerID::Player1,
                                                },
                                            ));
                                        });

                                    // Health bar
                                    health_section
                                        .spawn((
                                            Node {
                                                width: Val::Percent(100.0),
                                                height: Val::Px(32.0),
                                                border: UiRect::all(Val::Px(3.0)),
                                                margin: UiRect::top(Val::Px(4.0)),
                                                overflow: Overflow::clip(),
                                                ..default()
                                            },
                                            BackgroundColor(HEALTH_BG),
                                            BorderColor(BANNER_DARK_GOLD),
                                            HealthBar {
                                                player_id: PlayerID::Player1,
                                            },
                                        ))
                                        .with_children(|health_bg| {
                                            health_bg.spawn((
                                                Node {
                                                    width: Val::Percent(100.0),
                                                    height: Val::Percent(100.0),
                                                    ..default()
                                                },
                                                BackgroundColor(HEALTH_RED),
                                                HealthBarFill {
                                                    player_id: PlayerID::Player1,
                                                },
                                            ));
                                        });

                                    // HP text
                                    health_section
                                        .spawn((
                                            Node {
                                                width: Val::Percent(100.0),
                                                justify_content: JustifyContent::FlexStart,
                                                margin: UiRect::top(Val::Px(2.0)),
                                                ..default()
                                            },
                                            BackgroundColor(Color::NONE),
                                        ))
                                        .with_children(|hp_row| {
                                            hp_row.spawn((
                                                Text::new("129 HP"),
                                                TextFont {
                                                    font_size: 16.0,
                                                    ..default()
                                                },
                                                TextColor(TEXT_GOLD),
                                                HealthText {
                                                    player_id: PlayerID::Player1,
                                                },
                                            ));
                                        });
                                });
                        });

                    // VS text in center
                    top_bar.spawn((
                        Text::new("VS"),
                        TextFont {
                            font_size: 36.0,
                            ..default()
                        },
                        TextColor(TEXT_GOLD),
                        Node {
                            margin: UiRect::new(
                                Val::Px(10.0),
                                Val::Px(10.0),
                                Val::Px(30.0),
                                Val::Px(0.0),
                            ),
                            ..default()
                        },
                    ));

                    // ========== PLAYER 2 HEALTH BANNER (RIGHT) ==========
                    top_bar
                        .spawn((
                            Node {
                                width: Val::Px(450.0),
                                flex_direction: FlexDirection::RowReverse,
                                align_items: AlignItems::Start,
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                        ))
                        .with_children(|banner| {
                            // Portrait frame
                            banner
                                .spawn((
                                    Node {
                                        width: Val::Px(70.0),
                                        height: Val::Px(70.0),
                                        border: UiRect::all(Val::Px(4.0)),
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgb(0.1, 0.08, 0.05)),
                                    BorderColor(BANNER_GOLD),
                                ))
                                .with_children(|portrait| {
                                    portrait
                                        .spawn((
                                            Node {
                                                width: Val::Px(58.0),
                                                height: Val::Px(58.0),
                                                justify_content: JustifyContent::Center,
                                                align_items: AlignItems::Center,
                                                ..default()
                                            },
                                            BackgroundColor(BANNER_DARK_GOLD),
                                        ))
                                        .with_children(|inner| {
                                            inner.spawn((
                                                Text::new("P2"),
                                                TextFont {
                                                    font_size: 24.0,
                                                    ..default()
                                                },
                                                TextColor(Color::WHITE),
                                            ));
                                        });
                                });

                            // Health section
                            banner
                                .spawn((
                                    Node {
                                        flex_direction: FlexDirection::Column,
                                        width: Val::Px(360.0),
                                        margin: UiRect::right(Val::Px(8.0)),
                                        ..default()
                                    },
                                    BackgroundColor(Color::NONE),
                                ))
                                .with_children(|health_section| {
                                    // Name banner
                                    health_section
                                        .spawn((
                                            Node {
                                                width: Val::Percent(100.0),
                                                height: Val::Px(28.0),
                                                justify_content: JustifyContent::FlexEnd,
                                                align_items: AlignItems::Center,
                                                padding: UiRect::horizontal(Val::Px(10.0)),
                                                ..default()
                                            },
                                            BackgroundColor(BANNER_GOLD),
                                        ))
                                        .with_children(|name_bar| {
                                            name_bar.spawn((
                                                Text::new("SIMONE"),
                                                TextFont {
                                                    font_size: 18.0,
                                                    ..default()
                                                },
                                                TextColor(Color::srgb(0.15, 0.1, 0.05)),
                                                PlayerNameText {
                                                    player_id: PlayerID::Player2,
                                                },
                                            ));
                                        });

                                    // Health bar
                                    health_section
                                        .spawn((
                                            Node {
                                                width: Val::Percent(100.0),
                                                height: Val::Px(32.0),
                                                border: UiRect::all(Val::Px(3.0)),
                                                margin: UiRect::top(Val::Px(4.0)),
                                                flex_direction: FlexDirection::RowReverse,
                                                overflow: Overflow::clip(),
                                                ..default()
                                            },
                                            BackgroundColor(HEALTH_BG),
                                            BorderColor(BANNER_DARK_GOLD),
                                            HealthBar {
                                                player_id: PlayerID::Player2,
                                            },
                                        ))
                                        .with_children(|health_bg| {
                                            health_bg.spawn((
                                                Node {
                                                    width: Val::Percent(100.0),
                                                    height: Val::Percent(100.0),
                                                    ..default()
                                                },
                                                BackgroundColor(HEALTH_RED),
                                                HealthBarFill {
                                                    player_id: PlayerID::Player2,
                                                },
                                            ));
                                        });

                                    // HP text
                                    health_section
                                        .spawn((
                                            Node {
                                                width: Val::Percent(100.0),
                                                justify_content: JustifyContent::FlexEnd,
                                                margin: UiRect::top(Val::Px(2.0)),
                                                ..default()
                                            },
                                            BackgroundColor(Color::NONE),
                                        ))
                                        .with_children(|hp_row| {
                                            hp_row.spawn((
                                                Text::new("129 HP"),
                                                TextFont {
                                                    font_size: 16.0,
                                                    ..default()
                                                },
                                                TextColor(TEXT_GOLD),
                                                HealthText {
                                                    player_id: PlayerID::Player2,
                                                },
                                            ));
                                        });
                                });
                        });
                });
        });
}

fn update_health_bars(
    fighters: Query<&Fighter>,
    mut health_bars: Query<(&HealthBarFill, &mut Node)>,
) {
    for (health_bar_fill, mut node) in health_bars.iter_mut() {
        for fighter in fighters.iter() {
            if fighter.player_id == health_bar_fill.player_id {
                let health_percent = (fighter.health / fighter.max_health * 100.0).max(0.0);
                node.width = Val::Percent(health_percent);
            }
        }
    }
}

fn update_health_text(
    fighters: Query<&Fighter>,
    mut health_texts: Query<(&HealthText, &mut Text)>,
) {
    for (health_text, mut text) in health_texts.iter_mut() {
        for fighter in fighters.iter() {
            if fighter.player_id == health_text.player_id {
                let hp = fighter.health.max(0.0) as i32;
                text.0 = format!("{} HP", hp);
            }
        }
    }
}

fn show_winner(mut commands: Commands, fighters: Query<&Fighter>) {
    let winner = fighters
        .iter()
        .find(|f| f.health > 0.0)
        .map(|f| f.player_id);

    let winner_text = match winner {
        Some(PlayerID::Player1) => "SHADOW WINS!",
        Some(PlayerID::Player2) => "SIMONE WINS!",
        None => "DRAW!",
    };

    // Show winner text overlay
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                position_type: PositionType::Absolute,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.75)),
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        padding: UiRect::all(Val::Px(40.0)),
                        border: UiRect::all(Val::Px(4.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.1, 0.08, 0.05, 0.9)),
                    BorderColor(BANNER_GOLD),
                ))
                .with_children(|container| {
                    container.spawn((
                        Text::new(winner_text),
                        TextFont {
                            font_size: 72.0,
                            ..default()
                        },
                        TextColor(TEXT_GOLD),
                        WinnerText,
                        Node {
                            margin: UiRect::bottom(Val::Px(30.0)),
                            ..default()
                        },
                    ));

                    container.spawn((
                        Text::new("Press SPACE to restart"),
                        TextFont {
                            font_size: 28.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                });
        });
}

fn handle_restart(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut commands: Commands,
    ui_entities: Query<Entity, Or<(With<Node>, With<WinnerText>)>>,
    fighter_entities: Query<Entity, With<Fighter>>,
) {
    if keyboard.just_pressed(KeyCode::Space) {
        // Clean up all entities
        for entity in ui_entities.iter() {
            commands.entity(entity).despawn();
        }
        for entity in fighter_entities.iter() {
            commands.entity(entity).despawn();
        }

        // Restart the game
        next_state.set(GameState::Fighting);
    }
}
