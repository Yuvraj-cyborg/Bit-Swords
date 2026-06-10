//! Game-flow UI: main menu, online connecting screen, pause overlay and the
//! match-end (rematch) screen.
//!
//! Every navigable screen shares [`read_nav`] so keyboard and gamepad behave
//! identically, and every move/select emits a [`SimEvent`] for the audio
//! stage to consume. Option lists share the bobbing sword cursor + pixel-font
//! rows from [`spawn_option_row`].

use bevy::prelude::*;

use crate::game::core::{AppState, GameMode, Paused, SimInputs};
use crate::game::sim::events::{SimEvent, SimEventQueue};
use crate::game::sim::fighter::{Fighter, reset_fighter};
use crate::game::sim::round::{MatchPhase, MatchState};
use crate::game::ui::{
    DIM, InGameUi, OptionCursor, P_NAMES, TEXT_GOLD, UiAssets, read_nav, spawn_option_row,
};

pub(crate) const UNSELECTED: Color = Color::srgb(0.72, 0.72, 0.76);

const MENU_LABELS: [&str; 4] = ["LOCAL VERSUS", "VS CPU", "ONLINE", "QUIT"];
const PAUSE_LABELS: [&str; 2] = ["RESUME", "QUIT TO MENU"];
const MATCH_END_LABELS: [&str; 2] = ["REMATCH", "MAIN MENU"];

#[derive(Component)]
struct MenuRoot;

#[derive(Component)]
struct MenuOption(usize);

#[derive(Component)]
struct ConnectingRoot;

#[derive(Component)]
struct ConnectingDots;

#[derive(Component)]
struct PauseRoot;

#[derive(Component)]
struct PauseOption(usize);

#[derive(Component)]
struct MatchEndRoot;

#[derive(Component)]
struct MatchEndOption(usize);

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::MainMenu), spawn_menu)
            .add_systems(OnExit(AppState::MainMenu), despawn_menu)
            .add_systems(Update, menu_input.run_if(in_state(AppState::MainMenu)))
            // Connecting: placeholder search screen; the netcode stage adds
            // its socket/session systems to this same state and flips to
            // InGame — the UI + Esc-cancel here stay as-is.
            .add_systems(OnEnter(AppState::Connecting), spawn_connecting)
            .add_systems(OnExit(AppState::Connecting), despawn_connecting)
            .add_systems(
                Update,
                (connecting_input, animate_connecting).run_if(in_state(AppState::Connecting)),
            )
            .add_systems(
                Update,
                (pause_input, match_end_screen).run_if(in_state(AppState::InGame)),
            );
        // Dev tool: BSW_AUTOSTART=cpu skips the menu straight into a VS CPU
        // match (used by the screenshot harness to photograph combat).
        if std::env::var("BSW_AUTOSTART").as_deref() == Ok("cpu") {
            app.add_systems(OnEnter(AppState::MainMenu), autostart_cpu);
        }
    }
}

fn autostart_cpu(mut mode: ResMut<GameMode>, mut next: ResMut<NextState<AppState>>) {
    *mode = GameMode::VsCpu;
    next.set(AppState::InGame);
}

// ---------------------------------------------------------------------------
// Main menu
// ---------------------------------------------------------------------------

fn spawn_menu(mut commands: Commands, ui: Res<UiAssets>) {
    commands
        .spawn((
            MenuRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(16.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.02, 0.05, 0.6)),
        ))
        .with_children(|root| {
            // Pixel-art logo at 3x its 264x96 native size (nearest filtering
            // keeps it crisp).
            root.spawn((
                ImageNode::new(ui.title_logo.clone()),
                Node {
                    width: Val::Px(792.0),
                    height: Val::Px(288.0),
                    ..default()
                },
            ));
            root.spawn((
                Text::new("A 1V1 SWORD DUEL"),
                ui.text(16.0),
                TextColor(DIM),
                Node {
                    margin: UiRect::bottom(Val::Px(16.0)),
                    ..default()
                },
            ));
            root.spawn((
                ui.panel(&ui.panel_dark),
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexStart,
                    padding: UiRect::axes(Val::Px(36.0), Val::Px(28.0)),
                    row_gap: Val::Px(16.0),
                    ..default()
                },
            ))
            .with_children(|panel| {
                for (index, label) in MENU_LABELS.iter().enumerate() {
                    spawn_option_row(panel, &ui, index, label, MenuOption(index));
                }
            });
            root.spawn((
                Text::new("W/S OR UP/DOWN - NAVIGATE      ENTER / (A) - SELECT"),
                ui.text(8.0),
                TextColor(DIM),
                Node {
                    margin: UiRect::top(Val::Px(24.0)),
                    ..default()
                },
            ));
        });
}

fn despawn_menu(mut commands: Commands, roots: Query<Entity, With<MenuRoot>>) {
    for entity in &roots {
        commands.entity(entity).despawn();
    }
}

#[allow(clippy::too_many_arguments)]
fn menu_input(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut prev_stick: Local<f32>,
    mut cursor: Local<usize>,
    mut mode: ResMut<GameMode>,
    mut next: ResMut<NextState<AppState>>,
    mut events: EventWriter<SimEvent>,
    mut app_exit: EventWriter<AppExit>,
    mut options: Query<(&MenuOption, &mut TextColor)>,
    mut cursors: Query<(&OptionCursor, &mut Visibility)>,
) {
    let nav = read_nav(&keys, &pads, &mut prev_stick);
    let count = MENU_LABELS.len();
    if nav.up {
        *cursor = (*cursor + count - 1) % count;
        events.write(SimEvent::MenuMove);
    }
    if nav.down {
        *cursor = (*cursor + 1) % count;
        events.write(SimEvent::MenuMove);
    }

    for (option, mut color) in options.iter_mut() {
        color.0 = if option.0 == *cursor {
            TEXT_GOLD
        } else {
            UNSELECTED
        };
    }
    show_cursor_at(*cursor, &mut cursors);

    if !nav.select {
        return;
    }
    events.write(SimEvent::MenuSelect);
    match *cursor {
        0 => {
            *mode = GameMode::LocalVersus;
            next.set(AppState::InGame);
        }
        1 => {
            *mode = GameMode::VsCpu;
            next.set(AppState::InGame);
        }
        2 => {
            *mode = GameMode::Online;
            next.set(AppState::Connecting);
        }
        _ => {
            app_exit.write(AppExit::Success);
        }
    }
}

// ---------------------------------------------------------------------------
// Connecting (online matchmaking placeholder — netcode stage takes over)
// ---------------------------------------------------------------------------

fn spawn_connecting(mut commands: Commands, ui: Res<UiAssets>) {
    commands
        .spawn((
            ConnectingRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(14.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.02, 0.05, 0.85)),
        ))
        .with_children(|root| {
            root.spawn((
                Text::new("SEARCHING FOR OPPONENT"),
                ui.text(24.0),
                TextColor(TEXT_GOLD),
                ConnectingDots,
            ));
            root.spawn((
                Text::new("(ONLINE ARRIVES IN STAGE 5)"),
                ui.text(8.0),
                TextColor(DIM),
            ));
            root.spawn((
                Text::new("ESC / (B) - CANCEL"),
                ui.text(8.0),
                TextColor(DIM),
                Node {
                    margin: UiRect::top(Val::Px(30.0)),
                    ..default()
                },
            ));
        });
}

fn despawn_connecting(mut commands: Commands, roots: Query<Entity, With<ConnectingRoot>>) {
    for entity in &roots {
        commands.entity(entity).despawn();
    }
}

fn connecting_input(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut prev_stick: Local<f32>,
    mut next: ResMut<NextState<AppState>>,
    mut events: EventWriter<SimEvent>,
) {
    let nav = read_nav(&keys, &pads, &mut prev_stick);
    if nav.back {
        events.write(SimEvent::MenuSelect);
        next.set(AppState::MainMenu);
    }
}

fn animate_connecting(time: Res<Time>, mut texts: Query<&mut Text, With<ConnectingDots>>) {
    let dots = (time.elapsed_secs() * 2.0) as usize % 4;
    for mut text in texts.iter_mut() {
        text.0 = format!("SEARCHING FOR OPPONENT{}", ".".repeat(dots));
    }
}

// ---------------------------------------------------------------------------
// Pause overlay (local modes only; sim is halted via the Paused resource)
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn pause_input(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut prev_stick: Local<f32>,
    mut cursor: Local<usize>,
    mode: Res<GameMode>,
    ms: Res<MatchState>,
    ui: Res<UiAssets>,
    mut paused: ResMut<Paused>,
    mut commands: Commands,
    mut next: ResMut<NextState<AppState>>,
    mut events: EventWriter<SimEvent>,
    overlays: Query<Entity, With<PauseRoot>>,
    mut options: Query<(&PauseOption, &mut TextColor)>,
    mut cursors: Query<(&OptionCursor, &mut Visibility)>,
) {
    // Online play has no pause; the match-end screen owns input on MatchOver.
    if *mode == GameMode::Online {
        return;
    }
    if matches!(ms.phase, MatchPhase::MatchOver { .. }) {
        if paused.0 {
            paused.0 = false;
            for entity in &overlays {
                commands.entity(entity).despawn();
            }
        }
        return;
    }

    let mut toggle = keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::KeyP);
    for pad in &pads {
        if pad.just_pressed(GamepadButton::Start) {
            toggle = true;
        }
    }
    if toggle {
        paused.0 = !paused.0;
        events.write(SimEvent::MenuSelect);
        if paused.0 {
            *cursor = 0;
            spawn_pause_overlay(&mut commands, &ui);
        } else {
            for entity in &overlays {
                commands.entity(entity).despawn();
            }
        }
        return;
    }
    if !paused.0 {
        return;
    }

    let nav = read_nav(&keys, &pads, &mut prev_stick);
    let count = PAUSE_LABELS.len();
    if nav.up {
        *cursor = (*cursor + count - 1) % count;
        events.write(SimEvent::MenuMove);
    }
    if nav.down {
        *cursor = (*cursor + 1) % count;
        events.write(SimEvent::MenuMove);
    }
    for (option, mut color) in options.iter_mut() {
        highlight(option.0, *cursor, &mut color);
    }
    show_cursor_at(*cursor, &mut cursors);

    if nav.back {
        // Gamepad East: resume (Esc is handled by the toggle above).
        paused.0 = false;
        events.write(SimEvent::MenuSelect);
        for entity in &overlays {
            commands.entity(entity).despawn();
        }
    } else if nav.select {
        events.write(SimEvent::MenuSelect);
        paused.0 = false;
        for entity in &overlays {
            commands.entity(entity).despawn();
        }
        if *cursor == 1 {
            next.set(AppState::MainMenu);
        }
    }
}

fn spawn_pause_overlay(commands: &mut Commands, ui: &UiAssets) {
    commands
        .spawn((
            PauseRoot,
            InGameUi,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.72)),
            GlobalZIndex(10),
        ))
        .with_children(|root| {
            root.spawn((
                ui.panel(&ui.panel_dark),
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(48.0), Val::Px(32.0)),
                    row_gap: Val::Px(16.0),
                    ..default()
                },
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new("PAUSED"),
                    ui.text(32.0),
                    TextColor(TEXT_GOLD),
                    Node {
                        margin: UiRect::bottom(Val::Px(16.0)),
                        ..default()
                    },
                ));
                for (index, label) in PAUSE_LABELS.iter().enumerate() {
                    spawn_option_row(panel, ui, index, label, PauseOption(index));
                }
            });
        });
}

// ---------------------------------------------------------------------------
// Match end: winner + Rematch / Main Menu
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn match_end_screen(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut prev_stick: Local<f32>,
    mut cursor: Local<usize>,
    ui: Res<UiAssets>,
    mut commands: Commands,
    mut ms: ResMut<MatchState>,
    mut inputs: ResMut<SimInputs>,
    mut queue: ResMut<SimEventQueue>,
    mut next: ResMut<NextState<AppState>>,
    mut events: EventWriter<SimEvent>,
    mut fighters: Query<(&mut Fighter, &mut Transform)>,
    roots: Query<Entity, With<MatchEndRoot>>,
    mut options: Query<(&MatchEndOption, &mut TextColor)>,
    mut cursors: Query<(&OptionCursor, &mut Visibility)>,
) {
    let MatchPhase::MatchOver { winner } = ms.phase else {
        // Stale screen (e.g. left over after a rematch reset): tear it down.
        for entity in &roots {
            commands.entity(entity).despawn();
        }
        return;
    };

    if roots.is_empty() {
        *cursor = 0;
        spawn_match_end(&mut commands, &ui, winner);
        return;
    }

    let nav = read_nav(&keys, &pads, &mut prev_stick);
    let count = MATCH_END_LABELS.len();
    if nav.up {
        *cursor = (*cursor + count - 1) % count;
        events.write(SimEvent::MenuMove);
    }
    if nav.down {
        *cursor = (*cursor + 1) % count;
        events.write(SimEvent::MenuMove);
    }
    for (option, mut color) in options.iter_mut() {
        highlight(option.0, *cursor, &mut color);
    }
    show_cursor_at(*cursor, &mut cursors);

    if nav.select {
        events.write(SimEvent::MenuSelect);
        if *cursor == 0 {
            // Rematch: fresh match state + fighters, back to RoundIntro.
            *ms = MatchState::default();
            *inputs = SimInputs::default();
            for (mut fighter, mut transform) in fighters.iter_mut() {
                reset_fighter(&mut fighter, &mut transform);
            }
            queue.0.push(SimEvent::RoundStart { round: 1 });
            for entity in &roots {
                commands.entity(entity).despawn();
            }
        } else {
            next.set(AppState::MainMenu);
        }
    } else if nav.back {
        events.write(SimEvent::MenuSelect);
        next.set(AppState::MainMenu);
    }
}

fn spawn_match_end(commands: &mut Commands, ui: &UiAssets, winner: usize) {
    commands
        .spawn((
            MatchEndRoot,
            InGameUi,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.78)),
            GlobalZIndex(15),
        ))
        .with_children(|root| {
            root.spawn((
                ui.panel(&ui.panel_dark),
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(48.0), Val::Px(36.0)),
                    row_gap: Val::Px(16.0),
                    ..default()
                },
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new(format!("{} WINS!", P_NAMES[winner])),
                    ui.text(32.0),
                    TextColor(TEXT_GOLD),
                ));
                panel.spawn((
                    Text::new("TAKES THE MATCH"),
                    ui.text(16.0),
                    TextColor(DIM),
                    Node {
                        margin: UiRect::bottom(Val::Px(20.0)),
                        ..default()
                    },
                ));
                for (index, label) in MATCH_END_LABELS.iter().enumerate() {
                    spawn_option_row(panel, ui, index, label, MatchEndOption(index));
                }
            });
        });
}

/// Gold-vs-dim option label colors for vertical option lists.
fn highlight(index: usize, cursor: usize, color: &mut TextColor) {
    color.0 = if index == cursor {
        TEXT_GOLD
    } else {
        UNSELECTED
    };
}

/// Shows exactly the cursor row whose index matches the selection (option
/// cursors of different screens never coexist).
fn show_cursor_at(cursor: usize, cursors: &mut Query<(&OptionCursor, &mut Visibility)>) {
    for (option, mut vis) in cursors.iter_mut() {
        *vis = if option.0 == cursor {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}
