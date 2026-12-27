//! Encounter lifecycle manager, 3D Hangar showcase spawner & P0 boot probe.
//!
//! - **Default Roguelike mode (`RoguelikeRun::active == true`)**:
//!   - In Hangar / Route Map / Upgrade phases, keeps the player's current sculpted
//!     3D aircraft gracefully flying in the sunlit sky for the live Hangar camera.
//!   - Combat spawns use the selected briefing, aircraft upgrades and pilot skills.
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
use crate::roguelike::{RoguelikeRun, RunPhase};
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

/// Pending mid-air Martin-Baker ejection hot-swap request.
#[derive(Clone, Debug)]
pub struct HotSwapRequest {
    pub eject_pos: Vec3,
    pub eject_vel: Vec3,
    pub lost_plane: String,
    pub next_plane: String,
    pub remaining_reserves: usize,
}

#[derive(Resource)]
pub struct P0State {
    initialized: bool,
    first_frame_logged: bool,
    control_logged: bool,
    summary_logged: bool,
    exit_after: Option<f32>,
    pub(crate) bot_entity: Option<Entity>,
    pub round: u64,
    pub wins: u32,
    pub losses: u32,
    pub outcome: EncounterOutcome,
    pub player_plane: String,
    pub enemy_plane: String,
    pub hint_timer: f32,
    pub bailout_hold: f32,
    pub show_hint_override: bool,
    pub pending_hot_swap: Option<HotSwapRequest>,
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
            bailout_hold: 0.0,
            show_hint_override: false,
            pending_hot_swap: None,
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

#[path = "boss_intro.rs"]
pub(crate) mod boss_intro;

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
                // Resolve the old formation before transitions queue the replacement
                // entities. Never score a just-restarted run against the old wreck.
                p0_check_outcome
                    .after(FlightSet)
                    .after(crate::combat::decay_feedback)
                    .before(crate::roguelike_ui::PreparePage)
                    .before(p0_handle_transitions),
                p0_handle_transitions.after(FlightSet).after(crate::menu::toggle_menu)
                    .after(crate::roguelike_ui::PreparePage),
                boss_intro::animate
                    .after(p0_handle_transitions)
                    .before(crate::camera::CameraSet),
                p0_update_overlay,
            ),
        )
        .add_systems(PostUpdate, p0_post_update);
    }
}

fn p0_spawn_overlay(mut commands: Commands) {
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

    // Keep the controls card above the damage view, out of the central field of fire.
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(vh(1.85), vh(1.3)),
            border: UiRect::left(px(4.)),
            ..default()
        },
        crate::hud::instruments::Dock(15., -178., 255., 170.),
        crate::hud::instruments::PointSize(14.),
        BorderColor::all(RED),
        BackgroundColor(HUD_PANEL_BG),
        crate::hud::instruments::ink_shadow(),
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(14.0),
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
    ground: Option<&crate::world::Ground>,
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

    let ground_floor = ground.as_deref().map_or(0.0, |g| g.safe_combat_floor());
    let pos = Vec3::new(0.0, (ground_floor + 680.0).max(1450.0), 0.0);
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
    ground: Option<&crate::world::Ground>,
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
    state.bailout_hold = 0.0;
    state.bot_entity = None;

    if run.active {
        run.player_plane = player_spec.name.clone();
        run.apply_upgrades_to_spec(&mut player_spec);
        run.apply_to_crew(crew);
    }

    let ground_floor = ground.map_or(0.0, |g| g.safe_combat_floor());
    let (player_pos, player_rot, p_spd, briefing_env) = if probe_mode {
        (DET_PLAYER_POS, Quat::IDENTITY, START_SPEED_MPS, None)
    } else if run.active {
        let min_alt = (ground_floor + 360.0).max(420.0);
        if run.briefing.base_alt_m < min_alt {
            run.briefing.base_alt_m = min_alt;
        }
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
        let base_alt = (ground_floor + 850.0).max(1320.0) + state.rand_f32() * 320.0;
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
            let mark = idx == 0 && run.objective == crate::roguelike::Objective::Intercept;
            let callsign = if mark && supports_cjk {
                format!("★ 长机 {}", openthunder::planes::display_name(slot.plane_name, true))
            } else if mark {
                format!("* LEAD {}", slot.plane_name)
            } else if supports_cjk {
                slot.callsign_zh.clone()
            } else {
                slot.callsign_ascii.clone()
            };
            commands.entity(enemy_entity).insert((
                AiControlled,
                FighterAi::with_params(callsign, ai_seed, false, params),
            ));
            if idx == 0 { state.bot_entity = Some(enemy_entity); }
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
    ground: Option<Res<crate::world::Ground>>,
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
            ground.as_deref(),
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
            ground.as_deref(),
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
    dmg.is_out_of_action() || (ac.on_ground && !dmg.invulnerable)
}

/// Step fire damage, active unrecoverable bailouts (spawning 3D parachutes!),
/// manual player [J] bailout, and detect authentic room victory / player defeat!
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn p0_check_outcome(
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
    if keys.just_pressed(KeyCode::KeyH) && (!run.active || run.phase == RunPhase::InCombat) {
        state.show_hint_override = !state.show_hint_override;
    }

    if !state.initialized || (run.active && (run.phase != RunPhase::InCombat || run.pending_launch_encounter)) {
        return;
    }
    // The outcome is final even if the player touches the ground during the fly-out.
    // Keep the camera and HUD live until the very same notice shown on screen expires.
    let showing_kill = |fb: &crate::combat::CombatFeedback| {
        fb.kill_notice.remaining > 0. || fb.kill_notice.just_expired
    };
    if let Some(kills) = run.pending_victory {
        if !feedback.as_deref().is_some_and(showing_kill)
            && let Ok((player, damage, _)) = player_q.single()
        {
            run.pending_victory = None;
            run.on_room_cleared(player, damage, kills);
        }
        return;
    }
    if state.outcome != EncounterOutcome::Active { return; }

    // 1. Step every enemy's fire propagation & physical unrecoverable-flight active bailout!
    // Merely clipping a wing or knocking out an engine is NOT an instant win — enemies
    // either get pilot-sniped, structurally destroyed, crash, or actively bail out with a
    // visible 3D parachute when their plane can no longer pull up or sustain flight!
    let Ok((p_ac, mut p_dmg, p_tf)) = player_q.single_mut() else { return };
    let mut total_enemies = 0usize;
    let mut kills = 0;
    let mut leader_down = false;
    let mut nearest = f32::INFINITY;
    for (e_ent, e_ac, mut e_dmg, e_tf, mut e_ai) in &mut enemy_q {
        total_enemies += 1;
        let terrain_y = ground
            .as_deref()
            .map_or(0.0, |g| g.height_at(e_tf.translation.x, e_tf.translation.z));
        let freshly_bailed = !run.time_stopped() && e_dmg.step_survival_and_bailout(e_tf, e_ac, terrain_y, dt, true);
        if freshly_bailed {
            if let Some(ref mut v) = vfx {
                v.push_parachute(e_tf.translation, e_ac.velocity);
            }
            if let Some(ref mut fb) = feedback {
                fb.bailout_toast_timer = crate::combat::BAILOUT_SECS;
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
        if e_ai.downed {
            // AI, impact and forced bailouts can each be first to report a downing.
            if run.active && let Some(fb) = feedback.as_deref_mut() {
                fb.confirm_kill(e_ent, &e_dmg, run.inventory.pilot, &p_ac.spec.name);
            }
            kills += 1;
            leader_down |= state.bot_entity == Some(e_ent);
        } else {
            nearest = nearest.min(e_tf.translation.distance(p_tf.translation));
        }
    }

    // 2. Step player fire damage, physical unrecoverable-flight bailout (identical to AI!), and [J] manual bailout!
    let p_terrain = ground
        .as_deref()
        .map_or(0.0, |g| g.height_at(p_tf.translation.x, p_tf.translation.z));
    let _autopilot_on = assist.as_deref().is_some_and(|a| a.is_autopilot());
    let player_auto_bailed =
        p_dmg.step_survival_and_bailout(p_tf, p_ac, p_terrain, dt, true);
    state.bailout_hold = if keys.pressed(KeyCode::KeyJ) && dt > 0.0 {
        state.bailout_hold + dt
    } else { 0.0 };
    let bailout_requested = if run.active { state.bailout_hold >= 1.0 } else { keys.just_pressed(KeyCode::KeyJ) };
    let player_manual_bailed = bailout_requested && p_dmg.trigger_manual_bailout();
    if player_auto_bailed || player_manual_bailed {
        if let Some(ref mut v) = vfx {
            v.push_parachute(p_tf.translation, p_ac.velocity);
        }
    }

    if is_aircraft_destroyed(p_ac, &p_dmg) {
        // Martin-Baker ejection ace: instead of ending the run, rocket-eject and
        // seamlessly hot-swap mid-air into the best surviving reserve aircraft!
        if run.active
            && state.pending_hot_swap.is_none()
            && let Some((lost_plane, next_plane, remaining_reserves)) =
                run.martin_baker_hot_swap(p_ac)
        {
            p_dmg.invulnerable = true;
            if let Some(ref mut v) = vfx {
                v.push_explosion(p_tf.translation, 1.65);
                if !p_dmg.bailed_out {
                    v.push_parachute(p_tf.translation, p_ac.velocity);
                }
            }
            state.bailout_hold = 0.0;
            state.pending_hot_swap = Some(HotSwapRequest {
                eject_pos: p_tf.translation,
                eject_vel: p_ac.velocity,
                lost_plane,
                next_plane,
                remaining_reserves,
            });
            return;
        }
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
            run.finish_pod(p_ac);
            run.defeat_cause = if player_manual_bailed {
                "主动跳伞撤离".into()
            } else if p_dmg.is_pilot_dead() {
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

    if run.objective.complete(kills, total_enemies, leader_down, nearest) {
        state.outcome = EncounterOutcome::Victory;
        state.wins += 1;
        if run.active {
            if feedback.as_deref().is_some_and(showing_kill) {
                run.pending_victory = Some(kills as u32);
                p_dmg.invulnerable = true;
            } else {
                // A breakaway may finish well after the last kill has disappeared.
                run.on_room_cleared(p_ac, &p_dmg, kills as u32);
            }
        }
    }
}

/// Bundled spawn/despawn resources keeping `p0_handle_transitions` well under
/// Bevy's 16-parameter system limit.
#[derive(bevy::ecs::system::SystemParam)]
struct EncounterSpawner<'w, 's> {
    commands: Commands<'w, 's>,
    registry: Res<'w, AircraftRegistry>,
    ground: Option<Res<'w, crate::world::Ground>>,
    font: Res<'w, NameplateFont>,
    assist: Option<ResMut<'w, crate::pilot_assist::PilotAssistState>>,
    death_replay: Option<ResMut<'w, crate::death_replay::DeathReplayState>>,
    feedback: Option<ResMut<'w, crate::combat::CombatFeedback>>,
    vfx: Option<ResMut<'w, crate::vfx::VfxQueue>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    existing_aircraft: Query<
        'w,
        's,
        (
            Entity,
            Has<PlayerControlled>,
            &'static Transform,
            Option<&'static FighterAi>,
        ),
        Or<(With<PlayerControlled>, With<AiControlled>)>,
    >,
    existing_projectiles: Query<'w, 's, (Entity, &'static Transform), With<Projectile>>,
}

/// Handle combat launches from Route Map, Hangar showcase plane refreshes,
/// Martin-Baker mid-air ejection hot-swaps, and instant rematches.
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
    // 0. Martin-Baker mid-air ejection hot-swap: keep all enemies intact & drop in the reserve plane!
    if run.active && let Some(req) = state.pending_hot_swap.take() {
        let mut nearest_enemy: Option<Vec3> = None;
        let mut nearest_sq = f32::INFINITY;
        for (e, is_player, tf, ai) in &spawner.existing_aircraft {
            if is_player {
                spawner.commands.entity(e).despawn();
            } else if ai.is_some_and(|a| !a.downed) {
                let dsq = tf.translation.distance_squared(req.eject_pos);
                if dsq < nearest_sq {
                    nearest_sq = dsq;
                    nearest_enemy = Some(tf.translation);
                }
            }
        }
        let away = nearest_enemy
            .map(|ep| {
                let mut v = req.eject_pos - ep;
                v.y = 0.0;
                v.normalize_or(Vec3::Z)
            })
            .unwrap_or_else(|| {
                let mut v = -req.eject_vel;
                v.y = 0.0;
                v.normalize_or(Vec3::Z)
            });
        let raw_arrive = req.eject_pos + away * 240.0 + Vec3::Y * 320.0;
        let terrain_y = spawner
            .ground
            .as_deref()
            .map_or(0.0, |g| g.height_at(raw_arrive.x, raw_arrive.z));
        let arrive_pos = Vec3::new(raw_arrive.x, raw_arrive.y.max(terrain_y + 680.0), raw_arrive.z);
        let look_target = nearest_enemy
            .map(|ep| Vec3::new(ep.x, arrive_pos.y - 60.0, ep.z))
            .unwrap_or(arrive_pos - away * 500.0);
        let arrive_rot = Transform::from_translation(arrive_pos)
            .looking_at(look_target, Vec3::Y)
            .rotation;
        let arrive_fwd = arrive_rot * Vec3::NEG_Z;

        // Clear any stray projectiles near the reinforcement arrival point.
        for (p_ent, p_tf) in &spawner.existing_projectiles {
            if p_tf.translation.distance_squared(arrive_pos) < 180.0 * 180.0 {
                spawner.commands.entity(p_ent).despawn();
            }
        }

        if let Some(mut spec) = pick_spec(&spawner.registry, &req.next_plane) {
            run.apply_upgrades_to_spec(&mut spec);
            run.apply_to_crew(&mut crew);
            state.player_plane = spec.name.clone();
            let entry_spd = (spec.cruise_speed * 0.96).clamp(105.0, 185.0);
            let mut next_ac = Aircraft::new(spec.clone());
            next_ac.velocity = arrive_fwd * entry_spd;
            next_ac.throttle = 1.0;
            next_ac.gear_down = false;
            let mut next_dmg = DamageModel::new(spec.max_health);
            run.apply_carryover_to_player(&mut next_ac, &mut next_dmg);
            // 3.5 seconds of glowing arrival invulnerability!
            next_ac.kit.grace_invuln = 3.5;
            next_dmg.invulnerable = true;

            let new_ent = spawn_aircraft(
                &mut spawner.commands,
                &mut spawner.meshes,
                &mut spawner.materials,
                next_ac,
                Transform::from_translation(arrive_pos).with_rotation(arrive_rot),
            );
            spawner
                .commands
                .entity(new_ent)
                .insert((PlayerControlled, next_dmg));
            mouse_aim.engage_along(arrive_fwd);
            *free_look = FreeLook::default();
            if let Some(ref mut a) = spawner.assist {
                a.reset_brain();
            }
            if let Some(ref mut v) = spawner.vfx {
                v.push_hot_swap_arrival(req.eject_pos, arrive_pos, arrive_fwd, arrive_fwd * entry_spd);
            }
            let lost_zh = openthunder::planes::display_name(&req.lost_plane, true);
            let next_zh = openthunder::planes::display_name(&req.next_plane, true);
            run.set_combat_toast(
                format!(
                    "★ 弹射换乘！{lost_zh} → {next_zh}（剩余备用机 {} 架 · 3.5s 护盾）",
                    req.remaining_reserves
                ),
                format!(
                    "EJECTION HOT-SWAP! {} -> {} ({} reserves left · 3.5s shield)",
                    req.lost_plane, req.next_plane, req.remaining_reserves
                ),
                4.2,
            );
        }
        state.outcome = EncounterOutcome::Active;
        run.phase = RunPhase::InCombat;
        return;
    }

    // 1. Launch combat encounter from Pre-Combat Briefing!
    if run.active && run.pending_launch_encounter {
        run.pending_launch_encounter = false;
        state.pending_hot_swap = None;
        if let Some(ref mut a) = spawner.assist {
            a.reset_brain();
        }
        if let Some(ref mut dr) = spawner.death_replay {
            dr.reset_for_new_combat();
        }
        if let Some(ref mut fb) = spawner.feedback {
            **fb = crate::combat::CombatFeedback::default();
        }
        for (e, ..) in &spawner.existing_aircraft {
            spawner.commands.entity(e).despawn();
        }
        for (p, _) in &spawner.existing_projectiles {
            spawner.commands.entity(p).despawn();
        }
        let plane = run.player_plane.clone();
        spawn_combat_encounter(
            &mut spawner.commands,
            &mut spawner.meshes,
            &mut spawner.materials,
            &spawner.registry,
            spawner.ground.as_deref(),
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
        state.pending_hot_swap = None;
        for (e, ..) in &spawner.existing_aircraft {
            spawner.commands.entity(e).despawn();
        }
        for (p, _) in &spawner.existing_projectiles {
            spawner.commands.entity(p).despawn();
        }
        let plane = run.player_plane.clone();
        spawn_hangar_showcase(
            &mut spawner.commands,
            &mut spawner.meshes,
            &mut spawner.materials,
            &spawner.registry,
            spawner.ground.as_deref(),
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
    for (e, ..) in &spawner.existing_aircraft {
        spawner.commands.entity(e).despawn();
    }
    for (p, _) in &spawner.existing_projectiles {
        spawner.commands.entity(p).despawn();
    }
    spawn_combat_encounter(
        &mut spawner.commands,
        &mut spawner.meshes,
        &mut spawner.materials,
        &spawner.registry,
        spawner.ground.as_deref(),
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
    menu: Res<crate::menu::GameMenu>,
    spawn: Option<Res<crate::spawn_menu::SpawnState>>,
    font: Res<NameplateFont>,
    bindings: Res<Bindings>,
    state: Res<P0State>,
    run: Res<RoguelikeRun>,
    mut banner: Query<
        (&mut Text, &mut TextFont, &mut TextColor, &mut Node),
        (With<OutcomeBanner>, Without<HintStrip>),
    >,
    mut hint: Query<
        (&mut Text, &mut TextFont, &mut Node),
        (With<HintStrip>, Without<OutcomeBanner>),
    >,
) {
    let cjk = font.supports_cjk;
    let in_combat = !run.active || run.phase == RunPhase::InCombat;

    // Keep controls on demand during a campaign.
    if let Ok((mut text, mut tf, mut node)) = hint.single_mut() {
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        let show_hint = in_combat
            && !menu.open
            && !spawn.as_ref().is_some_and(|s| s.choosing)
            && state.outcome == EncounterOutcome::Active
            && ((state.hint_timer > 0.0 && !run.active) || state.show_hint_override);
        if show_hint {
            node.display = Display::Flex;
            let fire_k = key_display(bindings.name(FIRE));
            let look_k = key_display(bindings.name(FREE_LOOK));
            let zoom_k = key_display(bindings.name(ZOOM));
            let tier = if run.active && !run.squadron.is_empty() {
                run.completion_label(cjk)
            } else {
                String::new()
            };
            **text = if cjk {
                format!(
                    "飞行操作    /    {tier}\n\n鼠标 瞄准    {fire_k} 开火\nW S 俯仰     A D 滚转\nShift 加力    Tab 辅助模式\n{look_k} 自由视角    {zoom_k} 缩放\n长按 J 跳伞    M 静音\nF6 画风  F7 天气  F8 抗锯齿\nEsc 暂停     H 收起"
                )
            } else {
                format!(
                    "CONTROLS   /   {tier}\n\nMouse Aim    {fire_k} Fire\nW S Pitch    A D Roll\nShift WEP   Tab Assist\n{look_k} Look    {zoom_k} Zoom\nHold J Bail    M Mute\nF6 Style  F7 Weather  F8 AA\nEsc Pause   H Hide"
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

#[cfg(test)]
mod victory_tests {
    use super::*;
    use crate::combat::{CombatFeedback, decay_feedback};
    use crate::damage::{AircraftPart, BailoutReason};
    use crate::rewards::Perk;
    use crate::roguelike::Objective;
    use std::time::Duration;

    fn tick(app: &mut App, seconds: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(seconds));
        app.update();
    }

    #[test]
    fn last_kill_stays_visible_then_settles_once() {
        let soviet = "I-153 M-62";
        for (plane, pilot, bailout, bvvd, seconds) in [
            (soviet, Some(Perk::Bvvd), false, true, 3.0),
            ("P-36A Hawk", Some(Perk::Bvvd), false, false, 1.45),
            (soviet, None, false, false, 1.45),
            (soviet, None, true, false, 2.6),
        ] {
            let mut run = RoguelikeRun::new_campaign(true, plane.into(), 123, RunPhase::InCombat);
            run.objective = Objective::Sweep;
            run.inventory.pilot = pilot;
            let mut app = App::new();
            app.insert_resource(Time::<()>::default())
                .init_resource::<ButtonInput<KeyCode>>()
                .insert_resource(P0State { initialized: true, ..default() })
                .insert_resource(run)
                .init_resource::<CombatFeedback>()
                .add_systems(Update, (decay_feedback, p0_check_outcome).chain());
            let config = openthunder::plane_config::default_planes()
                .into_iter()
                .find(|p| p.name == plane)
                .unwrap();
            let aircraft = || Aircraft::new(AircraftSpec::from_config(&config));
            let player = app.world_mut().spawn((
                aircraft(),
                DamageModel::new(100.),
                Transform::from_xyz(0., 1000., 0.),
                PlayerControlled,
            )).id();
            let mut damage = DamageModel::new(100.);
            let mut ai = FighterAi::new("Test", 1, false);
            if bailout {
                damage.bailed_out = true;
                damage.bailout_reason = BailoutReason::StructuralLoss;
                ai.downed = true;
            } else {
                damage.apply_damage(AircraftPart::Fuselage, 500.);
            }
            app.world_mut().spawn((
                aircraft(),
                damage,
                Transform::from_xyz(0., 1000., -250.),
                ai,
                AiControlled,
            ));

            tick(&mut app, 0.016);
            let notice = &app.world().resource::<CombatFeedback>().kill_notice;
            assert_eq!((notice.bvvd, notice.remaining), (bvvd, seconds));
            assert_eq!(app.world().resource::<P0State>().outcome, EncounterOutcome::Victory);
            assert!(app.world().get::<DamageModel>(player).unwrap().invulnerable);
            app.world_mut().get_mut::<Aircraft>(player).unwrap().on_ground = true;
            tick(&mut app, seconds - 0.05);
            let run = app.world().resource::<RoguelikeRun>();
            assert_eq!(run.pending_victory, Some(1));
            assert_eq!((run.kills, run.rooms_cleared), (0, 0));
            assert!(app.world().resource::<CombatFeedback>().kill_notice.remaining > 0.);
            tick(&mut app, 0.06);
            assert_eq!(app.world().resource::<CombatFeedback>().kill_notice.remaining, 0.);
            assert_eq!(app.world().resource::<RoguelikeRun>().phase, RunPhase::InCombat);
            tick(&mut app, 0.016);
            tick(&mut app, 0.016);
            let run = app.world().resource::<RoguelikeRun>();
            assert_eq!(run.phase, RunPhase::PostCombatReward);
            assert_eq!(run.pending_victory, None);
            assert_eq!((run.kills, run.rooms_cleared), (1, 1));
            let state = app.world().resource::<P0State>();
            assert_eq!((state.wins, state.losses), (1, 0));
        }
    }

    #[test]
    fn bvvd_refreshes_only_for_another_enemy() {
        let mut world = World::new();
        let first = world.spawn_empty().id();
        let second = world.spawn_empty().id();
        let mut feedback = CombatFeedback::default();
        let down = |fb: &mut CombatFeedback, entity| {
            fb.confirm_kill(entity, &DamageModel::new(100.), Some(Perk::Bvvd), "I-153 M-62");
        };
        down(&mut feedback, first);
        feedback.kill_notice.remaining = 0.25;
        down(&mut feedback, first);
        assert_eq!(feedback.kill_notice.remaining, 0.25);
        down(&mut feedback, second);
        assert_eq!(feedback.kill_notice.remaining, 3.);
        assert!(feedback.kill_notice.bvvd);
    }
}
