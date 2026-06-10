//! In-game HUD v3: stone name plates with knight portraits, a gold-trimmed
//! health-bar frame (instant red fill + white damage trail inside its recess),
//! round-win pip emblems, the VS emblem under a pulsing 2-digit round timer
//! and scale-in/fade-out match banners — all in the Press Start 2P pixel font.
//!
//! Everything here is a derived view of sim state (`Fighter`, `MatchState`)
//! and runs in `Update`. Tween timing uses `Time`, which is fine outside the
//! deterministic sim core.

use bevy::prelude::*;

use crate::game::core::AppState;
use crate::game::core::consts::{FIGHT_BANNER_TICKS, MAX_HEALTH, WINS_NEEDED};
use crate::game::sim::fighter::Fighter;
use crate::game::sim::round::{MatchPhase, MatchState};
use crate::game::ui::{InGameUi, P_NAMES, TEXT_GOLD, UiAssets};

const HEALTH_RED: Color = Color::srgb(0.78, 0.16, 0.16);
const TRAIL_WHITE: Color = Color::srgb(0.95, 0.93, 0.88);

/// Health-bar geometry: the frame texture is 212x24 with a 204x16 recess at
/// (4, 4); the whole assembly renders at 2x.
const BAR_FRAME_W: f32 = 424.0;
const BAR_FRAME_H: f32 = 48.0;
const BAR_RECESS_X: f32 = 8.0;
const BAR_RECESS_Y: f32 = 8.0;
const BAR_RECESS_W: f32 = 408.0;
const BAR_RECESS_H: f32 = 32.0;

/// Seconds for the white trail bar to (mostly) catch up after damage.
const TRAIL_DRAIN_SECS: f32 = 0.5;
/// Banner scale-in (0.3 -> 1.0 with overshoot) and fade-out durations.
const BANNER_GROW_SECS: f32 = 0.35;
const BANNER_FADE_SECS: f32 = 0.35;

#[derive(Component)]
struct HudRoot;

/// Instant red health fill.
#[derive(Component)]
struct HpFill(usize);

/// White "recent damage" trail; `pct` lerps down toward the real health.
#[derive(Component)]
struct HpTrail {
    player: usize,
    pct: f32,
}

#[derive(Component)]
struct RoundPip {
    player: usize,
    index: u32,
}

#[derive(Component)]
struct TimerText;

/// One on-screen banner ("ROUND 1", "FIGHT!", "K.O.!", ...).
#[derive(Component)]
struct BannerFx;

#[derive(Component)]
struct Banner {
    age: f32,
    life: f32,
}

/// Which banner the current `MatchState` phase calls for; spawning happens
/// only on key changes so each banner plays its tween exactly once.
#[derive(Clone, Copy, PartialEq)]
enum BannerKey {
    Round(u32),
    Fight(u32),
    RoundEnd {
        round: u32,
        winner: Option<usize>,
        perfect: bool,
        timeout: bool,
    },
}

#[derive(Resource, Default)]
struct BannerTracker(Option<BannerKey>);

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BannerTracker>()
            .add_systems(OnEnter(AppState::InGame), spawn_hud)
            .add_systems(
                Update,
                (
                    update_health_bars,
                    update_round_pips,
                    update_timer,
                    drive_banners,
                    animate_banners,
                )
                    .run_if(in_state(AppState::InGame)),
            );
    }
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

fn spawn_hud(mut commands: Commands, ui: Res<UiAssets>, mut tracker: ResMut<BannerTracker>) {
    tracker.0 = None;
    commands
        .spawn((
            HudRoot,
            InGameUi,
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(10.0)),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::FlexStart,
                column_gap: Val::Px(8.0),
                ..default()
            },
        ))
        .with_children(|top| {
            spawn_player_plate(top, &ui, 0);
            // Centered round timer over the VS emblem.
            top.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(2.0),
                ..default()
            })
            .with_children(|center| {
                center
                    .spawn((
                        ui.panel(&ui.panel_dark),
                        Node {
                            padding: UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                    ))
                    .with_children(|frame| {
                        frame.spawn((
                            Text::new("99"),
                            ui.text(24.0),
                            TextColor(TEXT_GOLD),
                            TimerText,
                        ));
                    });
                center.spawn((
                    ImageNode::new(ui.vs_emblem.clone()),
                    Node {
                        width: Val::Px(96.0),
                        height: Val::Px(96.0),
                        ..default()
                    },
                ));
            });
            spawn_player_plate(top, &ui, 1);
        });
}

/// Stone name plate: knight portrait + name + framed health bar + round pips
/// for one player. P2 (right) is fully mirrored.
fn spawn_player_plate(parent: &mut ChildSpawnerCommands, ui: &UiAssets, player: usize) {
    let right = player == 1;
    parent
        .spawn((
            ui.panel(&ui.panel_stone),
            Node {
                flex_direction: if right {
                    FlexDirection::RowReverse
                } else {
                    FlexDirection::Row
                },
                align_items: AlignItems::Center,
                padding: UiRect::all(Val::Px(12.0)),
                column_gap: Val::Px(10.0),
                ..default()
            },
        ))
        .with_children(|plate| {
            // Portrait (36x36 native at 2x), facing the screen center.
            plate.spawn((
                ImageNode {
                    image: ui.portraits[player].clone(),
                    flip_x: right,
                    ..default()
                },
                Node {
                    width: Val::Px(72.0),
                    height: Val::Px(72.0),
                    ..default()
                },
            ));

            plate
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: if right {
                        AlignItems::FlexEnd
                    } else {
                        AlignItems::FlexStart
                    },
                    row_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|col| {
                    col.spawn((
                        Text::new(P_NAMES[player]),
                        ui.text(16.0),
                        TextColor(TEXT_GOLD),
                    ));

                    // Framed health bar: gold frame texture under, white trail
                    // + red fill layered inside the recess, both anchored at
                    // the outer screen edge so they drain toward the center.
                    col.spawn(Node {
                        width: Val::Px(BAR_FRAME_W),
                        height: Val::Px(BAR_FRAME_H),
                        ..default()
                    })
                    .with_children(|bar| {
                        bar.spawn((
                            ImageNode::new(ui.healthbar_frame.clone()),
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(0.0),
                                top: Val::Px(0.0),
                                width: Val::Px(BAR_FRAME_W),
                                height: Val::Px(BAR_FRAME_H),
                                ..default()
                            },
                        ));
                        bar.spawn(Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(BAR_RECESS_X),
                            top: Val::Px(BAR_RECESS_Y),
                            width: Val::Px(BAR_RECESS_W),
                            height: Val::Px(BAR_RECESS_H),
                            overflow: Overflow::clip(),
                            ..default()
                        })
                        .with_children(|recess| {
                            recess.spawn((
                                bar_layer_node(right),
                                BackgroundColor(TRAIL_WHITE),
                                HpTrail { player, pct: 100.0 },
                            ));
                            recess.spawn((
                                bar_layer_node(right),
                                BackgroundColor(HEALTH_RED),
                                HpFill(player),
                            ));
                        });
                    });

                    // Round-win pips (first to WINS_NEEDED), 14x14 at 2x.
                    col.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|pips| {
                        for index in 0..WINS_NEEDED {
                            pips.spawn((
                                ImageNode::new(ui.pip_off.clone()),
                                Node {
                                    width: Val::Px(28.0),
                                    height: Val::Px(28.0),
                                    ..default()
                                },
                                RoundPip { player, index },
                            ));
                        }
                    });
                });
        });
}

/// Absolutely-positioned full-height bar layer anchored at the outer edge
/// (left for P1, right for P2) so it drains toward the screen center.
fn bar_layer_node(right: bool) -> Node {
    let mut node = Node {
        position_type: PositionType::Absolute,
        top: Val::Px(0.0),
        bottom: Val::Px(0.0),
        width: Val::Percent(100.0),
        ..default()
    };
    if right {
        node.right = Val::Px(0.0);
    } else {
        node.left = Val::Px(0.0);
    }
    node
}

// ---------------------------------------------------------------------------
// Per-frame updates
// ---------------------------------------------------------------------------

fn update_health_bars(
    time: Res<Time>,
    fighters: Query<&Fighter>,
    mut fills: Query<(&HpFill, &mut Node), Without<HpTrail>>,
    mut trails: Query<(&mut HpTrail, &mut Node)>,
) {
    let mut hp = [MAX_HEALTH; 2];
    for fighter in &fighters {
        hp[fighter.player] = fighter.health.clamp(0, MAX_HEALTH);
    }

    for (fill, mut node) in fills.iter_mut() {
        let pct = hp[fill.0] as f32 * 100.0 / MAX_HEALTH as f32;
        node.width = Val::Percent(pct);
    }

    // exp(-3) ≈ 0.05: the trail closes ~95% of the gap in TRAIL_DRAIN_SECS.
    let decay = (-time.delta_secs() * 3.0 / TRAIL_DRAIN_SECS).exp();
    for (mut trail, mut node) in trails.iter_mut() {
        let target = hp[trail.player] as f32 * 100.0 / MAX_HEALTH as f32;
        if trail.pct <= target + 0.1 {
            // Heals / round resets snap instantly.
            trail.pct = target;
        } else {
            trail.pct = target + (trail.pct - target) * decay;
        }
        node.width = Val::Percent(trail.pct);
    }
}

fn update_round_pips(
    ms: Res<MatchState>,
    ui: Res<UiAssets>,
    mut pips: Query<(&RoundPip, &mut ImageNode)>,
) {
    for (pip, mut image) in pips.iter_mut() {
        let on = ms.wins[pip.player] > pip.index;
        let want = if on { &ui.pip_on } else { &ui.pip_off };
        if image.image != *want {
            image.image = want.clone();
        }
    }
}

fn update_timer(
    time: Res<Time>,
    ms: Res<MatchState>,
    mut texts: Query<(&mut Text, &mut TextColor), With<TimerText>>,
) {
    let secs = ms.timer.div_ceil(60).min(99);
    for (mut text, mut color) in texts.iter_mut() {
        text.0 = format!("{secs:02}");
        color.0 = if secs < 10 {
            // Pulse red in the final seconds.
            let s = (time.elapsed_secs() * 8.0).sin() * 0.5 + 0.5;
            Color::srgb(1.0, 0.15 + 0.45 * s, 0.12 + 0.35 * s)
        } else {
            TEXT_GOLD
        };
    }
}

// ---------------------------------------------------------------------------
// Banners
// ---------------------------------------------------------------------------

/// Maps the match phase to a banner key and spawns a fresh banner whenever
/// the key changes. `MatchOver` shows no banner — the match-end screen owns
/// that moment.
fn drive_banners(
    mut commands: Commands,
    ms: Res<MatchState>,
    ui: Res<UiAssets>,
    mut tracker: ResMut<BannerTracker>,
    existing: Query<Entity, With<BannerFx>>,
) {
    let key = match ms.phase {
        MatchPhase::RoundIntro { ticks_left } => Some(if ticks_left > FIGHT_BANNER_TICKS {
            BannerKey::Round(ms.round)
        } else {
            BannerKey::Fight(ms.round)
        }),
        MatchPhase::Fighting | MatchPhase::MatchOver { .. } => None,
        MatchPhase::RoundOver {
            winner,
            perfect,
            timeout,
            ..
        } => Some(BannerKey::RoundEnd {
            round: ms.round,
            winner,
            perfect,
            timeout,
        }),
    };
    if key == tracker.0 {
        return;
    }
    tracker.0 = key;
    let Some(key) = key else {
        // Let the previous banner finish its own fade-out.
        return;
    };

    for entity in &existing {
        commands.entity(entity).despawn();
    }
    match key {
        BannerKey::Round(n) => spawn_banner(&mut commands, &ui, &format!("ROUND {n}"), "", 1.1),
        BannerKey::Fight(_) => spawn_banner(&mut commands, &ui, "FIGHT!", "", 0.7),
        BannerKey::RoundEnd {
            winner,
            perfect,
            timeout,
            ..
        } => {
            let main = match winner {
                Some(_) if perfect => "PERFECT!",
                _ if timeout => "TIME UP!",
                None => "DOUBLE K.O.!",
                Some(_) => "K.O.!",
            };
            let sub = match winner {
                Some(w) => format!("{} WINS THE ROUND", P_NAMES[w]),
                None => "DRAW - ROUND REPLAYS".to_string(),
            };
            spawn_banner(&mut commands, &ui, main, &sub, 2.0);
        }
    }
}

fn spawn_banner(commands: &mut Commands, ui: &UiAssets, main: &str, sub: &str, life: f32) {
    commands
        .spawn((
            BannerFx,
            InGameUi,
            Banner { age: 0.0, life },
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                top: Val::Percent(32.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(12.0),
                ..default()
            },
            Transform::from_scale(Vec3::splat(0.3)),
        ))
        .with_children(|root| {
            root.spawn((Text::new(main), ui.text(48.0), TextColor(TEXT_GOLD)));
            if !sub.is_empty() {
                root.spawn((Text::new(sub), ui.text(16.0), TextColor(Color::WHITE)));
            }
        });
}

/// Pure render-side tween: scale 0.3 -> 1.0 with ease-out-back overshoot,
/// then fade the text out over the banner's final moments.
fn animate_banners(
    time: Res<Time>,
    mut commands: Commands,
    mut banners: Query<(Entity, &mut Banner, &mut Transform, &Children)>,
    mut texts: Query<&mut TextColor>,
) {
    for (entity, mut banner, mut transform, children) in banners.iter_mut() {
        banner.age += time.delta_secs();
        if banner.age >= banner.life {
            commands.entity(entity).despawn();
            continue;
        }

        let u = (banner.age / BANNER_GROW_SECS).min(1.0);
        let c1 = 1.70158_f32;
        let c3 = c1 + 1.0;
        let ease = 1.0 + c3 * (u - 1.0).powi(3) + c1 * (u - 1.0).powi(2);
        transform.scale = Vec3::splat(0.3 + 0.7 * ease);

        let alpha = ((banner.life - banner.age) / BANNER_FADE_SECS).clamp(0.0, 1.0);
        for child in children.iter() {
            if let Ok(mut color) = texts.get_mut(child) {
                color.0 = color.0.with_alpha(alpha);
            }
        }
    }
}
