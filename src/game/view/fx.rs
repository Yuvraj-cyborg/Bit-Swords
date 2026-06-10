//! Particles (retro sheet-animated + a few plain quads), floating damage
//! numbers, KO screen flash and local-mode slow-mo. Pure view layer: consumes
//! `SimEvent`s and reads sim state, never writes anything the simulation
//! depends on.

use bevy::prelude::*;

use crate::game::core::GameMode;
use crate::game::core::consts::MAX_HEALTH;
use crate::game::sim::events::SimEvent;
use crate::game::sim::fighter::{Fighter, FighterState, MOVE_FINISHER, attack_move_data};
use crate::game::ui::UiAssets;
use crate::game::view::camera::{MainCamera, frame_hash};

/// Z layers for FX (fighters sit at z = 1, stage layers at -40..-10).
const Z_DUST: f32 = 0.5;
const Z_SLASH: f32 = 4.0;
const Z_SPARK: f32 = 5.0;
const Z_TEXT: f32 = 8.0;
const Z_FLASH: f32 = 50.0;

/// Feet offset below a fighter's transform — the visual feet line (see
/// `animation::FIGHTER_ANCHOR`); dust puffs and shockwaves spawn here.
const FEET_OFFSET: f32 = 100.0;

const FLASH_SECONDS: f32 = 0.18;
const FLASH_MAX_ALPHA: f32 = 0.85;
const SLOWMO_SPEED: f32 = 0.35;
const SLOWMO_REAL_SECONDS: f32 = 0.5;

const NUMBER_LIFETIME: f32 = 0.6;
const NUMBER_RISE: f32 = 60.0;
const NUMBER_DRIFT_MAX: f32 = 40.0;

const NUM_WHITE: LinearRgba = LinearRgba::new(1.0, 1.0, 1.0, 1.0);
const NUM_GREY: LinearRgba = LinearRgba::new(0.45, 0.45, 0.48, 1.0);
const NUM_GOLD: LinearRgba = LinearRgba::new(1.0, 0.62, 0.08, 1.0);
const PLAIN: LinearRgba = LinearRgba::new(1.0, 1.0, 1.0, 1.0);

/// One short-lived FX sprite: either a plain colored quad or a frame-animated
/// retro sheet (`frames > 0`). Integrated, faded, frame-advanced and
/// despawned by [`update_particles`]; colors are linear-space and may be
/// over-bright (> 1.0) for an additive-ish glow on the quad sparks.
#[derive(Component)]
pub struct Particle {
    velocity: Vec2,
    gravity: f32,
    age: f32,
    lifetime: f32,
    start_color: LinearRgba,
    end_color: LinearRgba,
    start_size: Vec2,
    end_size: Vec2,
    /// Keep the quad rotated along its velocity (hit sparks).
    oriented: bool,
    /// Sheet frame count; the atlas index advances on lifetime fraction.
    frames: u32,
}

impl Particle {
    /// Plain-quad defaults; spawners override what they need.
    fn quad(velocity: Vec2, lifetime: f32) -> Self {
        Self {
            velocity,
            gravity: 0.0,
            age: 0.0,
            lifetime,
            start_color: PLAIN,
            end_color: PLAIN,
            start_size: Vec2::ONE,
            end_size: Vec2::ONE,
            oriented: false,
            frames: 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Retro FX sheets
// ---------------------------------------------------------------------------

/// Index into [`FxSheets`].
#[derive(Clone, Copy)]
enum FxSheet {
    Slash,
    Spark,
    Dust,
    Shockwave,
    Glint,
}

/// (file, frame count, frame size) — horizontal strips in `assets/fx/`.
const FX_SHEETS: [(&str, u32, UVec2); 5] = [
    ("fx/slash.png", 4, UVec2::new(48, 48)),
    ("fx/spark.png", 4, UVec2::new(24, 24)),
    ("fx/dust.png", 4, UVec2::new(16, 16)),
    ("fx/shockwave.png", 3, UVec2::new(48, 48)),
    ("fx/glint.png", 3, UVec2::new(24, 24)),
];

/// FX strip textures + one atlas layout per sheet, loaded once.
#[derive(Resource)]
pub struct FxSheets {
    images: [Handle<Image>; FX_SHEETS.len()],
    layouts: [Handle<TextureAtlasLayout>; FX_SHEETS.len()],
}

impl FromWorld for FxSheets {
    fn from_world(world: &mut World) -> Self {
        let images = {
            let assets = world.resource::<AssetServer>();
            std::array::from_fn(|i| assets.load(FX_SHEETS[i].0))
        };
        let mut layouts = world.resource_mut::<Assets<TextureAtlasLayout>>();
        let layouts = std::array::from_fn(|i| {
            let (_, frames, size) = FX_SHEETS[i];
            layouts.add(TextureAtlasLayout::from_grid(size, frames, 1, None, None))
        });
        Self { images, layouts }
    }
}

/// Spawns one sheet-animated particle (native frame size × `scale`). The
/// passed particle's `end_size` is reinterpreted as a growth *multiplier*
/// over the lifetime (`Vec2::ONE` from [`Particle::quad`] = constant size).
fn spawn_sheet(
    commands: &mut Commands,
    sheets: &FxSheets,
    sheet: FxSheet,
    at: Vec3,
    scale: f32,
    flip_x: bool,
    particle: Particle,
) {
    let i = sheet as usize;
    let (_, frames, frame_size) = FX_SHEETS[i];
    let size = frame_size.as_vec2() * scale;
    commands.spawn((
        Sprite {
            image: sheets.images[i].clone(),
            texture_atlas: Some(TextureAtlas {
                layout: sheets.layouts[i].clone(),
                index: 0,
            }),
            custom_size: Some(size),
            flip_x,
            ..default()
        },
        Transform::from_translation(at),
        Particle {
            frames,
            start_size: size,
            end_size: size * particle.end_size,
            ..particle
        },
    ));
}

/// Floating damage number (`Text2d`): rises, drifts and fades.
#[derive(Component)]
pub struct DamageNumber {
    age: f32,
    drift_x: f32,
    color: LinearRgba,
}

/// Full-screen white flash on KO, faded over [`FLASH_SECONDS`] (real time).
#[derive(Component)]
pub struct ScreenFlash {
    age: f32,
}

/// Monotonic spawn counter fed through [`frame_hash`] — deterministic,
/// `rand`-free variation for particle angles/speeds and number drift.
#[derive(Resource, Default)]
pub struct FxCounter(u32);

impl FxCounter {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(1);
        frame_hash(self.0)
    }

    /// Uniform-ish value in `[0, 1]`.
    fn unit(&mut self) -> f32 {
        self.next() as f32 / u32::MAX as f32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

/// Previous-frame health snapshot, used to size chip-damage numbers (the
/// `Block` event does not carry a damage payload).
#[derive(Resource)]
pub struct LastHealth([i32; 2]);

impl Default for LastHealth {
    fn default() -> Self {
        Self([MAX_HEALTH; 2])
    }
}

/// Real seconds of slow motion left; `0` = inactive.
#[derive(Resource, Default)]
pub struct SlowMo {
    remaining: f32,
}

/// All despawnable FX entities (for the `OnExit(InGame)` cleanup).
type FxEntities<'w, 's> =
    Query<'w, 's, Entity, Or<(With<Particle>, With<DamageNumber>, With<ScreenFlash>)>>;

/// Watches fighter attack states and spawns the slash-arc sheet the moment a
/// move's active window starts. There is no `SimEvent` for swing activation,
/// so the tracker stores each player's previous `(state, state_frame)` sample
/// and fires on the below-to-inside transition of the active window.
#[derive(Resource, Default)]
pub struct SwingTracker {
    prev: [Option<(FighterState, u32)>; 2],
}

pub fn spawn_slash_fx(
    mut commands: Commands,
    sheets: Res<FxSheets>,
    mut tracker: ResMut<SwingTracker>,
    fighters: Query<(&Fighter, &Transform)>,
) {
    let mut seen: [Option<(FighterState, u32)>; 2] = [None; 2];
    for (f, t) in &fighters {
        if f.player >= 2 {
            continue;
        }
        seen[f.player] = Some((f.state, f.state_frame));
        let Some(mv) = attack_move_data(f.state) else {
            continue;
        };
        let already = matches!(
            tracker.prev[f.player],
            Some((state, frame)) if state == f.state && frame >= mv.active_start
        );
        if already || f.state_frame < mv.active_start || f.state_frame > mv.active_end {
            continue;
        }
        let dir = if f.facing_right { 1.0 } else { -1.0 };
        let at = t.translation.truncate() + Vec2::new(dir * 110.0, 60.0);
        // Lifetime tracks the move's active window (+a short tail).
        let lifetime = (mv.active_end - mv.active_start + 4) as f32 / 60.0;
        spawn_sheet(
            &mut commands,
            &sheets,
            FxSheet::Slash,
            at.extend(Z_SLASH),
            6.0,
            !f.facing_right,
            Particle {
                velocity: Vec2::new(dir * 80.0, 0.0),
                ..Particle::quad(Vec2::ZERO, lifetime)
            },
        );
    }
    tracker.prev = seen;
}

/// Spawns all event-driven FX: hit sparks, block glints, dust puffs, KO
/// shockwave + burst + screen flash and floating damage numbers.
pub fn spawn_event_fx(
    mut commands: Commands,
    mut events: EventReader<SimEvent>,
    mut counter: ResMut<FxCounter>,
    sheets: Res<FxSheets>,
    ui: Res<UiAssets>,
    last_health: Res<LastHealth>,
    fighters: Query<(&Fighter, &Transform)>,
) {
    // Fighter positions/health by player index.
    let mut pos = [Vec2::ZERO; 2];
    let mut health = [0i32; 2];
    let mut present = [false; 2];
    for (f, t) in &fighters {
        if f.player < 2 {
            pos[f.player] = t.translation.truncate();
            health[f.player] = f.health;
            present[f.player] = true;
        }
    }

    // At most one chip number per player per frame: the chip amount is the
    // health delta since last frame, which already sums multiple blocks.
    let mut chip_at: [Option<Vec2>; 2] = [None, None];

    for event in events.read() {
        match *event {
            SimEvent::Hit {
                player,
                damage,
                pos: contact,
            } => {
                // Burst direction: away from the attacker.
                let dir = if present[0] && present[1] {
                    (pos[player].x - pos[1 - player].x).signum()
                } else {
                    1.0
                };
                // Sheet star-burst at the contact point + a handful of the
                // old quad sparks layered behind it for motion streaks.
                spawn_sheet(
                    &mut commands,
                    &sheets,
                    FxSheet::Spark,
                    (contact + Vec2::new(0.0, 20.0)).extend(Z_SPARK),
                    5.0,
                    false,
                    Particle::quad(Vec2::ZERO, 0.25),
                );
                spawn_hit_sparks(&mut commands, &mut counter, contact, dir);
                if present[player] {
                    let (color, size) = if damage >= MOVE_FINISHER.damage {
                        (NUM_GOLD, 40.0)
                    } else {
                        (NUM_WHITE, 32.0)
                    };
                    spawn_damage_number(
                        &mut commands,
                        &mut counter,
                        &ui.font,
                        pos[player],
                        damage,
                        color,
                        size,
                    );
                }
            }
            SimEvent::Block {
                player,
                pos: contact,
            } => {
                spawn_sheet(
                    &mut commands,
                    &sheets,
                    FxSheet::Glint,
                    (contact + Vec2::new(0.0, 20.0)).extend(Z_SPARK),
                    5.0,
                    false,
                    Particle::quad(Vec2::ZERO, 0.25),
                );
                if present[player] {
                    chip_at[player] = Some(pos[player]);
                }
            }
            SimEvent::Land { player }
            | SimEvent::Dash { player }
            | SimEvent::Roll { player }
            | SimEvent::Slide { player } => {
                if present[player] {
                    let feet = pos[player] - Vec2::new(0.0, FEET_OFFSET - 12.0);
                    spawn_dust(&mut commands, &mut counter, &sheets, feet);
                }
            }
            SimEvent::Ko { player } => {
                if present[player] {
                    let at = pos[player] - Vec2::new(0.0, FEET_OFFSET - 60.0);
                    spawn_sheet(
                        &mut commands,
                        &sheets,
                        FxSheet::Shockwave,
                        at.extend(Z_SLASH),
                        6.0,
                        false,
                        Particle {
                            end_size: Vec2::splat(1.9), // grow while expanding
                            end_color: PLAIN.with_alpha(0.4),
                            ..Particle::quad(Vec2::ZERO, 0.45)
                        },
                    );
                    spawn_ko_burst(&mut commands, &mut counter, pos[player]);
                }
                commands.spawn((
                    ScreenFlash { age: 0.0 },
                    Sprite {
                        color: Color::srgba(1.0, 1.0, 1.0, FLASH_MAX_ALPHA),
                        custom_size: Some(Vec2::new(9000.0, 6000.0)),
                        ..default()
                    },
                    Transform::from_translation(Vec3::new(0.0, 0.0, Z_FLASH)),
                ));
            }
            _ => {}
        }
    }

    for player in 0..2usize {
        if let Some(at) = chip_at[player] {
            let chip = last_health.0[player] - health[player];
            if chip > 0 {
                spawn_damage_number(
                    &mut commands,
                    &mut counter,
                    &ui.font,
                    at,
                    chip,
                    NUM_GREY,
                    24.0,
                );
            }
        }
    }
}

/// Stores this frame's health for next frame's chip-damage delta. Runs right
/// after [`spawn_event_fx`].
pub fn track_health(mut last: ResMut<LastHealth>, fighters: Query<&Fighter>) {
    for f in &fighters {
        if f.player < 2 {
            last.0[f.player] = f.health;
        }
    }
}

fn spawn_particle(commands: &mut Commands, at: Vec2, z: f32, particle: Particle) {
    let rotation = if particle.oriented {
        Quat::from_rotation_z(particle.velocity.to_angle())
    } else {
        Quat::IDENTITY
    };
    commands.spawn((
        Sprite {
            color: Color::LinearRgba(particle.start_color),
            custom_size: Some(particle.start_size),
            ..default()
        },
        Transform {
            translation: at.extend(z),
            rotation,
            ..default()
        },
        particle,
    ));
}

/// A few bright yellow/white quad sparks, oriented along their velocity,
/// bursting away from the attacker behind the sheet star-burst.
fn spawn_hit_sparks(commands: &mut Commands, counter: &mut FxCounter, at: Vec2, dir: f32) {
    let count = 5 + counter.next() % 4; // 5..=8
    let base = if dir >= 0.0 {
        0.0
    } else {
        std::f32::consts::PI
    };
    for _ in 0..count {
        let angle = base + counter.range(-0.9, 0.9);
        let speed = counter.range(220.0, 520.0);
        let velocity = Vec2::from_angle(angle) * speed + Vec2::Y * counter.range(0.0, 120.0);
        let start_color = if counter.unit() > 0.5 {
            LinearRgba::new(3.0, 3.0, 2.6, 1.0) // hot white
        } else {
            LinearRgba::new(3.0, 2.2, 0.5, 1.0) // bright yellow
        };
        spawn_particle(
            commands,
            at,
            Z_SPARK,
            Particle {
                gravity: 700.0,
                start_color,
                end_color: start_color.with_alpha(0.0),
                start_size: Vec2::new(18.0, 4.0),
                end_size: Vec2::new(5.0, 1.5),
                oriented: true,
                ..Particle::quad(velocity, counter.range(0.18, 0.38))
            },
        );
    }
}

/// Sheet dust puffs at the feet (land / dash / roll / slide): one drifting
/// each way, the left one mirrored.
fn spawn_dust(commands: &mut Commands, counter: &mut FxCounter, sheets: &FxSheets, feet: Vec2) {
    for side in [-1.0f32, 1.0] {
        let velocity = Vec2::new(side * counter.range(25.0, 60.0), counter.range(10.0, 30.0));
        spawn_sheet(
            commands,
            sheets,
            FxSheet::Dust,
            (feet + Vec2::new(side * counter.range(8.0, 20.0), 0.0)).extend(Z_DUST),
            5.0,
            side < 0.0,
            Particle {
                end_size: Vec2::splat(1.4),
                ..Particle::quad(velocity, counter.range(0.35, 0.5))
            },
        );
    }
}

/// 24-quad radial burst on KO (kept from the quad era — it layers nicely
/// under the shockwave ring as debris).
fn spawn_ko_burst(commands: &mut Commands, counter: &mut FxCounter, at: Vec2) {
    for i in 0..24 {
        let angle = i as f32 * std::f32::consts::TAU / 24.0 + counter.range(-0.08, 0.08);
        let speed = counter.range(260.0, 480.0);
        spawn_particle(
            commands,
            at,
            Z_SPARK,
            Particle {
                gravity: 250.0,
                start_color: LinearRgba::new(3.0, 2.4, 0.9, 1.0),
                end_color: LinearRgba::new(2.0, 0.6, 0.1, 0.0),
                start_size: Vec2::new(20.0, 5.0),
                end_size: Vec2::new(4.0, 1.5),
                oriented: true,
                ..Particle::quad(Vec2::from_angle(angle) * speed, counter.range(0.4, 0.7))
            },
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_damage_number(
    commands: &mut Commands,
    counter: &mut FxCounter,
    font: &Handle<Font>,
    at: Vec2,
    damage: i32,
    color: LinearRgba,
    font_size: f32,
) {
    let drift_x = counter.range(-NUMBER_DRIFT_MAX, NUMBER_DRIFT_MAX);
    commands.spawn((
        DamageNumber {
            age: 0.0,
            drift_x,
            color,
        },
        Text2d::new(format!("{damage}")),
        TextFont {
            font: font.clone(),
            font_size,
            ..default()
        },
        TextColor(Color::LinearRgba(color)),
        Transform::from_translation((at + Vec2::new(0.0, 70.0)).extend(Z_TEXT)),
    ));
}

/// Integrates, fades and despawns particles (virtual time: slow-mo applies).
pub fn update_particles(
    time: Res<Time>,
    mut commands: Commands,
    mut q: Query<(Entity, &mut Particle, &mut Transform, &mut Sprite)>,
) {
    let dt = time.delta_secs();
    for (entity, mut p, mut t, mut sprite) in &mut q {
        p.age += dt;
        if p.age >= p.lifetime {
            commands.entity(entity).despawn();
            continue;
        }
        let k = (p.age / p.lifetime).clamp(0.0, 1.0);
        p.velocity.y -= p.gravity * dt;
        t.translation.x += p.velocity.x * dt;
        t.translation.y += p.velocity.y * dt;
        if p.oriented && p.velocity.length_squared() > 1.0 {
            t.rotation = Quat::from_rotation_z(p.velocity.to_angle());
        }
        if p.frames > 0
            && let Some(atlas) = sprite.texture_atlas.as_mut()
        {
            atlas.index = ((k * p.frames as f32) as u32).min(p.frames - 1) as usize;
        }
        sprite.color = Color::LinearRgba(lerp_rgba(p.start_color, p.end_color, k));
        sprite.custom_size = Some(p.start_size.lerp(p.end_size, k));
    }
}

fn lerp_rgba(a: LinearRgba, b: LinearRgba, t: f32) -> LinearRgba {
    LinearRgba {
        red: a.red + (b.red - a.red) * t,
        green: a.green + (b.green - a.green) * t,
        blue: a.blue + (b.blue - a.blue) * t,
        alpha: a.alpha + (b.alpha - a.alpha) * t,
    }
}

/// Rises 60px over 0.6s, drifts in x, fades out.
pub fn update_damage_numbers(
    time: Res<Time>,
    mut commands: Commands,
    mut q: Query<(Entity, &mut DamageNumber, &mut Transform, &mut TextColor)>,
) {
    let dt = time.delta_secs();
    for (entity, mut n, mut t, mut color) in &mut q {
        n.age += dt;
        if n.age >= NUMBER_LIFETIME {
            commands.entity(entity).despawn();
            continue;
        }
        let k = n.age / NUMBER_LIFETIME;
        t.translation.y += NUMBER_RISE / NUMBER_LIFETIME * dt;
        t.translation.x += n.drift_x * dt;
        color.0 = Color::LinearRgba(n.color.with_alpha(1.0 - k));
    }
}

/// Keeps the flash glued to the camera and fades it over 0.18s of *real*
/// time (the flash itself triggers slow-mo, which must not stretch it).
pub fn update_screen_flash(
    real: Res<Time<Real>>,
    mut commands: Commands,
    camera: Query<&Transform, (With<MainCamera>, Without<ScreenFlash>)>,
    mut q: Query<(Entity, &mut ScreenFlash, &mut Transform, &mut Sprite), Without<MainCamera>>,
) {
    let dt = real.delta_secs();
    let cam = camera
        .single()
        .map(|t| t.translation.truncate())
        .unwrap_or_default();
    for (entity, mut flash, mut t, mut sprite) in &mut q {
        flash.age += dt;
        if flash.age >= FLASH_SECONDS {
            commands.entity(entity).despawn();
            continue;
        }
        t.translation.x = cam.x;
        t.translation.y = cam.y;
        let alpha = FLASH_MAX_ALPHA * (1.0 - flash.age / FLASH_SECONDS);
        sprite.color = Color::srgba(1.0, 1.0, 1.0, alpha);
    }
}

/// Slow-mo driver. Engages on KO in local modes only; restoration is
/// deliberately belt-and-braces so the 0.35x speed can never stick:
/// - real-time countdown (works even while paused),
/// - any round-phase-change event (`RoundStart` / `Fight` / `MatchOver`),
/// - self-heal whenever inactive but the clock is still scaled,
/// - plus a hard reset in [`cleanup_fx`] on leaving `InGame`.
///
/// Runs unconditionally in `Update` (not gated on any state).
pub fn apply_slow_mo(
    real: Res<Time<Real>>,
    mode: Res<GameMode>,
    mut events: EventReader<SimEvent>,
    mut slowmo: ResMut<SlowMo>,
    mut time: ResMut<Time<Virtual>>,
) {
    let mut engage = false;
    let mut phase_change = false;
    for event in events.read() {
        match event {
            SimEvent::Ko { .. } => engage = true,
            SimEvent::RoundStart { .. } | SimEvent::Fight | SimEvent::MatchOver { .. } => {
                phase_change = true;
            }
            _ => {}
        }
    }

    if engage && *mode != GameMode::Online {
        slowmo.remaining = SLOWMO_REAL_SECONDS;
        time.set_relative_speed(SLOWMO_SPEED);
    } else if slowmo.remaining > 0.0 {
        slowmo.remaining -= real.delta_secs();
        if slowmo.remaining <= 0.0 || phase_change {
            slowmo.remaining = 0.0;
            time.set_relative_speed(1.0);
        }
    } else if time.relative_speed() != 1.0 {
        // Self-heal: nothing else in this game scales the virtual clock.
        time.set_relative_speed(1.0);
    }
}

/// `OnExit(InGame)`: despawn all FX entities and force normal speed.
pub fn cleanup_fx(
    mut commands: Commands,
    mut slowmo: ResMut<SlowMo>,
    mut last: ResMut<LastHealth>,
    mut time: ResMut<Time<Virtual>>,
    fx: FxEntities,
) {
    slowmo.remaining = 0.0;
    *last = LastHealth::default();
    time.set_relative_speed(1.0);
    for entity in &fx {
        commands.entity(entity).despawn();
    }
}
