//! UI layer: main menu / connecting / pause / match-end screens (`menu`) and
//! the in-game HUD with health bars, pips, timer and banners (`hud`).

pub mod hud;
pub mod menu;

use bevy::prelude::*;
use bevy::ui::widget::NodeImageMode;

use crate::game::core::{AppState, Paused};

// Shared palette — the "old design language" (see git b4ae4b5 ui.rs).
pub(crate) const TEXT_GOLD: Color = Color::srgb(0.95, 0.85, 0.5);
pub(crate) const DIM: Color = Color::srgb(0.6, 0.6, 0.65);

/// Display names for the two knights (P1 left, P2 right).
pub(crate) const P_NAMES: [&str; 2] = ["SHADOW", "SIMONE"];

/// Pixel font + retro UI textures, loaded once. Press Start 2P renders wide:
/// every text size in the UI is a multiple of 8 (8/16/24/32/48).
#[derive(Resource)]
pub struct UiAssets {
    pub font: Handle<Font>,
    pub panel_dark: Handle<Image>,
    pub panel_stone: Handle<Image>,
    pub healthbar_frame: Handle<Image>,
    pub title_logo: Handle<Image>,
    pub cursor_sword: Handle<Image>,
    pub pip_on: Handle<Image>,
    pub pip_off: Handle<Image>,
    pub vs_emblem: Handle<Image>,
    pub portraits: [Handle<Image>; 2],
}

impl FromWorld for UiAssets {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        Self {
            font: assets.load("fonts/PressStart2P-Regular.ttf"),
            panel_dark: assets.load("ui/panel_dark.png"),
            panel_stone: assets.load("ui/panel_stone.png"),
            healthbar_frame: assets.load("ui/healthbar_frame.png"),
            title_logo: assets.load("ui/title_logo.png"),
            cursor_sword: assets.load("ui/cursor_sword.png"),
            pip_on: assets.load("ui/pip_on.png"),
            pip_off: assets.load("ui/pip_off.png"),
            vs_emblem: assets.load("ui/vs_emblem.png"),
            portraits: [
                assets.load("portraits/p1.png"),
                assets.load("portraits/p2.png"),
            ],
        }
    }
}

impl UiAssets {
    /// `TextFont` in the shared pixel font.
    pub(crate) fn text(&self, size: f32) -> TextFont {
        TextFont {
            font: self.font.clone(),
            font_size: size,
            ..default()
        }
    }

    /// 9-sliced panel `ImageNode` (both panel textures are 48x48 with 16px
    /// borders).
    pub(crate) fn panel(&self, image: &Handle<Image>) -> ImageNode {
        ImageNode::new(image.clone()).with_mode(NodeImageMode::Sliced(TextureSlicer {
            border: BorderRect::all(16.0),
            center_scale_mode: SliceScaleMode::Stretch,
            sides_scale_mode: SliceScaleMode::Stretch,
            max_corner_scale: 1.0,
        }))
    }
}

/// Sword cursor next to the selected entry of a vertical option list. The
/// inner `usize` is the option index; visibility is driven by each screen's
/// input system and the horizontal sine bob by [`bob_option_cursors`].
#[derive(Component)]
pub(crate) struct OptionCursor(pub usize);

/// One option row: bobbing sword cursor (2x = 36x24) + pixel-font label.
/// `marker` is the screen-specific option component (queried by that screen's
/// input system).
pub(crate) fn spawn_option_row<M: Component>(
    parent: &mut ChildSpawnerCommands,
    ui: &UiAssets,
    index: usize,
    label: &str,
    marker: M,
) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                ImageNode::new(ui.cursor_sword.clone()),
                Node {
                    width: Val::Px(36.0),
                    height: Val::Px(24.0),
                    ..default()
                },
                if index == 0 {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
                OptionCursor(index),
            ));
            row.spawn((
                Text::new(label),
                ui.text(16.0),
                TextColor(if index == 0 {
                    TEXT_GOLD
                } else {
                    menu::UNSELECTED
                }),
                marker,
            ));
        });
}

/// Horizontal sine bob for every (visible) option cursor.
pub(crate) fn bob_option_cursors(
    time: Res<Time>,
    mut cursors: Query<&mut Node, With<OptionCursor>>,
) {
    let offset = (time.elapsed_secs() * 5.0).sin() * 4.0;
    for mut node in cursors.iter_mut() {
        node.left = Val::Px(offset);
    }
}

/// Marker on every UI root that belongs to the InGame state (HUD, banners,
/// pause overlay, match-end screen). They are all torn down in one place on
/// `OnExit(InGame)` so re-entering a match can never duplicate UI.
#[derive(Component)]
pub struct InGameUi;

/// One frame of menu-navigation input, merged from keyboard + all gamepads.
pub(crate) struct Nav {
    pub up: bool,
    pub down: bool,
    pub select: bool,
    pub back: bool,
}

/// Reads navigation input (arrows/WASD + Enter/Esc, D-pad/left stick +
/// South/East). `prev_stick_y` is the caller's `Local<f32>` used for stick
/// edge detection.
pub(crate) fn read_nav(
    keys: &ButtonInput<KeyCode>,
    pads: &Query<&Gamepad>,
    prev_stick_y: &mut f32,
) -> Nav {
    let mut up = keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW);
    let mut down = keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS);
    let mut select = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter);
    let mut back = keys.just_pressed(KeyCode::Escape);

    let mut stick_y = 0.0f32;
    for pad in pads.iter() {
        if pad.just_pressed(GamepadButton::DPadUp) {
            up = true;
        }
        if pad.just_pressed(GamepadButton::DPadDown) {
            down = true;
        }
        if pad.just_pressed(GamepadButton::South) {
            select = true;
        }
        if pad.just_pressed(GamepadButton::East) {
            back = true;
        }
        let y = pad.left_stick().y;
        if y.abs() > stick_y.abs() {
            stick_y = y;
        }
    }
    if stick_y > 0.5 && *prev_stick_y <= 0.5 {
        up = true;
    }
    if stick_y < -0.5 && *prev_stick_y >= -0.5 {
        down = true;
    }
    *prev_stick_y = stick_y;

    Nav {
        up,
        down,
        select,
        back,
    }
}

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiAssets>()
            .add_plugins((menu::MenuPlugin, hud::HudPlugin))
            .add_systems(Update, bob_option_cursors)
            .add_systems(OnExit(AppState::InGame), despawn_ingame_ui);
        // Dev-only smoke harness: BSW_UI_SMOKE=1 drives menu -> match ->
        // pause-quit -> menu twice via injected key events and logs entity
        // counts, so UI cleanup regressions show up in plain run logs.
        if std::env::var_os("BSW_UI_SMOKE").is_some() {
            app.add_systems(Update, (smoke::drive, smoke::report));
        }
    }
}

/// Robust InGame UI teardown: every InGame UI root carries [`InGameUi`].
fn despawn_ingame_ui(
    mut commands: Commands,
    mut paused: ResMut<Paused>,
    roots: Query<Entity, With<InGameUi>>,
) {
    paused.0 = false;
    for entity in &roots {
        commands.entity(entity).despawn();
    }
}

/// Scripted UI walkthrough for smoke runs (enabled via `BSW_UI_SMOKE=1`).
mod smoke {
    use bevy::input::ButtonState;
    use bevy::input::keyboard::{Key, KeyboardInput};
    use bevy::prelude::*;
    use bevy::window::PrimaryWindow;

    use super::InGameUi;
    use crate::game::core::AppState;
    use crate::game::sim::fighter::Fighter;

    /// (press time, key). Each key is released 0.15s after the press.
    /// Walks: menu Enter -> Local Versus, pause, Down, Enter (quit to menu),
    /// then the same loop a second time.
    const SCRIPT: &[(f32, KeyCode, Key)] = &[
        (2.0, KeyCode::Enter, Key::Enter),
        (5.0, KeyCode::Escape, Key::Escape),
        (5.5, KeyCode::ArrowDown, Key::ArrowDown),
        (6.0, KeyCode::Enter, Key::Enter),
        (8.5, KeyCode::Enter, Key::Enter),
        (11.5, KeyCode::Escape, Key::Escape),
        (12.0, KeyCode::ArrowDown, Key::ArrowDown),
        (12.5, KeyCode::Enter, Key::Enter),
    ];

    pub(super) fn drive(
        time: Res<Time>,
        mut writer: EventWriter<KeyboardInput>,
        window: Query<Entity, With<PrimaryWindow>>,
    ) {
        let Ok(win) = window.single() else {
            return;
        };
        let now = time.elapsed_secs();
        let prev = now - time.delta_secs();
        for (at, code, logical) in SCRIPT {
            for (t, state) in [
                (*at, ButtonState::Pressed),
                (*at + 0.15, ButtonState::Released),
            ] {
                if prev < t && now >= t {
                    writer.write(KeyboardInput {
                        key_code: *code,
                        logical_key: logical.clone(),
                        state,
                        text: None,
                        repeat: false,
                        window: win,
                    });
                }
            }
        }
    }

    pub(super) fn report(
        time: Res<Time>,
        mut last: Local<f32>,
        state: Res<State<AppState>>,
        fighters: Query<(), With<Fighter>>,
        roots: Query<(), With<InGameUi>>,
        nodes: Query<(), With<Node>>,
    ) {
        if time.elapsed_secs() - *last < 1.0 {
            return;
        }
        *last = time.elapsed_secs();
        info!(
            "smoke: state={:?} fighters={} ingame_ui_roots={} ui_nodes={}",
            state.get(),
            fighters.iter().count(),
            roots.iter().count(),
            nodes.iter().count()
        );
    }
}
