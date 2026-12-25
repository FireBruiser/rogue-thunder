//! Complete Slay-the-Spire × WWII Air-Combat Roguelike Client UI:
//!
//! 1. **Hangar Ready Room (`RunPhase::Hangar`)**: 5 Nations × 10–11 WT 2.61 Fighters
//!    tech-tree preview + live 3D starter showcase + AI Assist selector.
//! 2. **Opening Positive Event & Mystery Random Events (`OpeningEvent` / `RandomEvent`)**.
//! 3. **WWII Europe Strategic Route Map (`RouteMap`)**: Real European coastline
//!    cartography texture, Ireland / Corsica / North Africa starts -> Berlin Boss,
//!    6 POI types (`小怪 / 事件 / 王牌 / 机库 / 黑市 / 柏林`) & Squadron bar.
//! 4. **God's-Eye 3D Pre-Combat Briefing (`Briefing`)**: Top-row Squadron picker,
//!    live altitude/angle controls over the 3D Energy Hemisphere, & Enemy recon list.
//! 5. **Post-Combat Nation-Locked Aircraft Drops & Gold (`PostCombatReward`)**.
//! 6. **Forward Repair Hangar (`RepairHangar`)**: Repair 1 plane to 100% OR max 1 full Mod Tier.
//! 7. **European Black Market (`BlackMarket`)**: Buy 1 of 3 same-nation planes `[-1..+2 BR]`,
//!    buy a full Mod Tier upgrade, or remove a plane with Gold.
//! 8. **Cinematic Death Replay Overlay (`DeathReplay`)**: 2s Killer Cam -> interruptible
//!    auto-looping God's-Eye 10s slow-mo replay with instant Next-Run button.
//! 9. **Campaign Victory / Defeat Debrief (`RunVictory` / `RunDefeat`)**.

use bevy::prelude::*;
use openthunder::planes::{self, PlaneRarity};
use openthunder::settings::Settings;

use crate::ai::NameplateFont;
use crate::aircraft::{AircraftRegistry, AircraftSpec};
use crate::death_replay::{DeathReplayState, ReplayStage};
use crate::europe_briefing::{BriefingCameraState, EuropeMapTexture};
use crate::menu::GameMenu;
use crate::pilot_assist::{PilotAssistMode, PilotAssistState};
use crate::roguelike::{
    DropOrigin, EventTone, MAP_COLUMNS, RoguelikeRun, RoomTier, RunPhase, STARTER_PLANES, WtMod,
    plane_br, plane_rarity,
};
use crate::spawn_menu::tactical_brief;
use crate::ui_theme::*;

const ACCENT_PURPLE: Color = Color::srgb(0.76, 0.54, 1.0);
const ACCENT_COMMON: Color = Color::srgb(0.84, 0.89, 0.95);
const BG_OVERLAY: Color = Color::srgba(0.03, 0.05, 0.08, 0.84);

fn rarity_color(r: PlaneRarity) -> Color {
    match r {
        PlaneRarity::Common => ACCENT_COMMON,
        PlaneRarity::Rare => ACCENT_GREEN,
        PlaneRarity::Epic => ACCENT_PURPLE,
        PlaneRarity::Legendary => ACCENT_GOLD,
    }
}

#[derive(Component)]
struct RoguelikeUiRoot;

#[derive(Component)]
struct LiveReplayStatusText;

#[derive(Component)]
struct LiveReplayBarFill;

#[derive(Component, Clone, Copy, Debug)]
enum UiAction {
    HangarSelectPlane(usize),
    HangarSetAssist(PilotAssistMode),
    HangarStartCampaign,
    PickEventChoice(usize),
    MapSelectNode(usize),
    MapLaunchSelected,
    MapReturnHangar,
    // Briefing controls
    BriefingSelectSquadron(usize),
    BriefingSetAlt(u8), // 0..=4 -> 0%, 25%, 50%, 75%, 100%
    BriefingSetAz(i16), // degrees
    BriefingLaunch,
    // Tech Tree Reference Overlay Modal toggle (top-right on Hangar & plane selection screens!)
    ToggleTechTree,
    // Post-combat drops & Mini-Boss direct promotion
    ClaimDropPlane(usize),
    AckMiniBossGrant,
    SkipDropPlane,
    // Repair Hangar
    RepairSelectPlane(u64),
    RepairDoFix(u64),
    RepairDoUpgrade(u64),
    RepairLeave,
    // Black Market
    ShopBuyPlane(usize),
    ShopSelectUpgradePlane(u64),
    ShopDoUpgrade(u64),
    ShopSelectRemovePlane(u64),
    ShopDoRemove(u64),
    ShopLeave,
    // Death Replay & Debrief
    ReplayNextAngle,
    RestartCampaign,
    ReturnHangar,
}

#[derive(Component, Clone, Copy)]
enum BtnStyle {
    Primary,
    Secondary,
    Danger,
    Card { selected: bool },
    Node {
        tier: RoomTier,
        reachable: bool,
        selected: bool,
        cleared: bool,
    },
}

#[derive(Resource, Default)]
struct TechTreeModalState {
    open: bool,
}

#[derive(Resource, Default, PartialEq, Eq)]
struct RenderedStamp {
    initialized: bool,
    active: bool,
    phase: u8,
    plane: String,
    squadron_sig: u64,
    unlocked_tech_rank: u8,
    tech_tree_open: bool,
    has_miniboss_grant: bool,
    gold: u32,
    current_node: Option<usize>,
    selected_node: Option<usize>,
    selected_event_idx: usize,
    active_event_id: u32,
    briefing_alt_i: i32,
    briefing_az_i: i32,
    reward_len: usize,
    selected_reward_idx: usize,
    hangar_sel_uid: u64,
    shop_sig: u64,
    replay_stage: u8,
    replay_loop: u32,
    rooms_cleared: u32,
    kills: u32,
    cjk: bool,
    status_len: usize,
    assist_mode: u8,
}

impl RenderedStamp {
    fn from_state(
        run: &RoguelikeRun,
        assist: PilotAssistMode,
        replay: &DeathReplayState,
        tech_tree_open: bool,
        cjk: bool,
    ) -> Self {
        let phase = match run.phase {
            RunPhase::Hangar => 0,
            RunPhase::OpeningEvent => 1,
            RunPhase::RouteMap => 2,
            RunPhase::RandomEvent => 3,
            RunPhase::Briefing => 4,
            RunPhase::InCombat => 5,
            RunPhase::PostCombatReward => 6,
            RunPhase::RepairHangar => 7,
            RunPhase::BlackMarket => 8,
            RunPhase::DeathReplay => 9,
            RunPhase::RunVictory => 10,
            RunPhase::RunDefeat => 11,
        };
        let mut sq_sig = (run.squadron.len() as u64).wrapping_mul(31) ^ (run.active_aircraft_idx as u64);
        for a in &run.squadron {
            sq_sig = sq_sig
                .wrapping_mul(131)
                .wrapping_add(a.uid)
                .wrapping_add((a.mod_tier as u64) << 12)
                .wrapping_add((a.hull_percent(&run.buffs) as u64) << 20);
        }
        let mut sh_sig = (run.shop.upgrades_bought_here as u64)
            ^ ((run.shop.removal_used_here as u64) << 8)
            ^ (run.shop.selected_upgrade_uid.unwrap_or(0) << 12)
            ^ (run.shop.selected_remove_uid.unwrap_or(0) << 24);
        for (i, o) in run.shop.plane_offers.iter().enumerate() {
            if o.purchased {
                sh_sig |= 1u64 << (40 + i);
            }
        }
        let replay_stage = match replay.stage {
            ReplayStage::Idle => 0,
            ReplayStage::KillerCam => 1,
            ReplayStage::GodEyeRewind => 2,
        };
        Self {
            initialized: true,
            active: run.active,
            phase,
            plane: run.player_plane.clone(),
            squadron_sig: sq_sig,
            unlocked_tech_rank: run.unlocked_tech_rank,
            tech_tree_open,
            has_miniboss_grant: run.pending_miniboss_grant.is_some(),
            gold: run.gold,
            current_node: run.current_node,
            selected_node: run.selected_node,
            selected_event_idx: run.selected_event_idx,
            active_event_id: run.active_event.as_ref().map_or(0, |e| e.event_id),
            briefing_alt_i: (run.briefing.alt_frac * 100.0).round() as i32,
            briefing_az_i: run.briefing.azimuth_deg.round() as i32,
            reward_len: run.reward_choices.len(),
            selected_reward_idx: run.selected_reward_idx,
            hangar_sel_uid: run.hangar_selected_uid.unwrap_or(0),
            shop_sig: sh_sig,
            replay_stage,
            replay_loop: replay.loop_count,
            rooms_cleared: run.rooms_cleared,
            kills: run.kills,
            cjk,
            status_len: run.status_banner.len(),
            assist_mode: match assist {
                PilotAssistMode::Off => 0,
                PilotAssistMode::Advisor => 1,
                PilotAssistMode::Autopilot => 2,
            },
        }
    }
}

pub struct RoguelikeUiPlugin;

impl Plugin for RoguelikeUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RenderedStamp>()
            .init_resource::<TechTreeModalState>()
            .add_systems(
                Update,
                (
                    handle_ui_buttons,
                    handle_ui_keyboard,
                    rebuild_roguelike_ui,
                    update_live_dynamic_ui,
                    style_interactive_buttons,
                )
                    .chain(),
            );
    }
}

fn stat_bars_for_spec(spec: &AircraftSpec) -> [(f32, String); 4] {
    let wep_hp = (spec.max_power * if spec.has_wep { spec.wep_multiplier } else { 1.0 }) / 745.7;
    let pwr_ratio = wep_hp / spec.mass.max(1000.0);
    let wing_load = spec.mass / spec.wing_area.max(1.0);
    let vne_kmh = spec.max_ias * 3.6;
    let roll_lock = spec.aileron_effective_speed * 3.6;
    [
        (((vne_kmh - 500.0) / 420.0).clamp(0.14, 1.0), format!("Vne {:.0} km/h", vne_kmh)),
        (((pwr_ratio - 0.28) / 0.42).clamp(0.16, 1.0), format!("{:.0} hp ({:.0} hp/t)", wep_hp, pwr_ratio * 1000.0)),
        (((215.0 - wing_load) / 145.0).clamp(0.16, 1.0), format!("{:.0} kg/m2", wing_load)),
        (((roll_lock - 180.0) / 310.0).clamp(0.14, 1.0), format!("锁舵 {:.0} km/h", roll_lock)),
    ]
}

fn save_preferred_plane(name: &str) {
    let mut settings = Settings::load_or_create();
    settings.plane = name.to_string();
    let _ = settings.save();
}

fn fresh_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x2026_1225_8888)
        | 1
}

fn starter_for_run(run: &RoguelikeRun) -> String {
    STARTER_PLANES
        .iter()
        .copied()
        .find(|&p| crate::roguelike::plane_nation(p) == run.nation)
        .unwrap_or(STARTER_PLANES[0])
        .to_string()
}

/// Process mouse clicks on all Roguelike UI buttons.
fn handle_ui_buttons(
    menu: Res<GameMenu>,
    mut run: ResMut<RoguelikeRun>,
    mut assist: ResMut<PilotAssistState>,
    mut replay: ResMut<DeathReplayState>,
    mut tech_tree: ResMut<TechTreeModalState>,
    interactions: Query<(&Interaction, &UiAction), Changed<Interaction>>,
) {
    if !run.active || menu.open || run.phase == RunPhase::InCombat {
        tech_tree.open = false;
        return;
    }
    for (interaction, action) in &interactions {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match *action {
            UiAction::ToggleTechTree => {
                tech_tree.open = !tech_tree.open;
            }
            UiAction::HangarSelectPlane(idx) => {
                if let Some(&name) = STARTER_PLANES.get(idx) {
                    let seed = run.seed;
                    run.start_fresh_run(name.to_string(), seed, RunPhase::Hangar);
                    save_preferred_plane(name);
                }
            }
            UiAction::HangarSetAssist(mode) => assist.set_mode(mode),
            UiAction::HangarStartCampaign => {
                let plane = run.player_plane.clone();
                run.start_fresh_run(plane, fresh_seed(), RunPhase::OpeningEvent);
            }
            UiAction::PickEventChoice(idx) => run.apply_event_choice(idx),
            UiAction::MapSelectNode(node_id) => {
                if run.reachable_nodes().contains(&node_id) {
                    if run.selected_node == Some(node_id) {
                        run.enter_map_node(node_id);
                    } else {
                        run.selected_node = Some(node_id);
                    }
                }
            }
            UiAction::MapLaunchSelected => {
                if let Some(id) = run
                    .selected_node
                    .filter(|id| run.reachable_nodes().contains(id))
                    .or_else(|| run.reachable_nodes().first().copied())
                {
                    run.enter_map_node(id);
                }
            }
            UiAction::MapReturnHangar | UiAction::ReturnHangar => {
                let starter = starter_for_run(&run);
                replay.reset_for_new_combat();
                run.start_fresh_run(starter, fresh_seed(), RunPhase::Hangar);
            }
            UiAction::BriefingSelectSquadron(idx) => run.select_squadron_idx(idx),
            UiAction::BriefingSetAlt(step) => {
                run.briefing.alt_frac = (step.min(4) as f32) * 0.25;
            }
            UiAction::BriefingSetAz(deg) => {
                let lim = crate::roguelike::BRIEFING_MAX_AZIMUTH_DEG;
                run.briefing.azimuth_deg = (deg as f32).clamp(-lim, lim);
            }
            UiAction::BriefingLaunch => {
                tech_tree.open = false;
                run.launch_from_briefing();
            }
            UiAction::ClaimDropPlane(idx) => run.claim_post_combat_plane(idx),
            UiAction::AckMiniBossGrant => run.acknowledge_miniboss_grant(),
            UiAction::SkipDropPlane => run.skip_post_combat_plane(),
            UiAction::RepairSelectPlane(uid) => run.hangar_selected_uid = Some(uid),
            UiAction::RepairDoFix(uid) => {
                run.hangar_repair_aircraft(uid);
            }
            UiAction::RepairDoUpgrade(uid) => {
                run.hangar_upgrade_aircraft(uid);
            }
            UiAction::RepairLeave => run.leave_repair_hangar(),
            UiAction::ShopBuyPlane(idx) => {
                run.shop_buy_plane(idx);
            }
            UiAction::ShopSelectUpgradePlane(uid) => run.shop.selected_upgrade_uid = Some(uid),
            UiAction::ShopDoUpgrade(uid) => {
                run.shop_buy_upgrade(uid);
            }
            UiAction::ShopSelectRemovePlane(uid) => run.shop.selected_remove_uid = Some(uid),
            UiAction::ShopDoRemove(uid) => {
                run.shop_remove_plane(uid);
            }
            UiAction::ShopLeave => run.leave_black_market(),
            UiAction::ReplayNextAngle => {
                if replay.can_interrupt() {
                    replay.pick_new_random_angle();
                    replay.playback_t = replay.t_start;
                    replay.death_vfx_fired = false;
                    replay.loop_count += 1;
                }
            }
            UiAction::RestartCampaign => {
                let starter = starter_for_run(&run);
                replay.reset_for_new_combat();
                run.start_fresh_run(starter, fresh_seed(), RunPhase::OpeningEvent);
            }
        }
        break;
    }
}

/// Keyboard navigation & shortcuts across all screens (including Briefing hemisphere
/// tuning & Death Replay instant next-run interrupt!).
fn handle_ui_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    menu: Res<GameMenu>,
    mut run: ResMut<RoguelikeRun>,
    mut assist: ResMut<PilotAssistState>,
    mut replay: ResMut<DeathReplayState>,
    mut tech_tree: ResMut<TechTreeModalState>,
) {
    if !run.active || menu.open || run.phase == RunPhase::InCombat {
        tech_tree.open = false;
        return;
    }
    if keys.just_pressed(KeyCode::KeyT) && run.phase != RunPhase::DeathReplay {
        tech_tree.open = !tech_tree.open;
        return;
    }
    if tech_tree.open {
        if keys.just_pressed(KeyCode::Escape) {
            tech_tree.open = false;
        }
        return;
    }
    if keys.just_pressed(KeyCode::Tab) {
        assist.cycle_mode();
    }
    match run.phase {
        RunPhase::Hangar => {
            let cur = STARTER_PLANES
                .iter()
                .position(|&p| p == run.player_plane)
                .unwrap_or(0);
            if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW) {
                let nxt = cur.saturating_sub(1);
                if nxt != cur {
                    let seed = run.seed;
                    run.start_fresh_run(STARTER_PLANES[nxt].to_string(), seed, RunPhase::Hangar);
                    save_preferred_plane(STARTER_PLANES[nxt]);
                }
            } else if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS) {
                let nxt = (cur + 1).min(STARTER_PLANES.len() - 1);
                if nxt != cur {
                    let seed = run.seed;
                    run.start_fresh_run(STARTER_PLANES[nxt].to_string(), seed, RunPhase::Hangar);
                    save_preferred_plane(STARTER_PLANES[nxt]);
                }
            } else if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
                let plane = run.player_plane.clone();
                run.start_fresh_run(plane, fresh_seed(), RunPhase::OpeningEvent);
            }
        }
        RunPhase::OpeningEvent | RunPhase::RandomEvent => {
            let n = run.active_event.as_ref().map_or(0, |e| e.choices.len());
            if n == 0 {
                return;
            }
            if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA) {
                run.selected_event_idx = run.selected_event_idx.saturating_sub(1);
            } else if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD) {
                run.selected_event_idx = (run.selected_event_idx + 1).min(n - 1);
            } else if keys.just_pressed(KeyCode::Digit1) {
                run.apply_event_choice(0);
            } else if keys.just_pressed(KeyCode::Digit2) && n >= 2 {
                run.apply_event_choice(1);
            } else if keys.just_pressed(KeyCode::Digit3) && n >= 3 {
                run.apply_event_choice(2);
            } else if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
                let idx = run.selected_event_idx.min(n - 1);
                run.apply_event_choice(idx);
            }
        }
        RunPhase::RouteMap => {
            let reach = run.reachable_nodes();
            if reach.is_empty() {
                return;
            }
            let pos = run
                .selected_node
                .and_then(|id| reach.iter().position(|&r| r == id))
                .unwrap_or(0);
            if keys.just_pressed(KeyCode::ArrowUp)
                || keys.just_pressed(KeyCode::KeyW)
                || keys.just_pressed(KeyCode::ArrowLeft)
            {
                run.selected_node = Some(reach[pos.saturating_sub(1)]);
            } else if keys.just_pressed(KeyCode::ArrowDown)
                || keys.just_pressed(KeyCode::KeyS)
                || keys.just_pressed(KeyCode::ArrowRight)
            {
                run.selected_node = Some(reach[(pos + 1).min(reach.len() - 1)]);
            } else if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
                let target = run.selected_node.unwrap_or(reach[0]);
                run.enter_map_node(target);
            }
        }
        RunPhase::Briefing => {
            if keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::ArrowUp) {
                run.briefing.alt_frac = (run.briefing.alt_frac + 0.125).min(1.0);
            }
            if keys.just_pressed(KeyCode::KeyS) || keys.just_pressed(KeyCode::ArrowDown) {
                run.briefing.alt_frac = (run.briefing.alt_frac - 0.125).max(0.0);
            }
            if keys.just_pressed(KeyCode::KeyA) || keys.just_pressed(KeyCode::ArrowLeft) {
                run.briefing.azimuth_deg =
                    (run.briefing.azimuth_deg - 15.0).max(-crate::roguelike::BRIEFING_MAX_AZIMUTH_DEG);
            }
            if keys.just_pressed(KeyCode::KeyD) || keys.just_pressed(KeyCode::ArrowRight) {
                run.briefing.azimuth_deg =
                    (run.briefing.azimuth_deg + 15.0).min(crate::roguelike::BRIEFING_MAX_AZIMUTH_DEG);
            }
            let digit_keys = [
                KeyCode::Digit1,
                KeyCode::Digit2,
                KeyCode::Digit3,
                KeyCode::Digit4,
                KeyCode::Digit5,
                KeyCode::Digit6,
                KeyCode::Digit7,
                KeyCode::Digit8,
                KeyCode::Digit9,
            ];
            for (i, dk) in digit_keys.iter().enumerate() {
                if keys.just_pressed(*dk) && i < run.squadron.len() {
                    run.select_squadron_idx(i);
                }
            }
            if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
                run.launch_from_briefing();
            }
        }
        RunPhase::PostCombatReward => {
            if run.pending_miniboss_grant.is_some() {
                if keys.just_pressed(KeyCode::Enter)
                    || keys.just_pressed(KeyCode::Space)
                    || keys.just_pressed(KeyCode::Digit1)
                {
                    run.acknowledge_miniboss_grant();
                }
            } else {
                let n = run.reward_choices.len();
                if keys.just_pressed(KeyCode::Digit1) && n >= 1 {
                    run.claim_post_combat_plane(0);
                } else if keys.just_pressed(KeyCode::Digit2) && n >= 2 {
                    run.claim_post_combat_plane(1);
                } else if keys.just_pressed(KeyCode::Digit3) && n >= 3 {
                    run.claim_post_combat_plane(2);
                } else if keys.just_pressed(KeyCode::Digit4) {
                    run.skip_post_combat_plane();
                } else if keys.just_pressed(KeyCode::Enter) && n >= 1 {
                    let idx = run.selected_reward_idx.min(n - 1);
                    run.claim_post_combat_plane(idx);
                }
            }
        }
        RunPhase::RepairHangar => {
            if let Some(uid) = run.hangar_selected_uid {
                if keys.just_pressed(KeyCode::Digit1) {
                    run.hangar_repair_aircraft(uid);
                } else if keys.just_pressed(KeyCode::Digit2) {
                    run.hangar_upgrade_aircraft(uid);
                }
            }
            if keys.just_pressed(KeyCode::Escape) {
                run.leave_repair_hangar();
            }
        }
        RunPhase::BlackMarket => {
            if keys.just_pressed(KeyCode::Digit1) {
                run.shop_buy_plane(0);
            } else if keys.just_pressed(KeyCode::Digit2) {
                run.shop_buy_plane(1);
            } else if keys.just_pressed(KeyCode::Digit3) {
                run.shop_buy_plane(2);
            } else if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Escape) {
                run.leave_black_market();
            }
        }
        RunPhase::DeathReplay => {
            // Once God's-Eye Replay begins, allow instant interrupt to start next run! (Req #9)
            if replay.can_interrupt() {
                if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::KeyR) {
                    let starter = starter_for_run(&run);
                    replay.reset_for_new_combat();
                    run.start_fresh_run(starter, fresh_seed(), RunPhase::OpeningEvent);
                } else if keys.just_pressed(KeyCode::Space) {
                    replay.pick_new_random_angle();
                    replay.playback_t = replay.t_start;
                    replay.death_vfx_fired = false;
                    replay.loop_count += 1;
                } else if keys.just_pressed(KeyCode::Escape) {
                    let starter = starter_for_run(&run);
                    replay.reset_for_new_combat();
                    run.start_fresh_run(starter, fresh_seed(), RunPhase::Hangar);
                }
            }
        }
        RunPhase::RunVictory | RunPhase::RunDefeat => {
            if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::KeyR) {
                let starter = starter_for_run(&run);
                replay.reset_for_new_combat();
                run.start_fresh_run(starter, fresh_seed(), RunPhase::OpeningEvent);
            } else if keys.just_pressed(KeyCode::Escape) {
                let starter = starter_for_run(&run);
                replay.reset_for_new_combat();
                run.start_fresh_run(starter, fresh_seed(), RunPhase::Hangar);
            }
        }
        RunPhase::InCombat => {}
    }
}

/// Update death replay timeline bar smoothly every frame without rebuilding UI!
fn update_live_dynamic_ui(
    run: Res<RoguelikeRun>,
    replay: Res<DeathReplayState>,
    font: Res<NameplateFont>,
    mut rep_txt: Query<(&mut Text, &mut TextColor), With<LiveReplayStatusText>>,
    mut rep_bar: Query<(&mut Node, &mut BackgroundColor), With<LiveReplayBarFill>>,
) {
    let cjk = font.supports_cjk;

    if run.phase == RunPhase::DeathReplay {
        for (mut t, mut col) in &mut rep_txt {
            match replay.stage {
                ReplayStage::KillerCam => {
                    let rem = (2.0 - replay.stage_timer).max(0.0);
                    **t = if cjk {
                        format!(
                            "击落者追踪视角 · {}  |  {}  ({:.1}s 后切入上帝视角 10 秒慢动作回放)",
                            replay.killer_name, replay.cause_zh, rem
                        )
                    } else {
                        format!(
                            "KILLER CAM: {} | God's-Eye 10s replay in {:.1}s",
                            replay.killer_name, rem
                        )
                    };
                    *col = TextColor(ACCENT_RED);
                }
                ReplayStage::GodEyeRewind => {
                    let slow = if replay.is_slow_mo {
                        if cjk { "  【慢动作 · 致命瞬间】" } else { "  [SLOW-MO IMPACT]" }
                    } else {
                        ""
                    };
                    **t = if cjk {
                        format!(
                            "上帝视角死亡回放 (第 {} 遍 · 随机机位)  |  {}  |  击落者: {}{slow}",
                            replay.loop_count.max(1),
                            replay.cause_zh,
                            replay.killer_name
                        )
                    } else {
                        format!(
                            "GOD'S-EYE REPLAY (Pass #{}) | Killer: {}{slow}",
                            replay.loop_count.max(1),
                            replay.killer_name
                        )
                    };
                    *col = TextColor(if replay.is_slow_mo { ACCENT_GOLD } else { ACCENT_CYAN });
                }
                ReplayStage::Idle => {}
            }
        }
        for (mut node, mut bg) in &mut rep_bar {
            let pct = match replay.stage {
                ReplayStage::KillerCam => (replay.stage_timer / 2.0 * 100.0).clamp(0.0, 100.0),
                ReplayStage::GodEyeRewind => replay.progress_frac() * 100.0,
                ReplayStage::Idle => 0.0,
            };
            node.width = percent(pct);
            *bg = BackgroundColor(if replay.is_slow_mo {
                ACCENT_CRIMSON
            } else if replay.stage == ReplayStage::KillerCam {
                ACCENT_RED
            } else {
                ACCENT_CYAN
            });
        }
    }
}

fn style_interactive_buttons(
    mut buttons: Query<
        (&Interaction, &BtnStyle, &mut BackgroundColor, &mut BorderColor),
        Changed<Interaction>,
    >,
) {
    for (interaction, style, mut bg, mut border) in &mut buttons {
        match (*style, *interaction) {
            (BtnStyle::Primary, Interaction::Hovered | Interaction::Pressed) => {
                *bg = BackgroundColor(BTN_PRIMARY_HOVER);
                *border = BorderColor::all(Color::WHITE);
            }
            (BtnStyle::Primary, Interaction::None) => {
                *bg = BackgroundColor(BTN_PRIMARY_BG);
                *border = BorderColor::all(ACCENT_GOLD);
            }
            (BtnStyle::Secondary, Interaction::Hovered | Interaction::Pressed) => {
                *bg = BackgroundColor(BTN_SECONDARY_HOVER);
                *border = BorderColor::all(BORDER_HOVER);
            }
            (BtnStyle::Secondary, Interaction::None) => {
                *bg = BackgroundColor(BTN_SECONDARY_BG);
                *border = BorderColor::all(BORDER_SUBTLE);
            }
            (BtnStyle::Danger, Interaction::Hovered | Interaction::Pressed) => {
                *bg = BackgroundColor(Color::srgba(0.68, 0.16, 0.18, 0.96));
                *border = BorderColor::all(Color::WHITE);
            }
            (BtnStyle::Danger, Interaction::None) => {
                *bg = BackgroundColor(Color::srgba(0.42, 0.10, 0.12, 0.94));
                *border = BorderColor::all(ACCENT_RED);
            }
            (BtnStyle::Card { selected }, Interaction::Hovered | Interaction::Pressed) => {
                *bg = BackgroundColor(CARD_HOVER);
                *border = BorderColor::all(if selected { ACCENT_GOLD } else { BORDER_HOVER });
            }
            (BtnStyle::Card { selected }, Interaction::None) => {
                *bg = BackgroundColor(if selected { CARD_SELECTED } else { CARD_BG });
                *border = BorderColor::all(if selected { BORDER_ACTIVE } else { BORDER_SUBTLE });
            }
            (BtnStyle::Node { tier, reachable, selected, cleared }, inter) => {
                let hovered = matches!(inter, Interaction::Hovered | Interaction::Pressed);
                let (base_bg, base_border) = node_colors(tier, reachable, selected, cleared);
                *bg = BackgroundColor(if reachable && hovered { CARD_HOVER } else { base_bg });
                *border = BorderColor::all(if reachable && hovered { Color::WHITE } else { base_border });
            }
        }
    }
}

fn node_colors(tier: RoomTier, reachable: bool, selected: bool, cleared: bool) -> (Color, Color) {
    if cleared {
        return (
            Color::srgba(0.08, 0.24, 0.15, 0.95),
            Color::srgba(0.36, 0.92, 0.56, 0.90),
        );
    }
    let tier_col = match tier {
        RoomTier::Skirmish => ACCENT_CYAN,
        RoomTier::Event => ACCENT_PURPLE,
        RoomTier::MiniBoss => ACCENT_GOLD,
        RoomTier::RepairHangar => ACCENT_GREEN,
        RoomTier::BlackMarket => ACCENT_ORANGE,
        RoomTier::BigBoss => ACCENT_CRIMSON,
    };
    if selected {
        (
            Color::srgba(0.24, 0.20, 0.08, 0.98),
            Color::srgba(1.0, 0.90, 0.36, 1.0),
        )
    } else if reachable {
        let tint = match tier {
            RoomTier::Skirmish => Color::srgba(0.09, 0.18, 0.28, 0.96),
            RoomTier::Event => Color::srgba(0.19, 0.10, 0.28, 0.96),
            RoomTier::MiniBoss => Color::srgba(0.24, 0.17, 0.06, 0.96),
            RoomTier::RepairHangar => Color::srgba(0.08, 0.24, 0.14, 0.96),
            RoomTier::BlackMarket => Color::srgba(0.26, 0.14, 0.05, 0.96),
            RoomTier::BigBoss => Color::srgba(0.30, 0.07, 0.12, 0.98),
        };
        (tint, tier_col)
    } else {
        (
            Color::srgba(0.06, 0.09, 0.13, 0.85),
            tier_col.with_alpha(0.42),
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn rebuild_roguelike_ui(
    mut commands: Commands,
    run: Res<RoguelikeRun>,
    assist: Res<PilotAssistState>,
    replay: Res<DeathReplayState>,
    tech_tree: Res<TechTreeModalState>,
    registry: Res<AircraftRegistry>,
    europe_tex: Option<Res<EuropeMapTexture>>,
    _bcam: Option<Res<BriefingCameraState>>,
    font: Res<NameplateFont>,
    mut stamp: ResMut<RenderedStamp>,
    roots: Query<Entity, With<RoguelikeUiRoot>>,
) {
    let next_stamp = RenderedStamp::from_state(
        &run,
        assist.mode,
        &replay,
        tech_tree.open,
        font.supports_cjk,
    );
    if *stamp == next_stamp {
        return;
    }
    *stamp = next_stamp;

    for e in &roots {
        commands.entity(e).despawn();
    }
    if !run.active || run.phase == RunPhase::InCombat {
        return;
    }

    let cjk = font.supports_cjk;
    let f = &font.source;

    match run.phase {
        RunPhase::Hangar => build_hangar_screen(&mut commands, &run, assist.mode, &registry, f, cjk),
        RunPhase::OpeningEvent | RunPhase::RandomEvent => build_event_screen(&mut commands, &run, f, cjk),
        RunPhase::RouteMap => build_route_map_screen(&mut commands, &run, europe_tex.as_deref(), f, cjk),
        RunPhase::Briefing => build_briefing_screen(&mut commands, &run, &registry, f, cjk),
        RunPhase::PostCombatReward => build_post_combat_drop_screen(&mut commands, &run, &registry, f, cjk),
        RunPhase::RepairHangar => build_repair_hangar_screen(&mut commands, &run, f, cjk),
        RunPhase::BlackMarket => build_black_market_screen(&mut commands, &run, &registry, f, cjk),
        RunPhase::DeathReplay => build_death_replay_overlay(&mut commands, &run, &replay, f, cjk),
        RunPhase::RunVictory | RunPhase::RunDefeat => build_debrief_screen(&mut commands, &run, f, cjk),
        RunPhase::InCombat => {}
    }

    if tech_tree.open && run.phase != RunPhase::DeathReplay {
        build_tech_tree_modal(&mut commands, &run, f, cjk);
    }
}

/// Top-right clickable Tech Tree Reference button placed on Hangar & every plane-selection screen!
fn spawn_tech_tree_button(
    parent: &mut ChildSpawnerCommands,
    run: &RoguelikeRun,
    font: &FontSource,
    cjk: bool,
) {
    let rank_txt = planes::rank_label(run.unlocked_tech_rank, cjk);
    parent
        .spawn((
            Button,
            Node {
                padding: UiRect::axes(px(12), px(5)),
                border: UiRect::all(px(1.5)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.08, 0.19, 0.28, 0.96)),
            BorderColor::all(ACCENT_CYAN),
            UiAction::ToggleTechTree,
            BtnStyle::Secondary,
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(if cjk {
                    if run.phase == RunPhase::Hangar {
                        "科技树参考 (T)".to_string()
                    } else {
                        format!("科技树参考 [{rank_txt}] (T)")
                    }
                } else {
                    format!("TECH TREE [{rank_txt}] (T)")
                }),
                TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                TextColor(ACCENT_CYAN),
            ));
        });
}

/// War Thunder-style 3-Rank Parallel-Line Nation Tech Tree Reference Overlay Modal!
fn build_tech_tree_modal(
    commands: &mut Commands,
    run: &RoguelikeRun,
    font: &FontSource,
    cjk: bool,
) {
    let nat_zh = planes::nation_label_zh(run.nation);
    let lines = planes::nation_tech_lines(run.nation);
    let next_on_active = run.next_unowned_on_line(&run.player_plane, 3);
    let in_hangar = run.phase == RunPhase::Hangar;
    let unlocked_rank = run.unlocked_tech_rank.clamp(1, 3);

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::all(px(24)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.06, 0.90)),
            GlobalZIndex(26),
            RoguelikeUiRoot,
        ))
        .with_children(|backdrop| {
            backdrop
                .spawn((
                    Node {
                        width: px(1060),
                        max_height: percent(94),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(10),
                        padding: UiRect::all(px(18)),
                        border: UiRect::all(px(2)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.08, 0.13, 0.98)),
                    BorderColor::all(ACCENT_CYAN),
                ))
                .with_children(|modal| {
                    // Modal Header + Close Button
                    modal
                        .spawn(Node {
                            width: percent(100),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            padding: UiRect::bottom(px(8)),
                            border: UiRect::bottom(px(1.5)),
                            ..default()
                        })
                        .with_children(|hdr| {
                            hdr.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: px(3),
                                ..default()
                            })
                            .with_children(|lhs| {
                                lhs.spawn((
                                    Text::new(if cjk {
                                        format!("★ {nat_zh} · 一 / 二 / 三级螺旋桨科技树参考")
                                    } else {
                                        format!("* {} - RANK I / II / III PROP TECH TREE", run.nation)
                                    }),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(19.0), ..default() },
                                    TextColor(ACCENT_GOLD),
                                ));
                                lhs.spawn((
                                    Text::new(if cjk {
                                        if in_hangar {
                                            "规则: 开局仅解锁【I 级】；小怪只抽【本线下一架】或【平行线同级机】（绝不跨级）；击破小Boss解锁下一级并直接获得当前战机连线下一架（不抽奖）！".to_string()
                                        } else {
                                            format!(
                                                "当前出击: {}  |  已解锁科技等级: {}（击败小Boss解锁下一级）  |  小怪仅限同线下一架或平行线已解锁机型",
                                                run.player_plane,
                                                planes::rank_label(unlocked_rank, true)
                                            )
                                        }
                                    } else {
                                        format!(
                                            "Active: {} | Unlocked: {} | Skirmish = same-line next or parallel unlocked; Mini-Boss = unlock next Rank & direct line grant!",
                                            run.player_plane,
                                            planes::rank_label(unlocked_rank, false)
                                        )
                                    }),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(12.2), ..default() },
                                    TextColor(TEXT_SECONDARY),
                                ));
                            });
                            hdr.spawn((
                                Button,
                                Node {
                                    padding: UiRect::axes(px(16), px(7)),
                                    border: UiRect::all(px(1.5)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.42, 0.12, 0.14, 0.95)),
                                BorderColor::all(ACCENT_RED),
                                UiAction::ToggleTechTree,
                                BtnStyle::Danger,
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    Text::new(if cjk { "× 关闭 (T / Esc)" } else { "X CLOSE (T / Esc)" }),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(13.5), ..default() },
                                    TextColor(Color::WHITE),
                                ));
                            });
                        });

                    // Line Column Headers
                    modal
                        .spawn(Node {
                            width: percent(100),
                            flex_direction: FlexDirection::Row,
                            column_gap: px(10),
                            ..default()
                        })
                        .with_children(|row| {
                            row.spawn(Node { width: px(108), ..default() });
                            for line in &lines {
                                row.spawn((
                                    Node {
                                        flex_grow: 1.0,
                                        flex_basis: px(0),
                                        justify_content: JustifyContent::Center,
                                        padding: UiRect::axes(px(8), px(5)),
                                        border: UiRect::bottom(px(2)),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgba(0.08, 0.14, 0.22, 0.95)),
                                    BorderColor::all(ACCENT_CYAN),
                                ))
                                .with_children(|c| {
                                    c.spawn((
                                        Text::new(if cjk { line.name_zh } else { line.name_ascii }),
                                        TextFont { font: font.clone(), font_size: FontSize::Px(14.0), ..default() },
                                        TextColor(ACCENT_CYAN),
                                    ));
                                });
                            }
                        });

                    // 3 Horizontal Rank Tiers: Rank I / Rank II / Rank III
                    for rank in 1u8..=3u8 {
                        let is_unlocked = in_hangar || rank <= unlocked_rank;
                        let band_border = if is_unlocked {
                            if rank == unlocked_rank && !in_hangar {
                                ACCENT_GOLD
                            } else {
                                Color::srgba(0.28, 0.68, 0.52, 0.85)
                            }
                        } else {
                            Color::srgba(0.45, 0.20, 0.24, 0.72)
                        };
                        let band_bg = if is_unlocked {
                            Color::srgba(0.07, 0.11, 0.17, 0.92)
                        } else {
                            Color::srgba(0.08, 0.06, 0.08, 0.88)
                        };

                        modal
                            .spawn((
                                Node {
                                    width: percent(100),
                                    flex_direction: FlexDirection::Row,
                                    column_gap: px(10),
                                    padding: UiRect::all(px(8)),
                                    border: UiRect::all(px(1.5)),
                                    ..default()
                                },
                                BackgroundColor(band_bg),
                                BorderColor::all(band_border),
                            ))
                            .with_children(|band| {
                                // Left Rank Pillar Label
                                band.spawn((
                                    Node {
                                        width: px(100),
                                        flex_direction: FlexDirection::Column,
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        row_gap: px(4),
                                        padding: UiRect::all(px(6)),
                                        border: UiRect::right(px(1.5)),
                                        ..default()
                                    },
                                    BorderColor::all(band_border),
                                ))
                                .with_children(|rk| {
                                    rk.spawn((
                                        Text::new(planes::rank_label(rank, cjk)),
                                        TextFont { font: font.clone(), font_size: FontSize::Px(17.0), ..default() },
                                        TextColor(if is_unlocked { ACCENT_GOLD } else { ACCENT_CRIMSON }),
                                    ));
                                    rk.spawn((
                                        Text::new(if cjk {
                                            if in_hangar {
                                                match rank {
                                                    1 => "开局解锁",
                                                    2 => "小Boss#1解锁",
                                                    _ => "小Boss#2解锁",
                                                }
                                            } else if is_unlocked {
                                                "已解锁"
                                            } else {
                                                "需击破小Boss"
                                            }
                                        } else if is_unlocked {
                                            "UNLOCKED"
                                        } else {
                                            "LOCKED"
                                        }),
                                        TextFont { font: font.clone(), font_size: FontSize::Px(11.5), ..default() },
                                        TextColor(if is_unlocked { ACCENT_GREEN } else { ACCENT_RED }),
                                    ));
                                });

                                // Parallel Research Line Columns for this Rank
                                for line in &lines {
                                    let rank_planes: Vec<&'static str> = line
                                        .planes
                                        .iter()
                                        .filter(|&&(_, r)| r == rank)
                                        .map(|&(pid, _)| pid)
                                        .collect();
                                    let has_prev_in_line = line.planes.iter().any(|&(_, r)| r < rank);

                                    band.spawn(Node {
                                        flex_grow: 1.0,
                                        flex_basis: px(0),
                                        flex_direction: FlexDirection::Column,
                                        align_items: AlignItems::Center,
                                        justify_content: JustifyContent::Center,
                                        row_gap: px(4),
                                        ..default()
                                    })
                                    .with_children(|col| {
                                        for (pi, &pid) in rank_planes.iter().enumerate() {
                                            if pi > 0 || has_prev_in_line {
                                                col.spawn((
                                                    Text::new("↓"),
                                                    TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                                                    TextColor(if is_unlocked { ACCENT_CYAN } else { TEXT_MUTED }),
                                                ));
                                            }
                                            let is_active = run.player_plane == pid;
                                            let owned_ac = run.squadron.iter().find(|a| a.plane_name == pid);
                                            let is_next = next_on_active.is_some_and(|n| n.plane_id == pid);
                                            let br = plane_br(pid);

                                            let (card_bg, card_border, tag_txt, tag_col) = if is_active {
                                                (
                                                    Color::srgba(0.24, 0.20, 0.07, 0.98),
                                                    ACCENT_GOLD,
                                                    if cjk { "★ 当前出击" } else { "* ACTIVE" }.to_string(),
                                                    ACCENT_GOLD,
                                                )
                                            } else if let Some(ac) = owned_ac {
                                                (
                                                    Color::srgba(0.07, 0.21, 0.14, 0.96),
                                                    ACCENT_GREEN,
                                                    if cjk {
                                                        format!("[已入库] {}级", ac.mod_tier)
                                                    } else {
                                                        format!("[OWNED] T{}", ac.mod_tier)
                                                    },
                                                    ACCENT_GREEN,
                                                )
                                            } else if is_next {
                                                (
                                                    Color::srgba(0.08, 0.20, 0.28, 0.98),
                                                    ACCENT_CYAN,
                                                    if cjk {
                                                        if is_unlocked {
                                                            "→ 本线下一架 (小怪/小Boss可得)"
                                                        } else {
                                                            "→ 本线下一架 (击破小Boss直通!)"
                                                        }
                                                    } else {
                                                        "-> NEXT ON LINE"
                                                    }
                                                    .to_string(),
                                                    ACCENT_CYAN,
                                                )
                                            } else if is_unlocked {
                                                (
                                                    CARD_BG,
                                                    BORDER_SUBTLE,
                                                    if cjk { "平行线可抽" } else { "Parallel Pool" }.to_string(),
                                                    TEXT_SECONDARY,
                                                )
                                            } else {
                                                (
                                                    Color::srgba(0.08, 0.07, 0.09, 0.86),
                                                    Color::srgba(0.32, 0.24, 0.26, 0.65),
                                                    if cjk { "未解锁" } else { "Locked" }.to_string(),
                                                    TEXT_MUTED,
                                                )
                                            };

                                            col.spawn((
                                                Node {
                                                    width: percent(96),
                                                    flex_direction: FlexDirection::Column,
                                                    row_gap: px(2),
                                                    padding: UiRect::axes(px(10), px(5)),
                                                    border: UiRect::all(px(if is_active || is_next { 2.0 } else { 1.0 })),
                                                    ..default()
                                                },
                                                BackgroundColor(card_bg),
                                                BorderColor::all(card_border),
                                            ))
                                            .with_children(|card| {
                                                card.spawn(Node {
                                                    width: percent(100),
                                                    flex_direction: FlexDirection::Row,
                                                    justify_content: JustifyContent::SpaceBetween,
                                                    ..default()
                                                })
                                                .with_children(|top| {
                                                    top.spawn((
                                                        Text::new(pid),
                                                        TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                                                        TextColor(if is_unlocked || is_next { Color::WHITE } else { TEXT_MUTED }),
                                                    ));
                                                    top.spawn((
                                                        Text::new(format!("BR {:.1}", br)),
                                                        TextFont { font: font.clone(), font_size: FontSize::Px(12.0), ..default() },
                                                        TextColor(if is_unlocked { ACCENT_GOLD } else { TEXT_MUTED }),
                                                    ));
                                                });
                                                card.spawn((
                                                    Text::new(tag_txt),
                                                    TextFont { font: font.clone(), font_size: FontSize::Px(11.0), ..default() },
                                                    TextColor(tag_col),
                                                ));
                                            });
                                        }
                                    });
                                }
                            });
                    }
                });
        });
}

// ============================================================================
// Helper: Reusable Top Campaign Status Bar (Nation | Squadron | Gold | Tech Tree)
// ============================================================================

fn spawn_campaign_top_bar(
    root: &mut ChildSpawnerCommands,
    run: &RoguelikeRun,
    title: &str,
    title_col: Color,
    font: &FontSource,
    cjk: bool,
) {
    let nat = if cjk { planes::nation_short_zh(run.nation) } else { run.nation };
    root.spawn((
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            padding: UiRect::axes(px(16), px(8)),
            border: UiRect::bottom(px(2)),
            ..default()
        },
        BackgroundColor(PANEL_BG),
        BorderColor::all(title_col),
    ))
    .with_children(|hdr| {
        hdr.spawn((
            Text::new(title),
            TextFont { font: font.clone(), font_size: FontSize::Px(20.0), ..default() },
            TextColor(title_col),
        ));
        hdr.spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(16),
            ..default()
        })
        .with_children(|right| {
            right.spawn((
                Text::new(if cjk {
                    format!(
                        "阵营: {nat}  |  机库: {} 架 (最高 {} · BR {:.1})  |  金币: {}G",
                        run.squadron.len(),
                        planes::rank_label(run.max_owned_rank(), true),
                        run.max_owned_br(),
                        run.gold
                    )
                } else {
                    format!(
                        "{nat} | Hangar: {} ({} · BR {:.1}) | Gold: {}G",
                        run.squadron.len(),
                        planes::rank_label(run.max_owned_rank(), false),
                        run.max_owned_br(),
                        run.gold
                    )
                }),
                TextFont { font: font.clone(), font_size: FontSize::Px(14.5), ..default() },
                TextColor(TEXT_PRIMARY),
            ));
            spawn_tech_tree_button(right, run, font, cjk);
        });
    });
}

// ============================================================================
// 1. HANGAR READY ROOM (5 Nations × 10-11 Plane Tech Trees!)
// ============================================================================

fn build_hangar_screen(
    commands: &mut Commands,
    run: &RoguelikeRun,
    assist_mode: PilotAssistMode,
    registry: &AircraftRegistry,
    font: &FontSource,
    cjk: bool,
) {
    let selected_spec = registry
        .get(&run.player_plane)
        .or_else(|| registry.specs.first())
        .cloned();
    let nation_planes = planes::planes_in_nation(run.nation);

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(px(18)),
                ..default()
            },
            BackgroundColor(BG_OVERLAY_LIGHT),
            GlobalZIndex(18),
            RoguelikeUiRoot,
        ))
        .with_children(|root| {
            // Top Title Bar
            root.spawn((
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(px(18), px(10)),
                    border: UiRect::bottom(px(2)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor::all(BORDER_ACTIVE),
            ))
            .with_children(|hdr| {
                hdr.spawn((
                    Text::new(if cjk {
                        "欧洲战区空战肉鸽  ·  选定阵营，组建中队剑指柏林！"
                    } else {
                        "WWII EUROPE AIR ROGUELIKE - BUILD YOUR SQUADRON & CONQUER BERLIN"
                    }),
                    TextFont { font: font.clone(), font_size: FontSize::Px(21.0), ..default() },
                    TextColor(ACCENT_GOLD),
                ));
                hdr.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(12),
                    ..default()
                })
                .with_children(|rhs| {
                    rhs.spawn((
                        Text::new(if cjk {
                            "53 款战雷 2.61 真实 BR 机型  |  一二三级科技树  |  上帝视角简报"
                        } else {
                            "53 WT 2.61 Fighters | Rank I-III Tech Tree | 3D Briefing"
                        }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                        TextColor(TEXT_SECONDARY),
                    ));
                    spawn_tech_tree_button(rhs, run, font, cjk);
                });
            });

            // Middle: Left Starter / Nation Selector + Right Tech Tree & Specs
            root.spawn(Node {
                width: percent(100),
                flex_grow: 1.0,
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::vertical(px(10)),
                ..default()
            })
            .with_children(|mid| {
                // LEFT: 5 Nation Starters
                mid.spawn((
                    Node {
                        width: px(330),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(7),
                        padding: UiRect::all(px(14)),
                        border: UiRect::all(px(1.5)),
                        ..default()
                    },
                    BackgroundColor(PANEL_BG),
                    BorderColor::all(BORDER_SUBTLE),
                ))
                .with_children(|col| {
                    col.spawn((
                        Text::new(if cjk {
                            "选择初始阵营与首发战机（锁定本局本国掉落池）"
                        } else {
                            "SELECT NATION & STARTER FIGHTER"
                        }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(14.0), ..default() },
                        TextColor(ACCENT_GOLD),
                    ));
                    for (idx, &name) in STARTER_PLANES.iter().enumerate() {
                        let sel = run.player_plane == name;
                        let br = plane_br(name);
                        let nat = crate::roguelike::plane_nation(name);
                        let nat_cnt = planes::planes_in_nation(nat).len();
                        let nat_zh = planes::nation_short_zh(nat);
                        col.spawn((
                            Button,
                            Node {
                                width: percent(100),
                                flex_direction: FlexDirection::Column,
                                row_gap: px(2),
                                padding: UiRect::axes(px(12), px(8)),
                                border: UiRect::all(px(if sel { 2.0 } else { 1.0 })),
                                ..default()
                            },
                            BackgroundColor(if sel { CARD_SELECTED } else { CARD_BG }),
                            BorderColor::all(if sel { BORDER_ACTIVE } else { BORDER_SUBTLE }),
                            UiAction::HangarSelectPlane(idx),
                            BtnStyle::Card { selected: sel },
                        ))
                        .with_children(|card| {
                            card.spawn((
                                Text::new(format!("[{nat_zh}] {name}   BR {br:.1}")),
                                TextFont { font: font.clone(), font_size: FontSize::Px(15.5), ..default() },
                                TextColor(if sel { ACCENT_GOLD } else { TEXT_PRIMARY }),
                            ));
                            card.spawn((
                                Text::new(if cjk {
                                    format!("本国收集池：{nat_cnt} 款战机（BR 1.3 → 6.0+ 末代螺旋桨）")
                                } else {
                                    format!("Nation pool: {nat_cnt} aircraft (BR 1.3 -> 6.0+)")
                                }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(12.0), ..default() },
                                TextColor(TEXT_SECONDARY),
                            ));
                        });
                    }
                });

                // RIGHT: Dossier + Full Nation Tech Tree Preview
                mid.spawn((
                    Node {
                        width: px(420),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(8),
                        padding: UiRect::all(px(14)),
                        border: UiRect::all(px(1.5)),
                        ..default()
                    },
                    BackgroundColor(PANEL_BG),
                    BorderColor::all(BORDER_SUBTLE),
                ))
                .with_children(|col| {
                    let brief = tactical_brief(&run.player_plane);
                    col.spawn((
                        Text::new(format!(
                            "{}  ·  {}  [BR {:.1}]",
                            run.player_plane,
                            planes::nation_label_zh(run.nation),
                            plane_br(&run.player_plane)
                        )),
                        TextFont { font: font.clone(), font_size: FontSize::Px(16.5), ..default() },
                        TextColor(ACCENT_GOLD),
                    ));
                    if let Some(ref spec) = selected_spec {
                        let bars = stat_bars_for_spec(spec);
                        let labels = if cjk {
                            ["俯冲极速", "推重爬升", "翼载盘旋", "高速滚转"]
                        } else {
                            ["Vne Speed", "Climb/Pwr", "Turn", "Roll"]
                        };
                        for i in 0..4 {
                            col.spawn(Node {
                                width: percent(100),
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: px(8),
                                ..default()
                            })
                            .with_children(|row| {
                                row.spawn((
                                    Node { width: px(72), ..default() },
                                    Text::new(labels[i]),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(12.0), ..default() },
                                    TextColor(TEXT_SECONDARY),
                                ));
                                row.spawn((
                                    Node { flex_grow: 1.0, height: px(8), ..default() },
                                    BackgroundColor(Color::srgba(0.04, 0.06, 0.10, 0.92)),
                                ))
                                .with_children(|tr| {
                                    tr.spawn((
                                        Node { width: percent(bars[i].0 * 100.0), height: percent(100), ..default() },
                                        BackgroundColor(ACCENT_CYAN),
                                    ));
                                });
                                row.spawn((
                                    Node { width: px(110), ..default() },
                                    Text::new(&bars[i].1),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(11.5), ..default() },
                                    TextColor(TEXT_PRIMARY),
                                ));
                            });
                        }
                    }
                    col.spawn((
                        Text::new(if cjk { brief.ai_verdict_zh } else { brief.ai_verdict_ascii }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(12.5), ..default() },
                        TextColor(TEXT_PRIMARY),
                    ));

                    // Nation Collect Pool Ladder
                    col.spawn((
                        Node {
                            width: percent(100),
                            flex_direction: FlexDirection::Column,
                            row_gap: px(3),
                            padding: UiRect::all(px(8)),
                            border: UiRect::all(px(1)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.05, 0.08, 0.13, 0.92)),
                        BorderColor::all(BORDER_SUBTLE),
                    ))
                    .with_children(|tree| {
                        tree.spawn((
                            Text::new(if cjk {
                                format!("本局【{}】可收集机型科技树 ({} 架):", planes::nation_short_zh(run.nation), nation_planes.len())
                            } else {
                                format!("{} Collectible Tech Tree ({} aircraft):", run.nation, nation_planes.len())
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(12.5), ..default() },
                            TextColor(ACCENT_CYAN),
                        ));
                        let mut sorted = nation_planes.clone();
                        sorted.sort_by(|a, b| a.battle_rating.total_cmp(&b.battle_rating));
                        let line = sorted
                            .iter()
                            .map(|p| format!("{}({:.1})", p.id, p.battle_rating))
                            .collect::<Vec<_>>()
                            .join("  →  ");
                        tree.spawn((
                            Text::new(line),
                            TextFont { font: font.clone(), font_size: FontSize::Px(11.5), ..default() },
                            TextColor(TEXT_SECONDARY),
                        ));
                    });
                });
            });

            // Bottom Launch Bar (AI Assist Mode + Deploy!)
            root.spawn((
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(px(16), px(10)),
                    border: UiRect::top(px(1.5)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor::all(BORDER_SUBTLE),
            ))
            .with_children(|bot| {
                bot.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(8),
                    ..default()
                })
                .with_children(|grp| {
                    grp.spawn((
                        Text::new(if cjk { "空战辅助档位 (Tab):" } else { "AI Assist (Tab):" }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(13.5), ..default() },
                        TextColor(TEXT_SECONDARY),
                    ));
                    for mode in [PilotAssistMode::Advisor, PilotAssistMode::Autopilot, PilotAssistMode::Off] {
                        let sel = assist_mode == mode;
                        grp.spawn((
                            Button,
                            Node {
                                padding: UiRect::axes(px(12), px(6)),
                                border: UiRect::all(px(if sel { 2.0 } else { 1.0 })),
                                ..default()
                            },
                            BackgroundColor(if sel { CARD_SELECTED } else { BTN_SECONDARY_BG }),
                            BorderColor::all(if sel { ACCENT_GOLD } else { BORDER_SUBTLE }),
                            UiAction::HangarSetAssist(mode),
                            BtnStyle::Card { selected: sel },
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(mode.short_tag(cjk)),
                                TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                                TextColor(if sel { ACCENT_GOLD } else { TEXT_PRIMARY }),
                            ));
                        });
                    }
                });

                bot.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(px(28), px(11)),
                        border: UiRect::all(px(2)),
                        ..default()
                    },
                    BackgroundColor(BTN_PRIMARY_BG),
                    BorderColor::all(ACCENT_GOLD),
                    UiAction::HangarStartCampaign,
                    BtnStyle::Primary,
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(if cjk {
                            "开启欧洲战役 · 组建中队剑指柏林 (Enter)"
                        } else {
                            "DEPLOY TO EUROPE CAMPAIGN (Enter)"
                        }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(17.0), ..default() },
                        TextColor(Color::WHITE),
                    ));
                });
            });
        });
}

// ============================================================================
// 2. WWII EUROPE STRATEGIC ROUTE MAP (Ireland / Corsica / North Africa -> Berlin!)
// ============================================================================

fn build_route_map_screen(
    commands: &mut Commands,
    run: &RoguelikeRun,
    europe_tex: Option<&EuropeMapTexture>,
    font: &FontSource,
    cjk: bool,
) {
    let reachable = run.reachable_nodes();
    let sel_id = run.selected_node.or_else(|| reachable.first().copied());
    let sel_node = sel_id.and_then(|id| run.map.nodes.get(id));

    const CANVAS_W: f32 = 860.0;
    const CANVAS_H: f32 = 500.0;

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(px(14)),
                row_gap: px(8),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.05, 0.08, 0.90)),
            GlobalZIndex(18),
            RoguelikeUiRoot,
        ))
        .with_children(|root| {
            spawn_campaign_top_bar(
                root,
                run,
                if cjk {
                    "二战欧洲战区航线图  ·  爱尔兰 / 科西嘉 / 北非 → 德国柏林"
                } else {
                    "WWII EUROPE ROUTE MAP - IRELAND / CORSICA / NORTH AFRICA -> BERLIN"
                },
                ACCENT_GOLD,
                font,
                cjk,
            );

            if !run.status_banner.is_empty() {
                root.spawn((
                    Node {
                        width: percent(100),
                        padding: UiRect::axes(px(14), px(5)),
                        border: UiRect::left(px(3)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.08, 0.16, 0.12, 0.92)),
                    BorderColor::all(ACCENT_GREEN),
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(&run.status_banner),
                        TextFont { font: font.clone(), font_size: FontSize::Px(13.5), ..default() },
                        TextColor(ACCENT_GREEN),
                    ));
                });
            }

            // Middle: Left WWII Europe Map Canvas + Right POI & Squadron Intel Panel
            root.spawn(Node {
                width: percent(100),
                flex_grow: 1.0,
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: px(12),
                ..default()
            })
            .with_children(|mid| {
                // LEFT: WWII Europe Coastline Canvas with Slay-the-Spire POI Graph!
                mid.spawn((
                    Node {
                        width: px(CANVAS_W),
                        height: px(CANVAS_H),
                        position_type: PositionType::Relative,
                        border: UiRect::all(px(2)),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.06, 0.12, 0.19)),
                    BorderColor::all(BORDER_ACTIVE),
                ))
                .with_children(|canvas| {
                    // Procedural WWII Europe Coastline Image Background!
                    if let Some(tex) = europe_tex {
                        canvas.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(0),
                                top: px(0),
                                width: px(CANVAS_W),
                                height: px(CANVAS_H),
                                ..default()
                            },
                            ImageNode::new(tex.handle.clone()),
                        ));
                    }

                    // Geographic landmark watermarks
                    let labels: &[(f32, f32, &str, Color)] = &[
                        (0.06, 0.13, if cjk { "爱尔兰起点" } else { "IRELAND" }, ACCENT_CYAN),
                        (0.24, 0.18, if cjk { "不列颠" } else { "BRITAIN" }, TEXT_MUTED),
                        (0.32, 0.48, if cjk { "法兰西" } else { "FRANCE" }, TEXT_MUTED),
                        (0.55, 0.77, if cjk { "科西嘉起点" } else { "CORSICA" }, ACCENT_CYAN),
                        (0.54, 0.94, if cjk { "北非突尼斯起点" } else { "NORTH AFRICA" }, ACCENT_CYAN),
                        (0.82, 0.67, if cjk { "意大利" } else { "ITALY" }, TEXT_MUTED),
                        (0.75, 0.14, if cjk { "※ 德国柏林 (终局)" } else { "* BERLIN" }, ACCENT_CRIMSON),
                    ];
                    for &(lx, ly, txt, col) in labels {
                        canvas.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(lx * CANVAS_W),
                                top: px(ly * CANVAS_H),
                                ..default()
                            },
                            Text::new(txt),
                            TextFont { font: font.clone(), font_size: FontSize::Px(11.5), ..default() },
                            TextColor(col.with_alpha(0.82)),
                        ));
                    }

                    // Draw route edges between connected European POIs (clean segmented dots/bars!)
                    for src in &run.map.nodes {
                        let x0 = src.map_x * CANVAS_W;
                        let y0 = src.map_y * CANVAS_H;
                        for &dst_id in &src.next {
                            let dst = &run.map.nodes[dst_id];
                            let x1 = dst.map_x * CANVAS_W;
                            let y1 = dst.map_y * CANVAS_H;
                            let is_active_edge = run.current_node == Some(src.id) && reachable.contains(&dst_id);
                            let is_done_edge = src.cleared && dst.visited;
                            let edge_col = if is_active_edge {
                                ACCENT_GOLD
                            } else if is_done_edge {
                                ACCENT_GREEN
                            } else {
                                Color::srgba(0.68, 0.78, 0.88, 0.34)
                            };
                            let steps = 9;
                            for s in 1..steps {
                                let t = s as f32 / steps as f32;
                                let px_x = x0 + (x1 - x0) * t;
                                let px_y = y0 + (y1 - y0) * t;
                                let sz = if is_active_edge { 4.5 } else { 2.6 };
                                canvas.spawn((
                                    Node {
                                        position_type: PositionType::Absolute,
                                        left: px(px_x - sz * 0.5),
                                        top: px(px_y - sz * 0.5),
                                        width: px(sz),
                                        height: px(sz),
                                        ..default()
                                    },
                                    BackgroundColor(edge_col),
                                ));
                            }
                        }
                    }

                    // Draw interactive POI nodes on the Europe Map!
                    for node in &run.map.nodes {
                        let is_reach = reachable.contains(&node.id);
                        let is_sel = sel_id == Some(node.id);
                        let is_boss = node.tier == RoomTier::BigBoss;
                        let w = if is_boss { 76.0 } else { 54.0 };
                        let h = if is_boss { 36.0 } else { 28.0 };
                        let left = (node.map_x * CANVAS_W - w * 0.5).clamp(4.0, CANVAS_W - w - 4.0);
                        let top = (node.map_y * CANVAS_H - h * 0.5).clamp(4.0, CANVAS_H - h - 4.0);
                        let (bg, border) = node_colors(node.tier, is_reach, is_sel, node.cleared);
                        let glyph = match node.tier {
                            RoomTier::Skirmish => "◆",
                            RoomTier::Event => "?",
                            RoomTier::MiniBoss => "★",
                            RoomTier::RepairHangar => "+",
                            RoomTier::BlackMarket => "$",
                            RoomTier::BigBoss => "※",
                        };
                        let label = if node.cleared {
                            format!("√{}", node.tier.short_badge(cjk))
                        } else {
                            format!("{glyph}{}", node.tier.short_badge(cjk))
                        };
                        canvas
                            .spawn((
                                Button,
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: px(left),
                                    top: px(top),
                                    width: px(w),
                                    height: px(h),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    border: UiRect::all(px(if is_sel || is_reach { 2.0 } else { 1.0 })),
                                    ..default()
                                },
                                BackgroundColor(bg),
                                BorderColor::all(border),
                                UiAction::MapSelectNode(node.id),
                                BtnStyle::Node {
                                    tier: node.tier,
                                    reachable: is_reach,
                                    selected: is_sel,
                                    cleared: node.cleared,
                                },
                            ))
                            .with_children(|btn| {
                                btn.spawn((
                                    Text::new(label),
                                    TextFont {
                                        font: font.clone(),
                                        font_size: FontSize::Px(if is_boss { 13.5 } else { 11.5 }),
                                        ..default()
                                    },
                                    TextColor(if is_sel {
                                        ACCENT_GOLD
                                    } else if is_reach || node.cleared || is_boss {
                                        Color::WHITE
                                    } else {
                                        TEXT_SECONDARY
                                    }),
                                ));
                            });
                    }
                });

                // RIGHT: Selected POI Intel + Squadron Roster Status + Launch Button
                mid.spawn((
                    Node {
                        flex_grow: 1.0,
                        height: px(CANVAS_H),
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::SpaceBetween,
                        padding: UiRect::all(px(14)),
                        border: UiRect::all(px(1.5)),
                        ..default()
                    },
                    BackgroundColor(PANEL_BG),
                    BorderColor::all(BORDER_SUBTLE),
                ))
                .with_children(|side| {
                    // Top: Selected POI Dossier
                    side.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(6),
                        ..default()
                    })
                    .with_children(|top| {
                        let depth_now = run.current_node.map_or(0, |id| run.map.nodes[id].col + 1);
                        top.spawn((
                            Text::new(if cjk {
                                format!("推进进度：第 {depth_now} / {MAP_COLUMNS} 站（各航线站数完全一致）")
                            } else {
                                format!("Progress: Stop {depth_now} / {MAP_COLUMNS} (Uniform depth)")
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                            TextColor(ACCENT_CYAN),
                        ));
                        if let Some(node) = sel_node {
                            let region = if cjk { &node.region_zh } else { &node.region_ascii };
                            top.spawn((
                                Text::new(format!("{}  ·  {}", region, node.tier.label(cjk))),
                                TextFont { font: font.clone(), font_size: FontSize::Px(16.5), ..default() },
                                TextColor(ACCENT_GOLD),
                            ));
                            top.spawn((
                                Text::new(node.tier.briefing_intel(cjk)),
                                TextFont { font: font.clone(), font_size: FontSize::Px(12.5), ..default() },
                                TextColor(TEXT_PRIMARY),
                            ));
                        }

                        // Legend
                        top.spawn((
                            Text::new(if cjk {
                                "图例: ◆小怪  ?事件  ★王牌小Boss  +维修机库  $黑市商店  ※柏林大Boss"
                            } else {
                                "Legend: ◆Skirmish ?Event ★Ace +Hangar $Shop ※Berlin"
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(11.5), ..default() },
                            TextColor(TEXT_MUTED),
                        ));

                        // Squadron Hangar Roster
                        top.spawn((
                            Node {
                                width: percent(100),
                                flex_direction: FlexDirection::Column,
                                row_gap: px(3),
                                padding: UiRect::all(px(8)),
                                border: UiRect::all(px(1)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.05, 0.08, 0.13, 0.92)),
                            BorderColor::all(BORDER_SUBTLE),
                        ))
                        .with_children(|sq| {
                            sq.spawn((
                                Text::new(if cjk {
                                    format!("当前中队机库（{} 架 · 战后不自动维修）:", run.squadron.len())
                                } else {
                                    format!("Squadron Hangar ({} planes):", run.squadron.len())
                                }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(12.5), ..default() },
                                TextColor(ACCENT_GOLD),
                            ));
                            for a in run.squadron.iter().take(7) {
                                let hp = a.hull_percent(&run.buffs);
                                let hp_col = if hp >= 80 {
                                    ACCENT_GREEN
                                } else if hp >= 45 {
                                    ACCENT_ORANGE
                                } else {
                                    ACCENT_RED
                                };
                                sq.spawn((
                                    Text::new(format!(
                                        "● {} [BR {:.1}] | {} | HP {}%",
                                        a.plane_name,
                                        a.br(),
                                        a.tier_label(cjk),
                                        hp
                                    )),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(11.5), ..default() },
                                    TextColor(hp_col),
                                ));
                            }
                        });
                    });

                    // Bottom Action Buttons
                    side.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(7),
                        width: percent(100),
                        ..default()
                    })
                    .with_children(|acts| {
                        acts.spawn((
                            Button,
                            Node {
                                width: percent(100),
                                justify_content: JustifyContent::Center,
                                padding: UiRect::vertical(px(11)),
                                border: UiRect::all(px(2)),
                                ..default()
                            },
                            BackgroundColor(BTN_PRIMARY_BG),
                            BorderColor::all(ACCENT_GOLD),
                            UiAction::MapLaunchSelected,
                            BtnStyle::Primary,
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(if cjk {
                                    "飞赴所选兴趣点 (Enter / 双击节点)"
                                } else {
                                    "ENTER SELECTED POI (Enter)"
                                }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(15.5), ..default() },
                                TextColor(Color::WHITE),
                            ));
                        });
                        acts.spawn((
                            Button,
                            Node {
                                width: percent(100),
                                justify_content: JustifyContent::Center,
                                padding: UiRect::vertical(px(6)),
                                border: UiRect::all(px(1)),
                                ..default()
                            },
                            BackgroundColor(BTN_SECONDARY_BG),
                            BorderColor::all(BORDER_SUBTLE),
                            UiAction::MapReturnHangar,
                            BtnStyle::Secondary,
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(if cjk { "放弃本局并返回阵营机库" } else { "Return to Hangar" }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(12.5), ..default() },
                                TextColor(TEXT_SECONDARY),
                            ));
                        });
                    });
                });
            });
        });
}

// ============================================================================
// 3. GOD'S-EYE 3D PRE-COMBAT BRIEFING (Top-Row Squadron Picker + Energy Hemisphere!)
// ============================================================================

fn build_briefing_screen(
    commands: &mut Commands,
    run: &RoguelikeRun,
    registry: &AircraftRegistry,
    font: &FontSource,
    cjk: bool,
) {
    let Some(enc) = run.active_encounter.as_ref() else {
        return;
    };
    let mut active_spec = registry
        .get(&run.player_plane)
        .or_else(|| registry.specs.first())
        .cloned()
        .unwrap_or_else(|| AircraftSpec::from_config(&openthunder::plane_config::default_planes()[0]));
    run.apply_upgrades_to_spec(&mut active_spec);
    let env = run.briefing.evaluate_encounter(
        &active_spec,
        run.buffs.next_room_alt_bonus_m,
        &enc.enemies,
        |name| registry.get(name).cloned(),
    );

    // Light translucent layout so the LIVE 3D Energy Hemisphere & Enemy Markers shine in the center!
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(px(14)),
                ..default()
            },
            GlobalZIndex(18),
            RoguelikeUiRoot,
        ))
        .with_children(|root| {
            // === TOP ROW (Req #2): Clickable Squadron Aircraft Selector Bar! ===
            root.spawn((
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6),
                    padding: UiRect::axes(px(14), px(10)),
                    border: UiRect::bottom(px(2)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.07, 0.12, 0.90)),
                BorderColor::all(ACCENT_GOLD),
            ))
            .with_children(|top| {
                top.spawn(Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new(if cjk {
                            format!(
                                "上帝视角飞行简报  ·  {}  （点击上方机库战机切换出击机型，观察己方虚拟机场前向爬升椭圆与优势变化！）",
                                enc.title_zh
                            )
                        } else {
                            format!("TACTICAL BRIEFING - {} (Pick aircraft to compare climb ellipsoid!)", enc.title_ascii)
                        }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(16.0), ..default() },
                        TextColor(ACCENT_GOLD),
                    ));
                    hdr.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: px(12),
                        ..default()
                    })
                    .with_children(|rhs| {
                        spawn_tech_tree_button(rhs, run, font, cjk);
                    });
                });

                // Top Row: Every collected aircraft in `run.squadron`!
                top.spawn(Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: px(8),
                    row_gap: px(6),
                    ..default()
                })
                .with_children(|row| {
                    for (idx, ac) in run.squadron.iter().enumerate() {
                        let sel = idx == run.active_aircraft_idx;
                        let hp = ac.hull_percent(&run.buffs);
                        let hp_col = if hp >= 80 {
                            ACCENT_GREEN
                        } else if hp >= 45 {
                            ACCENT_ORANGE
                        } else {
                            ACCENT_RED
                        };
                        row.spawn((
                            Button,
                            Node {
                                flex_direction: FlexDirection::Column,
                                padding: UiRect::axes(px(10), px(6)),
                                border: UiRect::all(px(if sel { 2.0 } else { 1.0 })),
                                ..default()
                            },
                            BackgroundColor(if sel { CARD_SELECTED } else { CARD_BG }),
                            BorderColor::all(if sel { ACCENT_GOLD } else { BORDER_SUBTLE }),
                            UiAction::BriefingSelectSquadron(idx),
                            BtnStyle::Card { selected: sel },
                        ))
                        .with_children(|card| {
                            card.spawn((
                                Text::new(format!(
                                    "[{}] {}  {} · BR {:.1}",
                                    idx + 1,
                                    ac.plane_name,
                                    planes::rank_label(ac.tech_rank(), cjk),
                                    ac.br()
                                )),
                                TextFont { font: font.clone(), font_size: FontSize::Px(13.5), ..default() },
                                TextColor(if sel { ACCENT_GOLD } else { TEXT_PRIMARY }),
                            ));
                            card.spawn((
                                Text::new(format!("{}  |  HP {}%", ac.tier_label(cjk), hp)),
                                TextFont { font: font.clone(), font_size: FontSize::Px(11.5), ..default() },
                                TextColor(hp_col),
                            ));
                        });
                    }
                });
            });

            // === MIDDLE LEFT: Enemy Formation Recon Card (Count + Positions!) ===
            root.spawn(Node {
                width: percent(100),
                flex_grow: 1.0,
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::FlexStart,
                padding: UiRect::vertical(px(10)),
                ..default()
            })
            .with_children(|mid| {
                // Enemy Count & Formation Positioning Panel (Req #1)
                mid.spawn((
                    Node {
                        width: px(320),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(5),
                        padding: UiRect::all(px(12)),
                        border: UiRect::left(px(3)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.08, 0.13, 0.86)),
                    BorderColor::all(ACCENT_CRIMSON),
                ))
                .with_children(|pan| {
                    pan.spawn((
                        Text::new(if cjk {
                            format!("雷达敌情侦察 · 敌机总数：{} 架", enc.enemies.len())
                        } else {
                            format!("ENEMY RECON: {} HOSTILES", enc.enemies.len())
                        }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(15.0), ..default() },
                        TextColor(ACCENT_CRIMSON),
                    ));
                    for (i, slot) in enc.enemies.iter().enumerate() {
                        let Some(est) = env.enemies.get(i) else {
                            continue;
                        };
                        let wave = if slot.stagger_m < 100.0 {
                            if cjk { "主波" } else { "Lead" }
                        } else if cjk {
                            "增援"
                        } else {
                            "Wave"
                        };
                        let intent = if cjk { est.ai_intent_zh } else { est.ai_intent_ascii };
                        pan.spawn((
                            Text::new(if cjk {
                                format!(
                                    "{}. {} [{wave}]  爬升 {:.1}m/s\n   冠军AI预估: {intent} | 高度 {:.0}m | 空速 {:.0}km/h",
                                    i + 1,
                                    &slot.callsign_zh,
                                    est.vy_max_mps,
                                    est.pos.y,
                                    est.speed_mps * 3.6
                                )
                            } else {
                                format!(
                                    "{}. {} [{wave}] Vy {:.1}m/s\n   AI Est: {intent} | {:.0}m | {:.0}km/h",
                                    i + 1,
                                    &slot.callsign_ascii,
                                    est.vy_max_mps,
                                    est.pos.y,
                                    est.speed_mps * 3.6
                                )
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(11.8), ..default() },
                            TextColor(TEXT_PRIMARY),
                        ));
                    }
                    pan.spawn((
                        Text::new(if cjk {
                            "3D 示意: 绿跑道=我方虚拟机场 | 蓝青扇形椭球=前向爬升性能包线 | 金线=起飞爬升航迹 | 红跑道/红线=敌机同步起飞预估 | Q/E 旋视角"
                        } else {
                            "3D Key: Green=Friendly Field | Blue Sector=Climb Ellipsoid | Red=Enemy Field & Climb | Q/E Orbit"
                        }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(11.0), ..default() },
                        TextColor(TEXT_MUTED),
                    ));
                });

                // Live Airfield Climb Energy Advantage Panel (Right)
                mid.spawn((
                    Node {
                        width: px(340),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(5),
                        padding: UiRect::all(px(12)),
                        border: UiRect::right(px(3)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.08, 0.13, 0.88)),
                    BorderColor::all(ACCENT_CYAN),
                ))
                .with_children(|en| {
                    en.spawn((
                        Text::new(if cjk {
                            format!("对向机场同步起飞推演 · {}", run.player_plane)
                        } else {
                            format!("AIRFIELD CLIMB VS ENEMY - {}", run.player_plane)
                        }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(14.5), ..default() },
                        TextColor(ACCENT_CYAN),
                    ));
                    let lead_alt = env.enemies.first().map_or(1400.0, |e| e.pos.y);
                    let lead_spd = env.enemies.first().map_or(380.0, |e| e.speed_mps * 3.6);
                    en.spawn((
                        Text::new(if cjk {
                            format!(
                                "本机爬升性能: {:.1} m/s（椭球顶高 +{:.0} m）\n我机接敌: 高度 {:.0} m | 空速 {:.0} km/h\n敌长机预估: 高度 {:.0} m | 空速 {:.0} km/h\n高度优势: {:+.0} m  |  速度优势: {:+.0} km/h\n接敌距离: {:.0} m  |  总比能优势: {:+.0} m",
                                env.player_vy_max_mps,
                                env.player_r_vert,
                                env.player_pos.y,
                                env.entry_speed_mps * 3.6,
                                lead_alt,
                                lead_spd,
                                env.alt_advantage_m,
                                env.speed_advantage_mps * 3.6,
                                env.standoff_dist_m,
                                env.energy_advantage_m
                            )
                        } else {
                            format!(
                                "Climb: {:.1} m/s (Max +{:.0}m)\nYou: {:.0}m @ {:.0} km/h | Lead: {:.0}m @ {:.0} km/h\nDelta Alt: {:+.0}m | Delta Spd: {:+.0} km/h\nStandoff: {:.0}m | Energy Adv: {:+.0}m",
                                env.player_vy_max_mps,
                                env.player_r_vert,
                                env.player_pos.y,
                                env.entry_speed_mps * 3.6,
                                lead_alt,
                                lead_spd,
                                env.alt_advantage_m,
                                env.speed_advantage_mps * 3.6,
                                env.standoff_dist_m,
                                env.energy_advantage_m
                            )
                        }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(12.2), ..default() },
                        TextColor(TEXT_PRIMARY),
                    ));
                    let (verdict, v_col) = if env.energy_advantage_m >= 220.0 {
                        (
                            if cjk { "★ 能量占优：占据高位/速度主导权，可先手俯冲压制！" } else { "* ENERGY ADVANTAGE: Dominate merge!" },
                            ACCENT_GREEN,
                        )
                    } else if env.energy_advantage_m <= -220.0 {
                        (
                            if cjk { "▲ 能量劣势：敌机爬升更凶，建议调高爬升角或侧爬避开正面！" } else { "! ENERGY DEFICIT: Consider steeper climb or side-climb!" },
                            ACCENT_ORANGE,
                        )
                    } else {
                        (
                            if cjk { "◆ 势均力敌：双方接敌总能量接近，可按机型优劣决定抢高或抢速" } else { "* EVEN ENERGY: Pick altitude vs speed for your airframe" },
                            ACCENT_GOLD,
                        )
                    };
                    en.spawn((
                        Text::new(verdict),
                        TextFont { font: font.clone(), font_size: FontSize::Px(12.0), ..default() },
                        TextColor(v_col),
                    ));
                });
            });

            // === BOTTOM CONTROL DOCK: Altitude + Approach Azimuth + LAUNCH ===
            root.spawn((
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(px(14), px(10)),
                    border: UiRect::top(px(2)),
                    column_gap: px(12),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.07, 0.12, 0.92)),
                BorderColor::all(BORDER_ACTIVE),
            ))
            .with_children(|dock| {
                dock.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6),
                    ..default()
                })
                .with_children(|ctrls| {
                    // Row 1: Altitude Steps
                    ctrls.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: px(6),
                        ..default()
                    })
                    .with_children(|r| {
                        r.spawn((
                            Text::new(if cjk { "出击高度 (W/S):" } else { "Altitude (W/S):" }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                            TextColor(ACCENT_CYAN),
                        ));
                        let alt_names = if cjk {
                            ["贴地高速", "低空 25%", "中空 50%", "高空 75%", "顶点压制"]
                        } else {
                            ["Low Fast", "25%", "Mid 50%", "75%", "Peak High"]
                        };
                        for (i, lbl) in alt_names.iter().enumerate() {
                            let target = (i as f32) * 0.25;
                            let sel = (run.briefing.alt_frac - target).abs() < 0.12;
                            r.spawn((
                                Button,
                                Node {
                                    padding: UiRect::axes(px(10), px(5)),
                                    border: UiRect::all(px(if sel { 2.0 } else { 1.0 })),
                                    ..default()
                                },
                                BackgroundColor(if sel { CARD_SELECTED } else { BTN_SECONDARY_BG }),
                                BorderColor::all(if sel { ACCENT_GOLD } else { BORDER_SUBTLE }),
                                UiAction::BriefingSetAlt(i as u8),
                                BtnStyle::Card { selected: sel },
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    Text::new(*lbl),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(12.0), ..default() },
                                    TextColor(if sel { ACCENT_GOLD } else { TEXT_PRIMARY }),
                                ));
                            });
                        }
                    });

                    // Row 2: Forward Side-Climb Heading (ONLY forward sector -45°..+45° toward enemy!)
                    ctrls.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: px(6),
                        ..default()
                    })
                    .with_children(|r| {
                        r.spawn((
                            Text::new(if cjk { "前向航向 (A/D):" } else { "Climb Heading (A/D):" }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                            TextColor(ACCENT_GOLD),
                        ));
                        let az_opts: &[(i16, &str)] = &[
                            (-45, if cjk { "左翼侧爬 -45°" } else { "-45° Port" }),
                            (-22, if cjk { "左偏爬升 -22°" } else { "-22° Left" }),
                            (0, if cjk { "正面直冲 0°" } else { "0° Direct" }),
                            (22, if cjk { "右偏爬升 +22°" } else { "+22° Right" }),
                            (45, if cjk { "右翼侧爬 +45°" } else { "+45° Stbd" }),
                        ];
                        for &(deg, lbl) in az_opts {
                            let sel = (run.briefing.azimuth_deg - deg as f32).abs() < 12.0;
                            r.spawn((
                                Button,
                                Node {
                                    padding: UiRect::axes(px(10), px(5)),
                                    border: UiRect::all(px(if sel { 2.0 } else { 1.0 })),
                                    ..default()
                                },
                                BackgroundColor(if sel { CARD_SELECTED } else { BTN_SECONDARY_BG }),
                                BorderColor::all(if sel { ACCENT_GOLD } else { BORDER_SUBTLE }),
                                UiAction::BriefingSetAz(deg),
                                BtnStyle::Card { selected: sel },
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    Text::new(lbl),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(12.0), ..default() },
                                    TextColor(if sel { ACCENT_GOLD } else { TEXT_PRIMARY }),
                                ));
                            });
                        }
                    });
                });

                // Launch Combat Button!
                dock.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(px(28), px(14)),
                        border: UiRect::all(px(2)),
                        ..default()
                    },
                    BackgroundColor(BTN_PRIMARY_BG),
                    BorderColor::all(ACCENT_GOLD),
                    UiAction::BriefingLaunch,
                    BtnStyle::Primary,
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(if cjk {
                            "确认方案 · 立即出击 (Enter)"
                        } else {
                            "LAUNCH SORTIE (Enter)"
                        }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(17.5), ..default() },
                        TextColor(Color::WHITE),
                    ));
                });
            });
        });
}

// ============================================================================
// 4. POST-COMBAT NATION-LOCKED AIRCRAFT DROPS & GOLD (Req #5 & #7)
// ============================================================================

fn build_post_combat_drop_screen(
    commands: &mut Commands,
    run: &RoguelikeRun,
    registry: &AircraftRegistry,
    font: &FontSource,
    cjk: bool,
) {
    let nat_zh = planes::nation_short_zh(run.nation);
    let rank_txt = planes::rank_label(run.unlocked_tech_rank, cjk);

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(px(20)),
                row_gap: px(12),
                ..default()
            },
            BackgroundColor(BG_OVERLAY),
            GlobalZIndex(18),
            RoguelikeUiRoot,
        ))
        .with_children(|root| {
            // === BRANCH A: Mini-Boss Direct Tech-Tree Promotion (NO LOTTERY!) ===
            if let Some(ref grant) = run.pending_miniboss_grant {
                spawn_campaign_top_bar(
                    root,
                    run,
                    if cjk {
                        "★ 王牌小Boss击破  ·  科技树直通晋升（免抽奖）！"
                    } else {
                        "* MINI-BOSS DEFEATED - DIRECT TECH TREE PROMOTION!"
                    },
                    ACCENT_GOLD,
                    font,
                    cjk,
                );

                // Direct Promotion Showcase Card
                root.spawn(Node {
                    width: percent(100),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    row_gap: px(14),
                    ..default()
                })
                .with_children(|mid| {
                    if let Some(new_r) = grant.newly_unlocked_rank {
                        mid.spawn((
                            Node {
                                padding: UiRect::axes(px(24), px(8)),
                                border: UiRect::all(px(2)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.22, 0.16, 0.04, 0.96)),
                            BorderColor::all(ACCENT_GOLD),
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(if cjk {
                                    format!(
                                        "★ 科技树权限晋升：已解锁【{}】螺旋桨战机！（可点右上角科技树参考查看全线）",
                                        planes::rank_label(new_r, true)
                                    )
                                } else {
                                    format!("* TECH TREE UNLOCKED: {}!", planes::rank_label(new_r, false))
                                }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(16.0), ..default() },
                                TextColor(ACCENT_GOLD),
                            ));
                        });
                    }

                    let granted_br = plane_br(grant.granted_plane);
                    let brief = tactical_brief(grant.granted_plane);
                    let spec = registry.get(grant.granted_plane);
                    let line_lbl = if cjk { grant.line_name_zh } else { grant.line_name_ascii };

                    mid.spawn((
                        Node {
                            width: px(640),
                            flex_direction: FlexDirection::Column,
                            row_gap: px(10),
                            padding: UiRect::all(px(22)),
                            border: UiRect::all(px(2.5)),
                            ..default()
                        },
                        BackgroundColor(PANEL_BG),
                        BorderColor::all(ACCENT_GOLD),
                    ))
                    .with_children(|card| {
                        card.spawn((
                            Text::new(if cjk {
                                format!(
                                    "本战缴获军费: +{}G（总计 {}G）  |  出击研发线: {line_lbl}",
                                    run.last_gold_earned, run.gold
                                )
                            } else {
                                format!("Gold: +{}G (Total {}G) | Line: {line_lbl}", run.last_gold_earned, run.gold)
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(14.0), ..default() },
                            TextColor(ACCENT_CYAN),
                        ));
                        card.spawn((
                            Text::new(if let Some(t) = grant.fallback_upgraded_tier {
                                if cjk {
                                    format!("★ 本线已达顶级：{} 免费升满至 {} 级改装！", grant.granted_plane, t)
                                } else {
                                    format!("* Line Pinnacle: {} Upgraded to Tier {}!", grant.granted_plane, t)
                                }
                            } else if cjk {
                                format!(
                                    "{}  →  {}  [{} · BR {:.1}]",
                                    grant.from_plane,
                                    grant.granted_plane,
                                    planes::rank_label(grant.granted_rank, true),
                                    granted_br
                                )
                            } else {
                                format!(
                                    "{} -> {} [{} | BR {:.1}]",
                                    grant.from_plane,
                                    grant.granted_plane,
                                    planes::rank_label(grant.granted_rank, false),
                                    granted_br
                                )
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(22.0), ..default() },
                            TextColor(ACCENT_GOLD),
                        ));
                        card.spawn((
                            Text::new(if cjk {
                                "已直接按科技树连线编入你的中队机库（保留原有机型，无需抽奖）！"
                            } else {
                                "Directly added along your active Tech Tree line (no lottery)!"
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(13.5), ..default() },
                            TextColor(ACCENT_GREEN),
                        ));
                        if let Some(sp) = spec {
                            let bars = stat_bars_for_spec(sp);
                            let guns_str = sp
                                .guns
                                .iter()
                                .map(|g| format!("{}x {}", g.muzzles.len(), g.name))
                                .collect::<Vec<_>>()
                                .join(" + ");
                            card.spawn((
                                Text::new(format!(
                                    "{} | {} | {} | {}\n武装: {guns_str}",
                                    bars[0].1, bars[1].1, bars[2].1, bars[3].1
                                )),
                                TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                                TextColor(TEXT_PRIMARY),
                            ));
                        }
                        card.spawn((
                            Text::new(if cjk { brief.ai_verdict_zh } else { brief.ai_verdict_ascii }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                            TextColor(TEXT_SECONDARY),
                        ));
                    });
                });

                // Confirm Button
                root.spawn(Node {
                    width: percent(100),
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|bot| {
                    bot.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(px(34), px(12)),
                            border: UiRect::all(px(2)),
                            ..default()
                        },
                        BackgroundColor(BTN_PRIMARY_BG),
                        BorderColor::all(ACCENT_GOLD),
                        UiAction::AckMiniBossGrant,
                        BtnStyle::Primary,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(if cjk {
                                "确认编入机库 · 返回欧陆航线 (Enter)"
                            } else {
                                "CONFIRM & RETURN TO EUROPE MAP (Enter)"
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(16.0), ..default() },
                            TextColor(Color::WHITE),
                        ));
                    });
                });
                return;
            }

            // === BRANCH B: Skirmish Tech-Tree Selection (Same-Line Next / Parallel Lines <= Unlocked Rank!) ===
            spawn_campaign_top_bar(
                root,
                run,
                if cjk {
                    "空战凯旋  ·  按科技树研发新机收入机库！"
                } else {
                    "VICTORY - TECH TREE AIRCRAFT SELECTION"
                },
                ACCENT_GREEN,
                font,
                cjk,
            );

            // Victory spoils summary banner
            root.spawn((
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(4),
                    padding: UiRect::all(px(12)),
                    border: UiRect::all(px(1.5)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor::all(ACCENT_GOLD),
            ))
            .with_children(|hdr| {
                hdr.spawn((
                    Text::new(if cjk {
                        format!(
                            "★ 本战缴获军费：+{} 金币（总计 {}G）  |  出击主机 {} 剩余耐久：{}%（战后不自动维修）",
                            run.last_gold_earned,
                            run.gold,
                            run.player_plane,
                            run.hull_percent()
                        )
                    } else {
                        format!(
                            "Gold Earned: +{}G (Total {}G) | {} Remaining HP: {}% (No auto-repair)",
                            run.last_gold_earned,
                            run.gold,
                            run.player_plane,
                            run.hull_percent()
                        )
                    }),
                    TextFont { font: font.clone(), font_size: FontSize::Px(15.5), ..default() },
                    TextColor(ACCENT_GOLD),
                ));
                hdr.spawn((
                    Text::new(if cjk {
                        format!(
                            "当前【{nat_zh}】科技树上限：{rank_txt}（仅可抽取本线下一架或平行线已解锁机型；击败小Boss方可跨入下一级！右上角可看科技树）"
                        )
                    } else {
                        format!(
                            "{} Tech Tree Cap: {rank_txt} (Same-line next or parallel unlocked planes only; beat Mini-Boss to advance Rank!)",
                            run.nation
                        )
                    }),
                    TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                    TextColor(TEXT_SECONDARY),
                ));
            });

            // Tech-Tree Aircraft Drop Cards (1–3 distinct unlocked candidates)
            let nation_lines = planes::nation_tech_lines(run.nation);
            root.spawn(Node {
                width: percent(100),
                flex_grow: 1.0,
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: px(16),
                ..default()
            })
            .with_children(|row| {
                for (idx, offer) in run.reward_choices.iter().enumerate() {
                    let is_same_line = offer.origin == DropOrigin::SameLineNext;
                    let r = plane_rarity(offer.plane_name);
                    let rcol = if is_same_line { ACCENT_GOLD } else { rarity_color(r) };
                    let brief = tactical_brief(offer.plane_name);
                    let spec = registry.get(offer.plane_name);
                    let line_name = nation_lines
                        .iter()
                        .find(|l| l.line_idx == offer.line_idx)
                        .map_or("研发线", |l| if cjk { l.name_zh } else { l.name_ascii });
                    let owned_cnt = run.squadron.iter().filter(|a| a.plane_name == offer.plane_name).count();

                    row.spawn((
                        Button,
                        Node {
                            width: px(320),
                            height: px(370),
                            flex_direction: FlexDirection::Column,
                            justify_content: JustifyContent::SpaceBetween,
                            padding: UiRect::all(px(16)),
                            border: UiRect::all(px(if is_same_line { 2.5 } else { 1.5 })),
                            ..default()
                        },
                        BackgroundColor(CARD_BG),
                        BorderColor::all(rcol),
                        UiAction::ClaimDropPlane(idx),
                        BtnStyle::Card { selected: is_same_line },
                    ))
                    .with_children(|card| {
                        card.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: px(6),
                            ..default()
                        })
                        .with_children(|top| {
                            top.spawn((
                                Text::new(if is_same_line {
                                    if cjk {
                                        format!(
                                            "[{}] ★ 本线下一架 · {} ({})",
                                            idx + 1,
                                            planes::rank_label(offer.tech_rank, true),
                                            line_name
                                        )
                                    } else {
                                        format!("[{}] * NEXT ON LINE ({line_name})", idx + 1)
                                    }
                                } else if cjk {
                                    format!(
                                        "[{}] ◆ 平行研发线 · {} ({})",
                                        idx + 1,
                                        planes::rank_label(offer.tech_rank, true),
                                        line_name
                                    )
                                } else {
                                    format!("[{}] PARALLEL LINE ({line_name})", idx + 1)
                                }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                                TextColor(rcol),
                            ));
                            top.spawn((
                                Text::new(format!("{}  [BR {:.1}]", offer.plane_name, offer.br)),
                                TextFont { font: font.clone(), font_size: FontSize::Px(18.5), ..default() },
                                TextColor(Color::WHITE),
                            ));
                            if owned_cnt > 0 {
                                top.spawn((
                                    Text::new(if cjk {
                                        format!("机库已有 {owned_cnt} 架同型机（可再收一架作备用/轮换）")
                                    } else {
                                        format!("Already own {owned_cnt} (can collect backup)")
                                    }),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(11.5), ..default() },
                                    TextColor(ACCENT_CYAN),
                                ));
                            }
                            if let Some(sp) = spec {
                                let bars = stat_bars_for_spec(sp);
                                let guns_str = sp
                                    .guns
                                    .iter()
                                    .map(|g| format!("{}x {}", g.muzzles.len(), g.name))
                                    .collect::<Vec<_>>()
                                    .join(" + ");
                                top.spawn((
                                    Text::new(format!(
                                        "{} | {}\n{} | {}\n武装: {guns_str}",
                                        bars[0].1, bars[1].1, bars[2].1, bars[3].1
                                    )),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(12.0), ..default() },
                                    TextColor(ACCENT_CYAN),
                                ));
                            }
                            top.spawn((
                                Text::new(if cjk { brief.ai_verdict_zh } else { brief.ai_verdict_ascii }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(12.0), ..default() },
                                TextColor(TEXT_SECONDARY),
                            ));
                        });

                        card.spawn((
                            Node {
                                width: percent(100),
                                justify_content: JustifyContent::Center,
                                padding: UiRect::vertical(px(8)),
                                ..default()
                            },
                            BackgroundColor(BTN_PRIMARY_BG),
                        ))
                        .with_children(|cta| {
                            cta.spawn((
                                Text::new(if cjk {
                                    format!("收入机库 (按 {})", idx + 1)
                                } else {
                                    format!("ADD TO HANGAR ({})", idx + 1)
                                }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(14.5), ..default() },
                                TextColor(Color::WHITE),
                            ));
                        });
                    });
                }
            });

            // Bottom Skip for Bonus Gold button
            root.spawn(Node {
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|bot| {
                bot.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(px(26), px(9)),
                        border: UiRect::all(px(1.5)),
                        ..default()
                    },
                    BackgroundColor(BTN_SECONDARY_BG),
                    BorderColor::all(BORDER_SUBTLE),
                    UiAction::SkipDropPlane,
                    BtnStyle::Secondary,
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(if cjk {
                            "跳过收编新机 · 回收零件额外换取 +20 金币 (按 4)"
                        } else {
                            "Skip Aircraft Drop (+20 Bonus Gold) [4]"
                        }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(14.0), ..default() },
                        TextColor(ACCENT_GOLD),
                    ));
                });
            });
        });
}

// ============================================================================
// 5. FORWARD REPAIR HANGAR POI (Repair 100% OR Upgrade Full Mod Tier!) — Req #3
// ============================================================================

fn build_repair_hangar_screen(
    commands: &mut Commands,
    run: &RoguelikeRun,
    font: &FontSource,
    cjk: bool,
) {
    let sel_uid = run
        .hangar_selected_uid
        .filter(|uid| run.squadron.iter().any(|a| a.uid == *uid))
        .or_else(|| run.squadron.first().map(|a| a.uid));
    let sel_plane = sel_uid.and_then(|uid| run.squadron.iter().find(|a| a.uid == uid));

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(px(20)),
                row_gap: px(12),
                ..default()
            },
            BackgroundColor(BG_OVERLAY),
            GlobalZIndex(18),
            RoguelikeUiRoot,
        ))
        .with_children(|root| {
            spawn_campaign_top_bar(
                root,
                run,
                if cjk {
                    "前线野战维修机库  ·  二选一免费整备：完整修满 或 整级升满改装！"
                } else {
                    "FORWARD REPAIR HANGAR - REPAIR TO 100% OR MAX 1 FULL MOD TIER"
                },
                ACCENT_GREEN,
                font,
                cjk,
            );

            // Squadron Aircraft Grid
            root.spawn((
                Node {
                    width: percent(100),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    row_gap: px(12),
                    padding: UiRect::all(px(16)),
                    border: UiRect::all(px(1.5)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor::all(BORDER_SUBTLE),
            ))
            .with_children(|box_n| {
                box_n.spawn((
                    Text::new(if cjk {
                        "第 1 步：点选机库中的 1 架战机"
                    } else {
                        "Step 1: Select 1 Aircraft from your Squadron"
                    }),
                    TextFont { font: font.clone(), font_size: FontSize::Px(15.5), ..default() },
                    TextColor(ACCENT_GOLD),
                ));

                box_n.spawn(Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: px(10),
                    row_gap: px(10),
                    ..default()
                })
                .with_children(|grid| {
                    for ac in &run.squadron {
                        let sel = sel_uid == Some(ac.uid);
                        let hp = ac.hull_percent(&run.buffs);
                        let p_hp = ac.pilot_percent(&run.buffs);
                        grid.spawn((
                            Button,
                            Node {
                                width: px(250),
                                flex_direction: FlexDirection::Column,
                                row_gap: px(4),
                                padding: UiRect::all(px(12)),
                                border: UiRect::all(px(if sel { 2.5 } else { 1.0 })),
                                ..default()
                            },
                            BackgroundColor(if sel { CARD_SELECTED } else { CARD_BG }),
                            BorderColor::all(if sel { ACCENT_GOLD } else { BORDER_SUBTLE }),
                            UiAction::RepairSelectPlane(ac.uid),
                            BtnStyle::Card { selected: sel },
                        ))
                        .with_children(|card| {
                            card.spawn((
                                Text::new(format!("{}  [BR {:.1}]", ac.plane_name, ac.br())),
                                TextFont { font: font.clone(), font_size: FontSize::Px(15.0), ..default() },
                                TextColor(if sel { ACCENT_GOLD } else { Color::WHITE }),
                            ));
                            card.spawn((
                                Text::new(format!(
                                    "{}  |  机身 {}%  飞行员 {}%",
                                    ac.tier_label(cjk),
                                    hp,
                                    p_hp
                                )),
                                TextFont { font: font.clone(), font_size: FontSize::Px(12.5), ..default() },
                                TextColor(if hp < 75 { ACCENT_ORANGE } else { ACCENT_GREEN }),
                            ));
                        });
                    }
                });

                // Step 2: Repair OR Upgrade Full Tier!
                if let Some(ac) = sel_plane {
                    let damaged = ac.is_damaged(&run.buffs);
                    let can_upg = ac.can_upgrade_tier();
                    let next_tier = (ac.mod_tier + 1).min(4);
                    box_n.spawn((
                        Text::new(if cjk {
                            format!("第 2 步：为 【{}】 选择免费机库服务（每次进机库限选 1 项）", ac.plane_name)
                        } else {
                            format!("Step 2: Choose 1 Free Service for [{}]", ac.plane_name)
                        }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(15.5), ..default() },
                        TextColor(ACCENT_CYAN),
                    ));
                    box_n.spawn(Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Row,
                        column_gap: px(16),
                        ..default()
                    })
                    .with_children(|acts| {
                        // Option 1: Full 100% Repair
                        acts.spawn((
                            Button,
                            Node {
                                flex_grow: 1.0,
                                flex_direction: FlexDirection::Column,
                                row_gap: px(6),
                                padding: UiRect::all(px(16)),
                                border: UiRect::all(px(2)),
                                ..default()
                            },
                            BackgroundColor(if damaged { BTN_PRIMARY_BG } else { CARD_BG }),
                            BorderColor::all(if damaged { ACCENT_GREEN } else { BORDER_SUBTLE }),
                            UiAction::RepairDoFix(ac.uid),
                            BtnStyle::Card { selected: damaged },
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(if cjk {
                                    format!("[1] 完整大修至 100%（当前机身 {}%）", ac.hull_percent(&run.buffs))
                                } else {
                                    format!("[1] FULL 100% REPAIR (Current {}%)", ac.hull_percent(&run.buffs))
                                }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(16.5), ..default() },
                                TextColor(ACCENT_GREEN),
                            ));
                            b.spawn((
                                Text::new(if cjk {
                                    "将机翼、机身、引擎、尾翼与飞行员状态一次性全部修满至 100%！"
                                } else {
                                    "Restore all airframe parts, engine & pilot vitality to 100%!"
                                }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(12.5), ..default() },
                                TextColor(TEXT_PRIMARY),
                            ));
                        });

                        // Option 2: Max Entire Next Mod Tier (all 3 mods at once!)
                        if can_upg {
                            acts.spawn((
                                Button,
                                Node {
                                    flex_grow: 1.0,
                                    flex_direction: FlexDirection::Column,
                                    row_gap: px(6),
                                    padding: UiRect::all(px(16)),
                                    border: UiRect::all(px(2)),
                                    ..default()
                                },
                                BackgroundColor(BTN_PRIMARY_BG),
                                BorderColor::all(ACCENT_GOLD),
                                UiAction::RepairDoUpgrade(ac.uid),
                                BtnStyle::Primary,
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    Text::new(if cjk {
                                        format!("[2] 整级改装升级：直接升满第 {} 级全部 3 项改装！", next_tier)
                                    } else {
                                        format!("[2] MAX FULL TIER {} (ALL 3 WT MODS!)", next_tier)
                                    }),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(16.5), ..default() },
                                    TextColor(Color::WHITE),
                                ));
                                b.spawn((
                                    Text::new(if cjk {
                                        WtMod::tier_summary_zh(next_tier)
                                    } else {
                                        WtMod::tier_summary_ascii(next_tier)
                                    }),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(12.5), ..default() },
                                    TextColor(ACCENT_GOLD),
                                ));
                            });
                        } else {
                            acts.spawn((
                                Node {
                                    flex_grow: 1.0,
                                    padding: UiRect::all(px(16)),
                                    border: UiRect::all(px(1)),
                                    ..default()
                                },
                                BackgroundColor(CARD_BG),
                                BorderColor::all(BORDER_SUBTLE),
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    Text::new(if cjk { "该战机已达 IV 级★完全体（4/4级满改）" } else { "Already Tier IV SPADED!" }),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(15.0), ..default() },
                                    TextColor(ACCENT_GOLD),
                                ));
                            });
                        }
                    });
                }
            });

            // Leave button
            root.spawn(Node {
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|bot| {
                bot.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(px(24), px(8)),
                        border: UiRect::all(px(1)),
                        ..default()
                    },
                    BackgroundColor(BTN_SECONDARY_BG),
                    BorderColor::all(BORDER_SUBTLE),
                    UiAction::RepairLeave,
                    BtnStyle::Secondary,
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(if cjk { "直接离开维修机库 (Esc)" } else { "Leave Hangar (Esc)" }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(13.5), ..default() },
                        TextColor(TEXT_SECONDARY),
                    ));
                });
            });
        });
}

// ============================================================================
// 6. EUROPEAN BLACK MARKET SHOP (Buy 3 Planes [-1..+2], Buy Tier Upgrade, Remove Plane)
// ============================================================================

fn build_black_market_screen(
    commands: &mut Commands,
    run: &RoguelikeRun,
    registry: &AircraftRegistry,
    font: &FontSource,
    cjk: bool,
) {
    let nat_zh = planes::nation_short_zh(run.nation);
    let sel_upg = run
        .shop
        .selected_upgrade_uid
        .and_then(|u| run.squadron.iter().find(|a| a.uid == u))
        .or_else(|| run.squadron.iter().find(|a| a.can_upgrade_tier()));
    let sel_rem = run
        .shop
        .selected_remove_uid
        .and_then(|u| run.squadron.iter().find(|a| a.uid == u))
        .or_else(|| run.squadron.first());

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(px(18)),
                row_gap: px(10),
                ..default()
            },
            BackgroundColor(BG_OVERLAY),
            GlobalZIndex(18),
            RoguelikeUiRoot,
        ))
        .with_children(|root| {
            spawn_campaign_top_bar(
                root,
                run,
                if cjk {
                    "欧洲地下黑市商店  ·  走私本国战机 / 整级改装 / 拆解精简机库"
                } else {
                    "EUROPEAN BLACK MARKET - BUY PLANES, FULL-TIER UPGRADES, OR REMOVE AIRCRAFT"
                },
                ACCENT_ORANGE,
                font,
                cjk,
            );

            if !run.status_banner.is_empty() {
                root.spawn((
                    Node {
                        width: percent(100),
                        padding: UiRect::axes(px(14), px(5)),
                        border: UiRect::left(px(3)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.14, 0.12, 0.06, 0.92)),
                    BorderColor::all(ACCENT_GOLD),
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(&run.status_banner),
                        TextFont { font: font.clone(), font_size: FontSize::Px(13.5), ..default() },
                        TextColor(ACCENT_GOLD),
                    ));
                });
            }

            // Section 1: 3 Same-Nation Planes [-1.0 .. +2.0 BR]
            root.spawn((
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(8),
                    padding: UiRect::all(px(12)),
                    border: UiRect::all(px(1.5)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor::all(BORDER_SUBTLE),
            ))
            .with_children(|sec| {
                sec.spawn((
                    Text::new(if cjk {
                        format!(
                            "一、黑市走私【{nat_zh}】战机（限已解锁科技等级 {}，购入直接加入机库）",
                            planes::rank_label(run.unlocked_tech_rank, true)
                        )
                    } else {
                        format!(
                            "1. BUY {} AIRCRAFT (Unlocked up to {})",
                            run.nation,
                            planes::rank_label(run.unlocked_tech_rank, false)
                        )
                    }),
                    TextFont { font: font.clone(), font_size: FontSize::Px(14.5), ..default() },
                    TextColor(ACCENT_GOLD),
                ));
                sec.spawn(Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    column_gap: px(12),
                    ..default()
                })
                .with_children(|row| {
                    for (idx, offer) in run.shop.plane_offers.iter().enumerate() {
                        let can_buy = !offer.purchased && run.gold >= offer.price;
                        let r = plane_rarity(offer.plane_name);
                        let spec = registry.get(offer.plane_name);
                        row.spawn((
                            Button,
                            Node {
                                flex_grow: 1.0,
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::SpaceBetween,
                                row_gap: px(4),
                                padding: UiRect::all(px(12)),
                                border: UiRect::all(px(if can_buy { 2.0 } else { 1.0 })),
                                ..default()
                            },
                            BackgroundColor(if offer.purchased {
                                Color::srgba(0.06, 0.08, 0.10, 0.65)
                            } else {
                                CARD_BG
                            }),
                            BorderColor::all(if can_buy { rarity_color(r) } else { BORDER_SUBTLE }),
                            UiAction::ShopBuyPlane(idx),
                            BtnStyle::Card { selected: can_buy },
                        ))
                        .with_children(|card| {
                            card.spawn((
                                Text::new(format!(
                                    "[{}] {}  BR {:.1} ({:+.1})",
                                    idx + 1,
                                    offer.plane_name,
                                    offer.br,
                                    offer.br_delta
                                )),
                                TextFont { font: font.clone(), font_size: FontSize::Px(15.0), ..default() },
                                TextColor(if offer.purchased { TEXT_MUTED } else { Color::WHITE }),
                            ));
                            if let Some(sp) = spec {
                                let bars = stat_bars_for_spec(sp);
                                card.spawn((
                                    Text::new(format!("{} | {} | {}", bars[0].1, bars[1].1, bars[2].1)),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(11.5), ..default() },
                                    TextColor(ACCENT_CYAN),
                                ));
                            }
                            card.spawn((
                                Text::new(if offer.purchased {
                                    if cjk { "已售罄（已入库）".into() } else { "SOLD".into() }
                                } else if run.gold >= offer.price {
                                    if cjk { format!("★ 售价 {} 金币 · 点击购入", offer.price) } else { format!("BUY - {}G", offer.price) }
                                } else if cjk {
                                    format!("售价 {} 金币（金币不足）", offer.price)
                                } else {
                                    format!("{}G (Insufficient Gold)", offer.price)
                                }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(13.5), ..default() },
                                TextColor(if offer.purchased {
                                    TEXT_MUTED
                                } else if can_buy {
                                    ACCENT_GOLD
                                } else {
                                    ACCENT_RED
                                }),
                            ));
                        });
                    }
                });
            });

            // Section 2 (Buy Full Tier Upgrade) & Section 3 (Remove Aircraft) Side by Side!
            root.spawn(Node {
                width: percent(100),
                flex_grow: 1.0,
                flex_direction: FlexDirection::Row,
                column_gap: px(12),
                ..default()
            })
            .with_children(|bot_row| {
                // Section 2: Buy Full Tier Upgrade for any Squadron Aircraft
                bot_row.spawn((
                    Node {
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::SpaceBetween,
                        row_gap: px(8),
                        padding: UiRect::all(px(12)),
                        border: UiRect::all(px(1.5)),
                        ..default()
                    },
                    BackgroundColor(PANEL_BG),
                    BorderColor::all(ACCENT_CYAN),
                ))
                .with_children(|sec| {
                    sec.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(6),
                        ..default()
                    })
                    .with_children(|top| {
                        top.spawn((
                            Text::new(if cjk {
                                "二、购买整级战雷改装（选 1 架战机直接升满下一级 3 项改装）"
                            } else {
                                "2. BUY FULL MOD TIER UPGRADE"
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(14.0), ..default() },
                            TextColor(ACCENT_CYAN),
                        ));
                        top.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: px(6),
                            row_gap: px(6),
                            ..default()
                        })
                        .with_children(|list| {
                            for ac in &run.squadron {
                                let sel = sel_upg.is_some_and(|s| s.uid == ac.uid);
                                list.spawn((
                                    Button,
                                    Node {
                                        padding: UiRect::axes(px(8), px(5)),
                                        border: UiRect::all(px(if sel { 2.0 } else { 1.0 })),
                                        ..default()
                                    },
                                    BackgroundColor(if sel { CARD_SELECTED } else { CARD_BG }),
                                    BorderColor::all(if sel { ACCENT_GOLD } else { BORDER_SUBTLE }),
                                    UiAction::ShopSelectUpgradePlane(ac.uid),
                                    BtnStyle::Card { selected: sel },
                                ))
                                .with_children(|b| {
                                    b.spawn((
                                        Text::new(format!("{} ({}/4级)", ac.plane_name, ac.mod_tier)),
                                        TextFont { font: font.clone(), font_size: FontSize::Px(12.0), ..default() },
                                        TextColor(if sel { ACCENT_GOLD } else { TEXT_PRIMARY }),
                                    ));
                                });
                            }
                        });
                    });

                    if let Some(ac) = sel_upg {
                        if ac.can_upgrade_tier() {
                            let cost = RoguelikeRun::shop_upgrade_cost(ac.mod_tier);
                            let can = run.gold >= cost;
                            sec.spawn((
                                Button,
                                Node {
                                    width: percent(100),
                                    justify_content: JustifyContent::Center,
                                    padding: UiRect::vertical(px(9)),
                                    border: UiRect::all(px(1.5)),
                                    ..default()
                                },
                                BackgroundColor(if can { BTN_PRIMARY_BG } else { CARD_BG }),
                                BorderColor::all(if can { ACCENT_GOLD } else { BORDER_SUBTLE }),
                                UiAction::ShopDoUpgrade(ac.uid),
                                BtnStyle::Card { selected: can },
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    Text::new(if cjk {
                                        format!(
                                            "花费 {} 金币 → 将 {} 升满第 {} 级改装",
                                            cost,
                                            ac.plane_name,
                                            ac.mod_tier + 1
                                        )
                                    } else {
                                        format!("UPGRADE {} TO TIER {} ({}G)", ac.plane_name, ac.mod_tier + 1, cost)
                                    }),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(13.5), ..default() },
                                    TextColor(if can { Color::WHITE } else { ACCENT_RED }),
                                ));
                            });
                        }
                    }
                });

                // Section 3: Remove an Aircraft from Hangar
                bot_row.spawn((
                    Node {
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::SpaceBetween,
                        row_gap: px(8),
                        padding: UiRect::all(px(12)),
                        border: UiRect::all(px(1.5)),
                        ..default()
                    },
                    BackgroundColor(PANEL_BG),
                    BorderColor::all(ACCENT_RED),
                ))
                .with_children(|sec| {
                    sec.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(6),
                        ..default()
                    })
                    .with_children(|top| {
                        let cost = run.shop_remove_cost();
                        top.spawn((
                            Text::new(if cjk {
                                format!("三、黑市拆解删除飞机（精简机库 · 费用 {} 金币，需保留至少 1 架）", cost)
                            } else {
                                format!("3. REMOVE AIRCRAFT ({cost}G, min 1 plane)")
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(14.0), ..default() },
                            TextColor(ACCENT_RED),
                        ));
                        top.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: px(6),
                            row_gap: px(6),
                            ..default()
                        })
                        .with_children(|list| {
                            for ac in &run.squadron {
                                let sel = sel_rem.is_some_and(|s| s.uid == ac.uid);
                                list.spawn((
                                    Button,
                                    Node {
                                        padding: UiRect::axes(px(8), px(5)),
                                        border: UiRect::all(px(if sel { 2.0 } else { 1.0 })),
                                        ..default()
                                    },
                                    BackgroundColor(if sel { CARD_SELECTED } else { CARD_BG }),
                                    BorderColor::all(if sel { ACCENT_RED } else { BORDER_SUBTLE }),
                                    UiAction::ShopSelectRemovePlane(ac.uid),
                                    BtnStyle::Card { selected: sel },
                                ))
                                .with_children(|b| {
                                    b.spawn((
                                        Text::new(format!("{} BR {:.1}", ac.plane_name, ac.br())),
                                        TextFont { font: font.clone(), font_size: FontSize::Px(12.0), ..default() },
                                        TextColor(if sel { ACCENT_RED } else { TEXT_PRIMARY }),
                                    ));
                                });
                            }
                        });
                    });

                    if let Some(ac) = sel_rem {
                        let cost = run.shop_remove_cost();
                        let can = run.squadron.len() > 1 && !run.shop.removal_used_here && run.gold >= cost;
                        sec.spawn((
                            Button,
                            Node {
                                width: percent(100),
                                justify_content: JustifyContent::Center,
                                padding: UiRect::vertical(px(9)),
                                border: UiRect::all(px(1.5)),
                                ..default()
                            },
                            BackgroundColor(if can { Color::srgba(0.42, 0.10, 0.12, 0.94) } else { CARD_BG }),
                            BorderColor::all(if can { ACCENT_RED } else { BORDER_SUBTLE }),
                            UiAction::ShopDoRemove(ac.uid),
                            BtnStyle::Danger,
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(if run.shop.removal_used_here {
                                    if cjk { "本次黑市拆解服务已使用".into() } else { "Removal Used Here".into() }
                                } else if run.squadron.len() <= 1 {
                                    if cjk { "机库仅剩 1 架战机，不可删除".into() } else { "Cannot remove last plane".into() }
                                } else if cjk {
                                    format!("花费 {} 金币 → 拆解移除 {}", cost, ac.plane_name)
                                } else {
                                    format!("REMOVE {} ({}G)", ac.plane_name, cost)
                                }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(13.5), ..default() },
                                TextColor(if can { Color::WHITE } else { TEXT_MUTED }),
                            ));
                        });
                    }
                });
            });

            // Leave Black Market
            root.spawn(Node {
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|bot| {
                bot.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(px(32), px(10)),
                        border: UiRect::all(px(2)),
                        ..default()
                    },
                    BackgroundColor(BTN_PRIMARY_BG),
                    BorderColor::all(ACCENT_GOLD),
                    UiAction::ShopLeave,
                    BtnStyle::Primary,
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(if cjk {
                            "交易完成 · 返回欧洲航线图 (Enter / Esc)"
                        } else {
                            "LEAVE BLACK MARKET (Enter)"
                        }),
                        TextFont { font: font.clone(), font_size: FontSize::Px(15.5), ..default() },
                        TextColor(Color::WHITE),
                    ));
                });
            });
        });
}

// ============================================================================
// 7. CINEMATIC DEATH REPLAY OVERLAY (2s Killer Cam -> Interruptible God's-Eye Loop!)
// ============================================================================

fn build_death_replay_overlay(
    commands: &mut Commands,
    _run: &RoguelikeRun,
    replay: &DeathReplayState,
    font: &FontSource,
    cjk: bool,
) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(px(16)),
                ..default()
            },
            GlobalZIndex(18),
            RoguelikeUiRoot,
        ))
        .with_children(|root| {
            // Top Cinema Status & 10-Second Progress Bar
            root.spawn((
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6),
                    padding: UiRect::axes(px(18), px(10)),
                    border: UiRect::bottom(px(2)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.04, 0.06, 0.84)),
                BorderColor::all(if replay.stage == ReplayStage::KillerCam {
                    ACCENT_RED
                } else {
                    ACCENT_GOLD
                }),
            ))
            .with_children(|top| {
                top.spawn((
                    Text::new(if cjk { "死亡回放加载中..." } else { "DEATH REPLAY" }),
                    TextFont { font: font.clone(), font_size: FontSize::Px(18.0), ..default() },
                    TextColor(ACCENT_RED),
                    LiveReplayStatusText,
                ));
                top.spawn((
                    Node { width: percent(100), height: px(6), ..default() },
                    BackgroundColor(Color::srgba(0.08, 0.10, 0.14, 0.90)),
                ))
                .with_children(|track| {
                    track.spawn((
                        Node { width: percent(0.0), height: percent(100), ..default() },
                        BackgroundColor(ACCENT_CYAN),
                        LiveReplayBarFill,
                    ));
                });
            });

            // Bottom Interrupt Controls (Shown as soon as God's-Eye Replay begins! Req #9)
            if replay.can_interrupt() {
                root.spawn((
                    Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        column_gap: px(14),
                        padding: UiRect::axes(px(18), px(12)),
                        border: UiRect::top(px(2)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.04, 0.06, 0.10, 0.88)),
                    BorderColor::all(ACCENT_GOLD),
                ))
                .with_children(|bar| {
                    bar.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(px(26), px(10)),
                            border: UiRect::all(px(2)),
                            ..default()
                        },
                        BackgroundColor(BTN_PRIMARY_BG),
                        BorderColor::all(ACCENT_GOLD),
                        UiAction::RestartCampaign,
                        BtnStyle::Primary,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(if cjk {
                                "打断回放 · 立即开启下一局 (Enter / R)"
                            } else {
                                "SKIP REPLAY - NEXT RUN (Enter / R)"
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(16.0), ..default() },
                            TextColor(Color::WHITE),
                        ));
                    });

                    bar.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(px(18), px(10)),
                            border: UiRect::all(px(1.5)),
                            ..default()
                        },
                        BackgroundColor(BTN_SECONDARY_BG),
                        BorderColor::all(ACCENT_CYAN),
                        UiAction::ReplayNextAngle,
                        BtnStyle::Secondary,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(if cjk {
                                "切换随机机位再看一遍 (Space)"
                            } else {
                                "New Random Angle (Space)"
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(14.0), ..default() },
                            TextColor(ACCENT_CYAN),
                        ));
                    });

                    bar.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(px(18), px(10)),
                            border: UiRect::all(px(1)),
                            ..default()
                        },
                        BackgroundColor(BTN_SECONDARY_BG),
                        BorderColor::all(BORDER_SUBTLE),
                        UiAction::ReturnHangar,
                        BtnStyle::Secondary,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(if cjk { "返回阵营机库 (Esc)" } else { "Return to Hangar (Esc)" }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(14.0), ..default() },
                            TextColor(TEXT_SECONDARY),
                        ));
                    });
                });
            }
        });
}

// ============================================================================
// 8. OPENING EVENT & MYSTERY RANDOM EVENT SCREEN
// ============================================================================

fn build_event_screen(
    commands: &mut Commands,
    run: &RoguelikeRun,
    font: &FontSource,
    cjk: bool,
) {
    let Some(evt) = run.active_event.as_ref() else {
        return;
    };
    let tone_col = match evt.tone {
        EventTone::Positive => ACCENT_GREEN,
        EventTone::Mixed => ACCENT_ORANGE,
        EventTone::Negative => ACCENT_RED,
    };

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(px(22)),
                row_gap: px(14),
                ..default()
            },
            BackgroundColor(BG_OVERLAY),
            GlobalZIndex(18),
            RoguelikeUiRoot,
        ))
        .with_children(|root| {
            spawn_campaign_top_bar(
                root,
                run,
                if cjk { &evt.title_zh } else { &evt.title_ascii },
                tone_col,
                font,
                cjk,
            );

            root.spawn((
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(6),
                    padding: UiRect::all(px(16)),
                    border: UiRect::all(px(1.5)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor::all(tone_col),
            ))
            .with_children(|narr| {
                narr.spawn((
                    Text::new(evt.tone.badge(cjk)),
                    TextFont { font: font.clone(), font_size: FontSize::Px(15.0), ..default() },
                    TextColor(tone_col),
                ));
                narr.spawn((
                    Text::new(if cjk { &evt.narrative_zh } else { &evt.narrative_ascii }),
                    TextFont { font: font.clone(), font_size: FontSize::Px(15.5), ..default() },
                    TextLayout::justify(Justify::Center),
                    TextColor(TEXT_PRIMARY),
                ));
            });

            root.spawn(Node {
                width: percent(100),
                flex_grow: 1.0,
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: px(16),
                ..default()
            })
            .with_children(|row| {
                for (idx, choice) in evt.choices.iter().enumerate() {
                    let sel = idx == run.selected_event_idx;
                    let col = if choice.is_risky { ACCENT_ORANGE } else { tone_col };
                    row.spawn((
                        Button,
                        Node {
                            width: px(320),
                            height: px(250),
                            flex_direction: FlexDirection::Column,
                            justify_content: JustifyContent::SpaceBetween,
                            padding: UiRect::all(px(16)),
                            border: UiRect::all(px(if sel { 2.5 } else { 1.5 })),
                            ..default()
                        },
                        BackgroundColor(if sel { CARD_SELECTED } else { CARD_BG }),
                        BorderColor::all(if sel { ACCENT_GOLD } else { col }),
                        UiAction::PickEventChoice(idx),
                        BtnStyle::Card { selected: sel },
                    ))
                    .with_children(|card| {
                        card.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: px(8),
                            ..default()
                        })
                        .with_children(|t| {
                            t.spawn((
                                Text::new(format!(
                                    "[{}] {}",
                                    idx + 1,
                                    if cjk { &choice.title_zh } else { &choice.title_ascii }
                                )),
                                TextFont { font: font.clone(), font_size: FontSize::Px(16.5), ..default() },
                                TextColor(Color::WHITE),
                            ));
                            t.spawn((
                                Text::new(if cjk { &choice.effect_zh } else { &choice.effect_ascii }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(13.5), ..default() },
                                TextColor(col),
                            ));
                            t.spawn((
                                Text::new(&choice.flavor_zh),
                                TextFont { font: font.clone(), font_size: FontSize::Px(12.0), ..default() },
                                TextColor(TEXT_SECONDARY),
                            ));
                        });
                        card.spawn((
                            Text::new(if cjk {
                                format!("点击选择 或 按数字键 {}", idx + 1)
                            } else {
                                format!("Click or Press {}", idx + 1)
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(12.5), ..default() },
                            TextColor(ACCENT_GOLD),
                        ));
                    });
                }
            });

            root.spawn((
                Text::new(if cjk {
                    "操作：鼠标点击选项卡片，或按数字键 1 / 2 / 3 立即执行"
                } else {
                    "Click a card or press 1 / 2 / 3"
                }),
                TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                TextColor(TEXT_MUTED),
            ));
        });
}

// ============================================================================
// 9. CAMPAIGN VICTORY / DEFEAT DEBRIEF MODAL
// ============================================================================

fn build_debrief_screen(
    commands: &mut Commands,
    run: &RoguelikeRun,
    font: &FontSource,
    cjk: bool,
) {
    let victory = run.phase == RunPhase::RunVictory;
    let accent = if victory { ACCENT_GOLD } else { ACCENT_RED };
    let mins = (run.campaign_elapsed_secs / 60.0).floor() as u32;
    let secs = (run.campaign_elapsed_secs as u32) % 60;

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(BG_OVERLAY),
            GlobalZIndex(18),
            RoguelikeUiRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: px(660),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(12),
                    padding: UiRect::all(px(28)),
                    border: UiRect::all(px(2)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor::all(accent),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new(if victory {
                        if cjk { "★ 攻克德国柏林 · 欧洲制空权全胜通关！ ★" } else { "* BERLIN CONQUERED - CAMPAIGN VICTORY! *" }
                    } else if cjk {
                        "行动中止 · 欧洲战役战报"
                    } else {
                        "CAMPAIGN FAILED - DEBRIEF"
                    }),
                    TextFont { font: font.clone(), font_size: FontSize::Px(24.0), ..default() },
                    TextColor(accent),
                ));

                if !victory && !run.defeat_cause.is_empty() {
                    card.spawn((
                        Text::new(&run.defeat_cause),
                        TextFont { font: font.clone(), font_size: FontSize::Px(15.5), ..default() },
                        TextColor(ACCENT_ORANGE),
                    ));
                }

                card.spawn((
                    Text::new(if cjk {
                        format!(
                            "阵营: {}  |  总用时: {:02}:{:02}  |  剩余金币: {}G\n累计击落敌机: {} 架  |  攻克空战: {} 场  |  探索事件: {} 次",
                            planes::nation_short_zh(run.nation),
                            mins,
                            secs,
                            run.gold,
                            run.kills,
                            run.rooms_cleared,
                            run.events_visited
                        )
                    } else {
                        format!(
                            "Nation: {} | Time: {:02}:{:02} | Gold: {}G\nKills: {} | Combats: {} | Events: {}",
                            run.nation, mins, secs, run.gold, run.kills, run.rooms_cleared, run.events_visited
                        )
                    }),
                    TextFont { font: font.clone(), font_size: FontSize::Px(14.5), ..default() },
                    TextLayout::justify(Justify::Center),
                    TextColor(TEXT_PRIMARY),
                ));

                // Collected Squadron Showcase
                let sq_summary = run
                    .squadron
                    .iter()
                    .map(|a| format!("{} [BR {:.1}, {}, {}杀]", a.plane_name, a.br(), a.tier_label(cjk), a.kills))
                    .collect::<Vec<_>>()
                    .join("\n");
                card.spawn((
                    Node {
                        width: percent(100),
                        padding: UiRect::all(px(10)),
                        border: UiRect::all(px(1)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.08, 0.13, 0.92)),
                    BorderColor::all(BORDER_SUBTLE),
                ))
                .with_children(|bx| {
                    bx.spawn((
                        Text::new(format!(
                            "{}\n{sq_summary}",
                            if cjk { "本局收集的王牌中队机库:" } else { "Collected Squadron Hangar:" }
                        )),
                        TextFont { font: font.clone(), font_size: FontSize::Px(12.5), ..default() },
                        TextColor(ACCENT_CYAN),
                    ));
                });

                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(14),
                    ..default()
                })
                .with_children(|btns| {
                    btns.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(px(26), px(10)),
                            border: UiRect::all(px(2)),
                            ..default()
                        },
                        BackgroundColor(BTN_PRIMARY_BG),
                        BorderColor::all(ACCENT_GOLD),
                        UiAction::RestartCampaign,
                        BtnStyle::Primary,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(if cjk { "再战柏林 (Enter / R)" } else { "NEW CAMPAIGN (Enter)" }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(15.5), ..default() },
                            TextColor(Color::WHITE),
                        ));
                    });
                    btns.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(px(20), px(10)),
                            border: UiRect::all(px(1)),
                            ..default()
                        },
                        BackgroundColor(BTN_SECONDARY_BG),
                        BorderColor::all(BORDER_SUBTLE),
                        UiAction::ReturnHangar,
                        BtnStyle::Secondary,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(if cjk { "返回阵营机库 (Esc)" } else { "Return Hangar (Esc)" }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(14.5), ..default() },
                            TextColor(TEXT_PRIMARY),
                        ));
                    });
                });
            });
        });
}
