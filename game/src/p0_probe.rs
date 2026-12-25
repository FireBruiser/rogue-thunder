//! Encounter lifecycle manager, 3D Hangar showcase spawner & P0 boot probe.
//!
//! - **Default Roguelike mode (`RoguelikeRun::active == true`)**:
//!   - In Hangar / Route Map / Upgrade phases, keeps the player's current sculpted
//!     3D aircraft gracefully flying in the sunlit sky for the live Hangar camera.
//!   - Upon entering any Route Map node, rolls & spawns the concealed encounter
//!     (`Skirmish` / `MiniBoss` / `BigBoss`), applies War Thunder Stock-to-Spaded
//!     modifications & pilot G-suit skills, and shows a brief radar-contact reveal
//!     banner announcing which hidden enemy squadron was encountered!
//!   - On room clear, triggers `RoguelikeRun::on_room_cleared` -> WT Mod Tree ->
//!     Post-Mini-Boss Aircraft Requisition -> Route Map.
//! - **`--p0-probe` mode (`enabled() == true`)**:
//!   - Preserves the exact deterministic 2 km P-40E vs P-40E head-on benchmark and
//!     all `[P0]` stdout telemetry compatible with `tools/p0/summarize_probe.py`.

use std::sync::OnceLock;
use std::time::Instant;

use bevy::prelude::*;
use openthunder::keybinds::{FIRE, FREE_LOOK, RESET, ZOOM, key_display};
use openthunder::settings::Settings;

use crate::ai::{FighterAi, NameplateFont};
use crate::aircraft::{
    Aircraft, AircraftRegistry, AircraftSpec, PlayerControlled, spawn_aircraft,
    spawn_aircraft_with_rank,
};
use crate::camera::FreeLook;
use crate::combat::Projectile;
use crate::damage::DamageModel;
use crate::flight::{Bindings, FlightSet, MouseAim};
use crate::menu::GameMenu;
use crate::pilot::CrewSkills;
use crate::roguelike::{RoguelikeRun, RoomTier, RunPhase};
use crate::spawn_menu::{PendingPlaneSwitch, SpawnState};
use crate::ui_theme::*;

static CLOCK: OnceLock<Instant> = OnceLock::new();

const DET_PLAYER_POS: Vec3 = Vec3::new(0.0, 1000.0, 1000.0);
const DET_ENEMY_POS: Vec3 = Vec3::new(80.0, 1050.0, -1000.0);
const START_SPEED_MPS: f32 = 118.0;

#[cfg(windows)]
mod process_time {
    use core::ffi::c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    impl FileTime {
        fn as_u64(self) -> u64 {
            ((self.high as u64) << 32) | self.low as u64
        }
    }

    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn GetProcessTimes(
            handle: *mut c_void,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn GetSystemTimePreciseAsFileTime(out: *mut FileTime);
    }

    pub fn age_ms() -> Option<f64> {
        unsafe {
            let zero = FileTime { low: 0, high: 0 };
            let (mut creation, mut exit, mut kernel, mut user, mut now) =
                (zero, zero, zero, zero, zero);
            if GetProcessTimes(
                GetCurrentProcess(),
                &mut creation,
                &mut exit,
                &mut kernel,
                &mut user,
            ) == 0
            {
                return None;
            }
            GetSystemTimePreciseAsFileTime(&mut now);
            Some((now.as_u64().saturating_sub(creation.as_u64()) as f64) / 10_000.0)
        }
    }
}

/// Call once at the very first line of main.
pub fn init_clock() {
    let _ = CLOCK.get_or_init(Instant::now);
    if enabled() {
        mark("PROCESS_MAIN");
    }
}

fn elapsed_ms() -> f64 {
    #[cfg(windows)]
    if let Some(age) = process_time::age_ms() {
        return age;
    }
    CLOCK
        .get()
        .map(|clock| clock.elapsed().as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

/// Process-elapsed timestamp in ms, shared with [`crate::ai`] for `[P0]` logs.
pub(crate) fn elapsed_ms_public() -> f64 {
    elapsed_ms()
}

fn mark(event: &str) {
    println!("[P0] {event} t_ms={:.1}", elapsed_ms());
}

fn arg_value(flag: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|arg| arg == flag)
        .and_then(|index| args.get(index + 1).cloned())
}

/// True when the P0 deterministic measurement probe was requested.
pub fn enabled() -> bool {
    std::env::args().any(|arg| arg == "--p0-probe")
        || std::env::var("FLIGHT_ROGUE_P0").is_ok_and(|value| value != "0" && !value.is_empty())
}

/// True when single-player Roguelike / instant combat mode is enabled.
pub fn instant_combat_enabled() -> bool {
    if enabled() {
        return true;
    }
    if std::env::args().any(|arg| arg == "--free-flight") {
        return false;
    }
    Settings::load_or_create().server.trim().is_empty()
}

pub fn windowed_requested() -> bool {
    enabled()
        || std::env::args().any(|arg| arg == "--p0-windowed")
        || std::env::var("FLIGHT_ROGUE_WINDOWED").is_ok_and(|value| value != "0")
}

fn exit_after_seconds() -> Option<f32> {
    if let Some(text) = arg_value("--p0-exit-after") {
        return text.parse::<f32>().ok().filter(|seconds| *seconds > 0.0);
    }
    if let Ok(text) = std::env::var("FLIGHT_ROGUE_P0_EXIT_AFTER") {
        return text.parse::<f32>().ok().filter(|seconds| *seconds > 0.0);
    }
    enabled().then_some(30.0)
}

/// Marker for local AI fighters stepped by [`crate::ai::FighterAiPlugin`].
#[derive(Component)]
pub struct AiControlled;

#[derive(Component)]
struct ContactRevealBanner;

#[derive(Component)]
struct ContactRevealTitle;

#[derive(Component)]
struct ContactRevealSub;

#[derive(Component)]
struct OutcomeBanner;

#[derive(Component)]
struct HintStrip;

/// Terminal outcome of the active combat encounter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EncounterOutcome {
    #[default]
    Active,
    Victory,
    Defeat,
    Crashed,
}

#[derive(Resource)]
pub struct P0State {
    initialized: bool,
    first_frame_logged: bool,
    control_logged: bool,
    summary_logged: bool,
    exit_after: Option<f32>,
    bot_entity: Option<Entity>,
    pub round: u64,
    pub wins: u32,
    pub losses: u32,
    pub outcome: EncounterOutcome,
    pub player_plane: String,
    pub enemy_plane: String,
    pub hint_timer: f32,
    pub show_hint_override: bool,
    pub reveal_timer: f32,
    pub reveal_title_zh: String,
    pub reveal_title_ascii: String,
    pub reveal_sub_zh: String,
    pub reveal_sub_ascii: String,
    pub reveal_tier: RoomTier,
    rng_state: u64,
}

impl Default for P0State {
    fn default() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x51A7_E101)
            | 1;
        Self {
            initialized: false,
            first_frame_logged: false,
            control_logged: false,
            summary_logged: false,
            exit_after: None,
            bot_entity: None,
            round: 0,
            wins: 0,
            losses: 0,
            outcome: EncounterOutcome::Active,
            player_plane: "P-40E Warhawk".to_string(),
            enemy_plane: "P-40E Warhawk".to_string(),
            hint_timer: 10.0,
            show_hint_override: false,
            reveal_timer: 0.0,
            reveal_title_zh: String::new(),
            reveal_title_ascii: String::new(),
            reveal_sub_zh: String::new(),
            reveal_sub_ascii: String::new(),
            reveal_tier: RoomTier::Skirmish,
            rng_state: seed,
        }
    }
}

impl P0State {
    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    fn rand_f32(&mut self) -> f32 {
        ((self.next_rand() >> 40) as f32) / ((1u64 << 24) as f32)
    }
}

pub struct P0Plugin;

impl Plugin for P0Plugin {
    fn build(&self, app: &mut App) {
        if !instant_combat_enabled() {
            return;
        }
        app.insert_resource(P0State {
            exit_after: exit_after_seconds(),
            ..default()
        })
        .add_systems(Startup, p0_spawn_overlay)
        .add_systems(PreUpdate, p0_bootstrap_encounter)
        .add_systems(
            Update,
            (
                p0_check_outcome,
                p0_handle_transitions.after(FlightSet),
                p0_update_overlay,
            ),
        )
        .add_systems(PostUpdate, p0_post_update);
    }
}

fn p0_spawn_overlay(mut commands: Commands) {
    // Dramatic brief radar-contact reveal banner when entering a concealed Roguelike room!
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(168.0),
                width: percent(100.0),
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            GlobalZIndex(9),
            ContactRevealBanner,
        ))
        .with_children(|wrap| {
            wrap.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(4),
                    padding: UiRect::axes(px(28), px(12)),
                    border: UiRect::all(px(2)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor::all(ACCENT_GOLD),
            ))
            .with_children(|box_n| {
                box_n.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(ACCENT_GOLD),
                    ContactRevealTitle,
                ));
                box_n.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                    ContactRevealSub,
                ));
            });
        });

    // Outcome banner (used in P0 1v1 probe mode; Roguelike uses full Debrief UI).
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: px(86.0),
            width: percent(100.0),
            justify_content: JustifyContent::Center,
            display: Display::None,
            ..default()
        },
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(24.0),
            ..default()
        },
        TextLayout::justify(Justify::Center),
        TextColor(ACCENT_GOLD),
        GlobalZIndex(8),
        OutcomeBanner,
    ));

    // Compact bottom-left controls hint strip (auto-hides after 10s, toggleable with H).
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            bottom: px(12.0),
            left: px(14.0),
            padding: UiRect::axes(px(10), px(5)),
            ..default()
        },
        BackgroundColor(HUD_PANEL_BG),
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(TEXT_SECONDARY),
        GlobalZIndex(6),
        HintStrip,
    ));
}

fn enemy_start_rotation() -> Quat {
    Quat::from_rotation_y(std::f32::consts::PI - 0.04)
}

fn pick_spec(registry: &AircraftRegistry, wanted: &str) -> Option<AircraftSpec> {
    registry
        .get(wanted)
        .or_else(|| registry.get("P-40E Warhawk"))
        .or_else(|| registry.specs.first())
        .cloned()
}

/// Spawn ONLY the player's current fighter high over the sunlit Pacific archipelago
/// so the live Hangar / Route Map / Mod Tree 3D orbit camera showcases it cleanly.
#[allow(clippy::too_many_arguments)]
fn spawn_hangar_showcase(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    registry: &AircraftRegistry,
    state: &mut P0State,
    mouse_aim: &mut MouseAim,
    free_look: &mut FreeLook,
    plane_name: &str,
) {
    let Some(spec) = pick_spec(registry, plane_name) else {
        return;
    };
    state.player_plane = spec.name.clone();
    state.outcome = EncounterOutcome::Active;
    state.bot_entity = None;

    let pos = Vec3::new(0.0, 1450.0, 0.0);
    let rot = Quat::from_rotation_y(0.35) * Quat::from_rotation_z(-0.14);
    let mut player = Aircraft::new(spec.clone());
    player.velocity = (rot * Vec3::NEG_Z) * (spec.cruise_speed * 0.9);
    player.throttle = 0.85;
    player.gear_down = false;
    let entity = spawn_aircraft(
        commands,
        meshes,
        materials,
        player,
        Transform::from_translation(pos).with_rotation(rot),
    );
    commands
        .entity(entity)
        .insert((PlayerControlled, DamageModel::new(spec.max_health)));
    mouse_aim.engage_along(rot * Vec3::NEG_Z);
    *free_look = FreeLook::default();
}

/// Spawn a live 3D airborne combat encounter (either deterministic 1v1 P-40E in
/// `--p0-probe`, or the rolled hidden `ActiveEncounter` in Roguelike mode!).
#[allow(clippy::too_many_arguments)]
fn spawn_combat_encounter(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    registry: &AircraftRegistry,
    state: &mut P0State,
    run: &mut RoguelikeRun,
    crew: &mut CrewSkills,
    mouse_aim: &mut MouseAim,
    free_look: &mut FreeLook,
    player_plane_name: &str,
    supports_cjk: bool,
) {
    let Some(mut player_spec) = pick_spec(registry, player_plane_name) else {
        warn!("No aircraft registered for encounter");
        return;
    };

    let probe_mode = enabled();
    state.round += 1;
    state.outcome = EncounterOutcome::Active;
    state.player_plane = player_spec.name.clone();
    state.hint_timer = 9.0;

    if run.active {
        run.player_plane = player_spec.name.clone();
        run.apply_upgrades_to_spec(&mut player_spec);
        run.apply_to_crew(crew);
    }

    let (player_pos, player_rot, p_spd, briefing_env) = if probe_mode {
        (DET_PLAYER_POS, Quat::IDENTITY, START_SPEED_MPS, None)
    } else if run.active {
        let enc_enemies = run
            .active_encounter
            .as_ref()
            .map(|e| e.enemies.as_slice())
            .unwrap_or(&[]);
        let env = run.briefing.evaluate_encounter(
            &player_spec,
            run.buffs.next_room_alt_bonus_m,
            enc_enemies,
            |name| pick_spec(registry, name),
        );
        (env.player_pos, env.player_rot, env.entry_speed_mps, Some(env))
    } else {
        let sep = 1850.0 + state.rand_f32() * 280.0;
        let az = state.rand_f32() * std::f32::consts::TAU;
        let base_alt = 1320.0 + state.rand_f32() * 320.0;
        let fwd = Vec3::new(az.sin(), 0.0, -az.cos()).normalize_or_zero();
        let p_pos = -fwd * (sep * 0.5) + Vec3::Y * base_alt;
        let look_pt = fwd * (sep * 0.5) + Vec3::Y * base_alt;
        let p_rot = Transform::from_translation(p_pos)
            .looking_at(look_pt, Vec3::Y)
            .rotation;
        let ps = (player_spec.cruise_speed * 0.95).clamp(100.0, 165.0);
        (p_pos, p_rot, ps, None)
    };

    let mut player = Aircraft::new(player_spec.clone());
    player.velocity = (player_rot * Vec3::NEG_Z) * p_spd;
    player.throttle = 0.92;
    player.gear_down = false;
    let mut player_dmg = DamageModel::new(player_spec.max_health);
    if run.active {
        run.apply_carryover_to_player(&mut player, &mut player_dmg);
    }
    let player_entity = spawn_aircraft(
        commands,
        meshes,
        materials,
        player,
        Transform::from_translation(player_pos).with_rotation(player_rot),
    );
    commands
        .entity(player_entity)
        .insert((PlayerControlled, player_dmg));
    mouse_aim.engage_along(player_rot * Vec3::NEG_Z);
    *free_look = FreeLook::default();

    if probe_mode {
        let enemy_spec = player_spec.clone();
        state.enemy_plane = enemy_spec.name.clone();
        let enemy_rot = enemy_start_rotation();
        let mut enemy = Aircraft::new(enemy_spec.clone());
        enemy.velocity = (enemy_rot * Vec3::NEG_Z) * START_SPEED_MPS;
        enemy.throttle = 0.9;
        enemy.gear_down = false;
        let enemy_entity = spawn_aircraft(
            commands,
            meshes,
            materials,
            enemy,
            Transform::from_translation(DET_ENEMY_POS).with_rotation(enemy_rot),
        );
        let ai_seed = 0x51A7_E101_u64.wrapping_add(state.round * 7919);
        commands.entity(enemy_entity).insert((
            AiControlled,
            FighterAi::new(enemy_spec.name.clone(), ai_seed, true),
        ));
        state.bot_entity = Some(enemy_entity);

        if state.round == 1 {
            let separation = player_pos.distance(DET_ENEMY_POS);
            mark("ENCOUNTER_LIVE");
            println!(
                "[P0] ENCOUNTER_SUMMARY separation_m={:.0} player_alt_m={:.0} enemy_alt_m={:.0} plane={}",
                separation, player_pos.y, DET_ENEMY_POS.y, state.player_plane
            );
        }
    } else if let Some(enc) = run.active_encounter.clone() {
        state.reveal_timer = 4.2;
        state.reveal_title_zh = format!("目视识别敌情 · {}", enc.title_zh);
        state.reveal_title_ascii = format!("CONTACT: {}", enc.title_ascii);
        state.reveal_sub_zh = enc.subtitle_zh.clone();
        state.reveal_sub_ascii = enc.subtitle_ascii.clone();
        state.reveal_tier = enc.tier;

        state.enemy_plane = enc
            .enemies
            .iter()
            .map(|e| e.callsign_zh.as_str())
            .collect::<Vec<_>>()
            .join(" + ");

        for (idx, slot) in enc.enemies.iter().enumerate() {
            let Some(mut enemy_spec) = pick_spec(registry, slot.plane_name) else {
                continue;
            };
            enemy_spec.max_health *= slot.hp_mult;
            enemy_spec.max_power *= slot.power_mult;
            enemy_spec.static_thrust *= slot.power_mult;
            enemy_spec.roll_rate *= slot.roll_mult;
            let spread_m = slot.gun_spread_mult();
            let eff_dmg_m = slot.effective_gun_damage_mult(&enemy_spec);
            for g in &mut enemy_spec.guns {
                g.damage *= eff_dmg_m;
                g.spread *= spread_m;
            }

            let (e_pos, e_rot, es) = if let Some(ref env) = briefing_env {
                if let Some(est) = env.enemies.get(idx) {
                    (est.pos, est.rot, est.speed_mps)
                } else {
                    (
                        env.enemy_airfield,
                        Transform::from_translation(env.enemy_airfield)
                            .looking_at(player_pos, Vec3::Y)
                            .rotation,
                        (enemy_spec.cruise_speed * 0.94).clamp(92.0, 152.0),
                    )
                }
            } else {
                let p = Vec3::new(slot.lateral_m, 1320.0 + slot.alt_offset_m, -1000.0 - slot.stagger_m);
                let r = Transform::from_translation(p)
                    .looking_at(player_pos + Vec3::X * (35.0 * (idx as f32 + 1.0)), Vec3::Y)
                    .rotation
                    * Quat::from_rotation_y(if idx % 2 == 0 { 0.45 } else { -0.45 });
                (p, r, (enemy_spec.cruise_speed * 0.94).clamp(92.0, 152.0))
            };
            let mut enemy = Aircraft::new(enemy_spec.clone());
            enemy.velocity = (e_rot * Vec3::NEG_Z) * es;
            enemy.throttle = 0.92;
            enemy.gear_down = false;

            let enemy_entity = spawn_aircraft_with_rank(
                commands,
                meshes,
                materials,
                enemy,
                Transform::from_translation(e_pos).with_rotation(e_rot),
                slot.rank,
            );
            let ai_seed = (state.next_rand() ^ ((idx as u64 + 1) * 9973)) | 1;
            let params = slot.ai_params(&enemy_spec.name);
            let callsign = if supports_cjk {
                slot.callsign_zh.clone()
            } else {
                slot.callsign_ascii.clone()
            };
            commands.entity(enemy_entity).insert((
                AiControlled,
                FighterAi::with_params(callsign, ai_seed, false, params),
            ));
            state.bot_entity = Some(enemy_entity);
        }
    }
}

/// Initial frame-0 bootstrap:
/// - In `--p0-probe`: immediately spawns deterministic 1v1 combat (`BOOT_READY < 1s`).
/// - In Roguelike mode: immediately spawns the player's 3D fighter for the live Hangar showcase!
#[allow(clippy::too_many_arguments)]
fn p0_bootstrap_encounter(
    mut commands: Commands,
    mut state: ResMut<P0State>,
    mut run: ResMut<RoguelikeRun>,
    mut crew: ResMut<CrewSkills>,
    font: Res<NameplateFont>,
    registry: Res<AircraftRegistry>,
    mut spawn_state: ResMut<SpawnState>,
    mut mouse_aim: ResMut<MouseAim>,
    mut free_look: ResMut<FreeLook>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if state.initialized {
        return;
    }
    state.initialized = true;
    spawn_state.choosing = false;

    let wanted = arg_value("--plane").unwrap_or_else(|| {
        if enabled() {
            "P-40E Warhawk".to_string()
        } else {
            run.player_plane.clone()
        }
    });

    if run.active && run.phase != RunPhase::InCombat {
        spawn_hangar_showcase(
            &mut commands,
            &mut meshes,
            &mut materials,
            &registry,
            &mut state,
            &mut mouse_aim,
            &mut free_look,
            &wanted,
        );
    } else {
        spawn_combat_encounter(
            &mut commands,
            &mut meshes,
            &mut materials,
            &registry,
            &mut state,
            &mut run,
            &mut crew,
            &mut mouse_aim,
            &mut free_look,
            &wanted,
            font.supports_cjk,
        );
    }
}

fn is_aircraft_destroyed(ac: &Aircraft, dmg: &DamageModel) -> bool {
    dmg.is_out_of_action() || ac.on_ground
}

/// Step fire damage, active unrecoverable bailouts (spawning 3D parachutes!),
/// manual player [J] bailout, and detect authentic room victory / player defeat!
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn p0_check_outcome(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    ground: Option<Res<crate::world::Ground>>,
    assist: Option<Res<crate::pilot_assist::PilotAssistState>>,
    mut state: ResMut<P0State>,
    mut run: ResMut<RoguelikeRun>,
    mut feedback: Option<ResMut<crate::combat::CombatFeedback>>,
    mut vfx: Option<ResMut<crate::vfx::VfxQueue>>,
    mut death_replay: Option<ResMut<crate::death_replay::DeathReplayState>>,
    mut player_q: Query<
        (&Aircraft, &mut DamageModel, &Transform),
        (With<PlayerControlled>, Without<AiControlled>),
    >,
    mut enemy_q: Query<
        (Entity, &Aircraft, &mut DamageModel, &Transform, &mut FighterAi),
        (With<AiControlled>, Without<PlayerControlled>),
    >,
) {
    let dt = time.delta_secs();
    if state.hint_timer > 0.0 {
        state.hint_timer = (state.hint_timer - dt).max(0.0);
    }
    if state.reveal_timer > 0.0 {
        state.reveal_timer = (state.reveal_timer - dt).max(0.0);
    }
    if keys.just_pressed(KeyCode::KeyH) && (!run.active || run.phase == RunPhase::InCombat) {
        state.show_hint_override = !state.show_hint_override;
    }

    if !state.initialized || state.outcome != EncounterOutcome::Active {
        return;
    }
    if run.active && run.phase != RunPhase::InCombat {
        return;
    }

    // 1. Step every enemy's fire propagation & physical unrecoverable-flight active bailout!
    // Merely clipping a wing or knocking out an engine is NOT an instant win — enemies
    // either get pilot-sniped, structurally destroyed, crash, or actively bail out with a
    // visible 3D parachute when their plane can no longer pull up or sustain flight!
    let mut total_enemies = 0usize;
    let mut all_down = true;
    for (_e_ent, e_ac, mut e_dmg, e_tf, mut e_ai) in &mut enemy_q {
        total_enemies += 1;
        let terrain_y = ground
            .as_deref()
            .map_or(0.0, |g| g.height_at(e_tf.translation.x, e_tf.translation.z));
        let freshly_bailed = e_dmg.step_survival_and_bailout(e_tf, e_ac, terrain_y, dt, true);
        if freshly_bailed {
            if let Some(ref mut v) = vfx {
                v.push_parachute(e_tf.translation, e_ac.velocity);
            }
            if let Some(ref mut fb) = feedback {
                fb.bailout_toast_timer = 2.6;
                fb.bailout_reason = e_dmg.bailout_reason;
            }
        }
        if !e_ai.downed && (e_dmg.is_out_of_action() || e_ac.on_ground) {
            e_ai.downed = true;
            e_ai.planned = None;
            if e_ac.on_ground && !e_dmg.bailed_out {
                if let Some(ref mut v) = vfx {
                    v.push_explosion(e_tf.translation, 1.35);
                }
            }
        }
        if !e_ai.downed {
            all_down = false;
        }
    }

    // 2. Step player fire damage, physical unrecoverable-flight bailout (identical to AI!), and [J] manual bailout!
    let Ok((p_ac, mut p_dmg, p_tf)) = player_q.single_mut() else {
        return;
    };
    let p_terrain = ground
        .as_deref()
        .map_or(0.0, |g| g.height_at(p_tf.translation.x, p_tf.translation.z));
    let _autopilot_on = assist.as_deref().is_some_and(|a| a.is_autopilot());
    let player_auto_bailed =
        p_dmg.step_survival_and_bailout(p_tf, p_ac, p_terrain, dt, true);
    let player_manual_bailed = keys.just_pressed(KeyCode::KeyJ) && p_dmg.trigger_manual_bailout();
    if player_auto_bailed || player_manual_bailed {
        if let Some(ref mut v) = vfx {
            v.push_parachute(p_tf.translation, p_ac.velocity);
        }
    }

    if is_aircraft_destroyed(p_ac, &p_dmg) {
        state.outcome = if p_ac.on_ground && p_dmg.overall_integrity() > 0.55 && !p_dmg.is_pilot_dead() {
            EncounterOutcome::Crashed
        } else {
            EncounterOutcome::Defeat
        };
        state.losses += 1;
        if !p_dmg.bailed_out && !p_dmg.is_pilot_dead() {
            if let Some(ref mut v) = vfx {
                v.push_explosion(p_tf.translation, 1.5);
            }
        }
        if run.active {
            run.defeat_cause = if p_dmg.is_pilot_dead() {
                "飞行员阵亡 · 座机失控".into()
            } else if p_dmg.bailed_out {
                format!("被迫跳伞撤离 ({})", p_dmg.bailout_reason.label_zh())
            } else if p_ac.on_ground {
                "座机触地坠毁".into()
            } else {
                "座机凌空解体".into()
            };
            let killer_ent = feedback.as_deref().and_then(|fb| fb.last_player_attacker);
            let killer_name = killer_ent
                .and_then(|ke| enemy_q.get(ke).ok())
                .map(|(_, _, _, _, ai)| ai.callsign.clone())
                .or_else(|| {
                    enemy_q
                        .iter()
                        .filter(|(_, _, _, _, ai)| !ai.downed)
                        .min_by(|a, b| {
                            a.3.translation
                                .distance_squared(p_tf.translation)
                                .total_cmp(&b.3.translation.distance_squared(p_tf.translation))
                        })
                        .map(|(_, _, _, _, ai)| ai.callsign.clone())
                })
                .unwrap_or_else(|| "敌方王牌机".into());
            if let Some(ref mut dr) = death_replay {
                dr.begin_death_replay(
                    killer_ent,
                    killer_name,
                    p_tf.translation,
                    run.defeat_cause.clone(),
                    run.seed ^ state.round.wrapping_mul(7919),
                );
                run.phase = RunPhase::DeathReplay;
            } else {
                run.phase = RunPhase::RunDefeat;
            }
        }
        return;
    }

    if total_enemies > 0 && all_down {
        state.outcome = EncounterOutcome::Victory;
        state.wins += 1;
        if run.active {
            run.on_room_cleared(p_ac, &p_dmg, total_enemies as u32);
        }
    }
}

/// Bundled spawn/despawn resources keeping `p0_handle_transitions` well under
/// Bevy's 16-parameter system limit.
#[derive(bevy::ecs::system::SystemParam)]
struct EncounterSpawner<'w, 's> {
    commands: Commands<'w, 's>,
    registry: Res<'w, AircraftRegistry>,
    font: Res<'w, NameplateFont>,
    assist: Option<ResMut<'w, crate::pilot_assist::PilotAssistState>>,
    death_replay: Option<ResMut<'w, crate::death_replay::DeathReplayState>>,
    feedback: Option<ResMut<'w, crate::combat::CombatFeedback>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    existing_aircraft: Query<'w, 's, Entity, Or<(With<PlayerControlled>, With<AiControlled>)>>,
    existing_projectiles: Query<'w, 's, Entity, With<Projectile>>,
}

/// Handle combat launches from Route Map, Hangar showcase plane refreshes,
/// and instant rematches in `--p0-probe` / non-Roguelike mode.
#[allow(clippy::too_many_arguments)]
fn p0_handle_transitions(
    mut spawner: EncounterSpawner,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    bindings: Res<Bindings>,
    menu: Res<GameMenu>,
    spawn_state: Res<SpawnState>,
    mut pending_switch: ResMut<PendingPlaneSwitch>,
    mut state: ResMut<P0State>,
    mut run: ResMut<RoguelikeRun>,
    mut crew: ResMut<CrewSkills>,
    mut mouse_aim: ResMut<MouseAim>,
    mut free_look: ResMut<FreeLook>,
) {
    // 1. Launch combat encounter from Pre-Combat Briefing!
    if run.active && run.pending_launch_encounter {
        run.pending_launch_encounter = false;
        if let Some(ref mut a) = spawner.assist {
            a.reset_brain();
        }
        if let Some(ref mut dr) = spawner.death_replay {
            dr.reset_for_new_combat();
        }
        if let Some(ref mut fb) = spawner.feedback {
            fb.last_player_attacker = None;
        }
        for e in &spawner.existing_aircraft {
            spawner.commands.entity(e).despawn();
        }
        for p in &spawner.existing_projectiles {
            spawner.commands.entity(p).despawn();
        }
        let plane = run.player_plane.clone();
        spawn_combat_encounter(
            &mut spawner.commands,
            &mut spawner.meshes,
            &mut spawner.materials,
            &spawner.registry,
            &mut state,
            &mut run,
            &mut crew,
            &mut mouse_aim,
            &mut free_look,
            &plane,
            spawner.font.supports_cjk,
        );
        return;
    }

    // 2. Refresh 3D Hangar showcase fighter when switching planes or returning to Hangar/Map!
    if run.active && run.pending_hangar_refresh {
        run.pending_hangar_refresh = false;
        for e in &spawner.existing_aircraft {
            spawner.commands.entity(e).despawn();
        }
        for p in &spawner.existing_projectiles {
            spawner.commands.entity(p).despawn();
        }
        let plane = run.player_plane.clone();
        spawn_hangar_showcase(
            &mut spawner.commands,
            &mut spawner.meshes,
            &mut spawner.materials,
            &spawner.registry,
            &mut state,
            &mut mouse_aim,
            &mut free_look,
            &plane,
        );
        return;
    }

    // 3. Classic P0 / non-Roguelike rematch or plane switch (`R` / `Enter` / SpawnMenu).
    if run.active {
        return;
    }
    let switched_plane = pending_switch.0.take();
    let restart_requested = !menu.open
        && !spawn_state.choosing
        && (bindings.just_pressed(&keys, &mouse, RESET)
            || (state.outcome != EncounterOutcome::Active && keys.just_pressed(KeyCode::Enter)));

    if switched_plane.is_none() && !restart_requested {
        return;
    }

    let next_plane = switched_plane.unwrap_or_else(|| state.player_plane.clone());
    for e in &spawner.existing_aircraft {
        spawner.commands.entity(e).despawn();
    }
    for p in &spawner.existing_projectiles {
        spawner.commands.entity(p).despawn();
    }
    spawn_combat_encounter(
        &mut spawner.commands,
        &mut spawner.meshes,
        &mut spawner.materials,
        &spawner.registry,
        &mut state,
        &mut run,
        &mut crew,
        &mut mouse_aim,
        &mut free_look,
        &next_plane,
        spawner.font.supports_cjk,
    );
}

#[allow(clippy::type_complexity)]
fn p0_update_overlay(
    font: Res<NameplateFont>,
    bindings: Res<Bindings>,
    state: Res<P0State>,
    run: Res<RoguelikeRun>,
    mut reveal_root: Query<
        &mut Node,
        (With<ContactRevealBanner>, Without<OutcomeBanner>, Without<HintStrip>),
    >,
    mut reveal_title: Query<
        (&mut Text, &mut TextFont, &mut TextColor),
        (
            With<ContactRevealTitle>,
            Without<ContactRevealSub>,
            Without<OutcomeBanner>,
            Without<HintStrip>,
        ),
    >,
    mut reveal_sub: Query<
        (&mut Text, &mut TextFont),
        (
            With<ContactRevealSub>,
            Without<ContactRevealTitle>,
            Without<OutcomeBanner>,
            Without<HintStrip>,
        ),
    >,
    mut banner: Query<
        (&mut Text, &mut TextFont, &mut TextColor, &mut Node),
        (
            With<OutcomeBanner>,
            Without<ContactRevealBanner>,
            Without<ContactRevealTitle>,
            Without<ContactRevealSub>,
            Without<HintStrip>,
        ),
    >,
    mut hint: Query<
        (&mut Text, &mut TextFont, &mut Node),
        (
            With<HintStrip>,
            Without<ContactRevealBanner>,
            Without<ContactRevealTitle>,
            Without<ContactRevealSub>,
            Without<OutcomeBanner>,
        ),
    >,
) {
    let cjk = font.supports_cjk;
    let in_combat = !run.active || run.phase == RunPhase::InCombat;

    // 1. Brief Contact Reveal Banner (shows which hidden enemy squadron appeared!)
    if let Ok(mut node) = reveal_root.single_mut() {
        let show = in_combat && state.reveal_timer > 0.0 && state.outcome == EncounterOutcome::Active;
        node.display = if show { Display::Flex } else { Display::None };
        if show {
            let col = match state.reveal_tier {
                RoomTier::Skirmish => ACCENT_CYAN,
                RoomTier::Event => ACCENT_ORANGE,
                RoomTier::MiniBoss => ACCENT_GOLD,
                RoomTier::BigBoss => ACCENT_CRIMSON,
                RoomTier::RepairHangar => ACCENT_GREEN,
                RoomTier::BlackMarket => ACCENT_GOLD,
            };
            if let Ok((mut t, mut tf, mut tc)) = reveal_title.single_mut() {
                if tf.font != font.source {
                    tf.font = font.source.clone();
                }
                **t = if cjk {
                    state.reveal_title_zh.clone()
                } else {
                    state.reveal_title_ascii.clone()
                };
                *tc = TextColor(col);
            }
            if let Ok((mut t, mut tf)) = reveal_sub.single_mut() {
                if tf.font != font.source {
                    tf.font = font.source.clone();
                }
                **t = if cjk {
                    state.reveal_sub_zh.clone()
                } else {
                    state.reveal_sub_ascii.clone()
                };
            }
        }
    }

    // 2. Controls hint strip (auto-hides after 9s, toggle with H)
    if let Ok((mut text, mut tf, mut node)) = hint.single_mut() {
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        let show_hint = in_combat
            && state.outcome == EncounterOutcome::Active
            && (state.hint_timer > 0.0 || state.show_hint_override);
        if show_hint {
            node.display = Display::Flex;
            let fire_k = key_display(bindings.name(FIRE));
            let look_k = key_display(bindings.name(FREE_LOOK));
            let zoom_k = key_display(bindings.name(ZOOM));
            **text = if cjk {
                format!(
                    "操控: 鼠标瞄准 | W/S俯仰 A/D滚转 Shift加力 | {look_k}自由视角 | {zoom_k}缩放 | {fire_k}开火 | Tab切换AI | M静音 | H提示 | Esc暂停"
                )
            } else {
                format!(
                    "Mouse: aim | W/S pitch A/D roll Shift WEP | {look_k} free-look | {zoom_k} zoom | {fire_k} fire | Tab AI | M mute | H hints | Esc pause"
                )
            };
        } else {
            node.display = Display::None;
        }
    }

    // 3. Outcome banner (only for non-Roguelike P0 probe; Roguelike has full Debrief UI)
    if let Ok((mut text, mut tf, mut color, mut node)) = banner.single_mut() {
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        if run.active || state.outcome == EncounterOutcome::Active {
            node.display = Display::None;
        } else {
            node.display = Display::Flex;
            match state.outcome {
                EncounterOutcome::Victory => {
                    *color = TextColor(ACCENT_GREEN);
                    **text = if cjk {
                        format!("击落敌机 [{}]！  按 R 或 Enter 立刻重开", state.enemy_plane)
                    } else {
                        format!("VICTORY! Downed [{}] - Press R or Enter", state.enemy_plane)
                    };
                }
                EncounterOutcome::Defeat => {
                    *color = TextColor(ACCENT_RED);
                    **text = if cjk {
                        format!("本机被击落！按 R 或 Enter 秒速重开")
                    } else {
                        "SHOT DOWN! Press R or Enter to rematch".into()
                    };
                }
                EncounterOutcome::Crashed => {
                    *color = TextColor(ACCENT_ORANGE);
                    **text = if cjk {
                        "本机坠毁！按 R 或 Enter 秒速重开".into()
                    } else {
                        "CRASHED! Press R or Enter to rematch".into()
                    };
                }
                EncounterOutcome::Active => {}
            }
        }
    }
}

fn p0_post_update(
    mut state: ResMut<P0State>,
    player: Query<(&Aircraft, &Transform), With<PlayerControlled>>,
    bots: Query<&FighterAi, With<AiControlled>>,
    time: Res<Time>,
    real_time: Res<Time<Real>>,
) {
    let elapsed_s = if enabled() {
        time.elapsed_secs()
    } else {
        real_time.elapsed_secs()
    };
    if enabled() {
        if state.initialized && !state.first_frame_logged && player.single().is_ok() {
            state.first_frame_logged = true;
            mark("FIRST_FRAME");
        }
        if state.initialized
            && !state.control_logged
            && player.single().is_ok()
            && bots.single().is_ok()
        {
            state.control_logged = true;
            mark("CONTROL_ARMED");
            println!(
                "[P0] BOOT_READY total_ms={:.1} (process main -> controllable graybox encounter)",
                elapsed_ms()
            );
        }
        if !state.summary_logged && elapsed_s >= 2.0 {
            state.summary_logged = true;
            if let Ok((aircraft, transform)) = player.single() {
                println!(
                    "[P0] HEARTBEAT t_ms={:.1} ias_kmh={:.0} alt_m={:.0} throttle={:.2} g={:.2}",
                    elapsed_ms(),
                    aircraft.ias * 3.6,
                    transform.translation.y,
                    aircraft.throttle,
                    aircraft.g_load
                );
            }
        }
    }
    if let Some(exit_after) = state.exit_after {
        if elapsed_s >= exit_after {
            if enabled() {
                println!(
                    "[P0] EXIT t_ms={:.1} reason=auto_exit_after_{:.1}s",
                    elapsed_ms(),
                    exit_after
                );
            }
            std::process::exit(0);
        }
    }
}
