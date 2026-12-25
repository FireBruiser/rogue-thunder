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
    QuickStart,
    ClaimKit,
    Confirm,
    Cancel,
    PickEventChoice(usize),
    MapSelectNode(usize),
    MapLaunchSelected,
    MapReturnHangar,
    // Briefing controls
    BriefingSelectSquadron(usize),
    Approach(usize),
    BriefingLaunch,
    BriefingBack,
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
    QuickRestart,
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConfirmAction {
    Abandon,
    Scrap(u64),
}

#[derive(Resource, Default)]
struct OverlayState {
    open: bool,
    before_briefing: Option<RoguelikeRun>,
    confirm: Option<ConfirmAction>,
}

#[derive(Resource, Default, PartialEq, Eq)]
struct RenderedStamp {
    initialized: bool,
    seed: u64,
    active: bool,
    phase: u8,
    plane: String,
    squadron_sig: u64,
    unlocked_tech_rank: u8,
    tech_tree_open: bool,
    confirm: Option<ConfirmAction>,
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
            seed: run.seed,
            active: run.active,
            phase,
            plane: run.player_plane.clone(),
            squadron_sig: sq_sig,
            unlocked_tech_rank: run.unlocked_tech_rank,
            tech_tree_open,
            confirm: None,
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
            .init_resource::<OverlayState>()
            .add_systems(
                Update,
                (
                    handle_ui_buttons,
                    handle_ui_keyboard,
                    rebuild_roguelike_ui,
                    update_live_dynamic_ui,
                    style_interactive_buttons,
                )
                    .chain().before(crate::menu::toggle_menu),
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

impl OverlayState {
    // A briefing is still a preview. Once a stop resolves an event, opens a
    // shop or launches combat, there is no route snapshot to roll back to.
    fn inspect_stop(&mut self, run: &mut RoguelikeRun) {
        let reachable = run.reachable_nodes();
        let Some(id) = run.selected_node.filter(|id| reachable.contains(id))
            .or_else(|| reachable.first().copied()) else { return };
        self.before_briefing = run.preview_sortie(id).map(|_| run.clone());
        run.enter_map_node(id);
    }

    fn back_to_map(&mut self, run: &mut RoguelikeRun) {
        if run.phase != RunPhase::Briefing { return; }
        if let Some(mut old) = self.before_briefing.take() {
            old.campaign_elapsed_secs = run.campaign_elapsed_secs;
            old.pending_hangar_refresh = true;
            *run = old;
        }
    }

    fn accept(&mut self, run: &mut RoguelikeRun) {
        match self.confirm.take() {
            Some(ConfirmAction::Abandon) => run.start_fresh_run(starter_for_run(run), fresh_seed(), RunPhase::Hangar),
            Some(ConfirmAction::Scrap(uid)) => { run.shop_remove_plane(uid); }
            None => {}
        }
    }
}

/// Process mouse clicks on all Roguelike UI buttons.
fn handle_ui_buttons(
    menu: Res<GameMenu>,
    mut run: ResMut<RoguelikeRun>,
    mut assist: ResMut<PilotAssistState>,
    mut replay: ResMut<DeathReplayState>,
    mut tech_tree: ResMut<OverlayState>,
    interactions: Query<(&Interaction, &UiAction), Changed<Interaction>>,
) {
    if run.phase != RunPhase::Briefing && tech_tree.before_briefing.is_some() {
        tech_tree.before_briefing = None;
    }
    if !run.active || menu.open || run.phase == RunPhase::InCombat {
        tech_tree.open = false;
        return;
    }
    for (interaction, action) in &interactions {
        if *interaction != Interaction::Pressed {
            continue;
        }
        if tech_tree.open && !matches!(action, UiAction::ToggleTechTree) { continue; }
        if tech_tree.confirm.is_some() && !matches!(action, UiAction::Confirm | UiAction::Cancel) { continue; }
        match *action {
            UiAction::Confirm => tech_tree.accept(&mut run),
            UiAction::Cancel => tech_tree.confirm = None,
            UiAction::QuickStart => {
                let seed = run.seed;
                let plane = run.player_plane.clone();
                run.quick_sortie(plane, seed);
            }
            UiAction::ClaimKit => run.claim_kit(),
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
                let seed = run.seed;
                run.start_fresh_run(plane, seed, RunPhase::OpeningEvent);
            }
            UiAction::PickEventChoice(idx) => run.apply_event_choice(idx),
            UiAction::MapSelectNode(node_id) => {
                if run.reachable_nodes().contains(&node_id) {
                    run.selected_node = Some(node_id);
                }
            }
            UiAction::MapLaunchSelected => tech_tree.inspect_stop(&mut run),
            UiAction::BriefingBack => tech_tree.back_to_map(&mut run),
            UiAction::MapReturnHangar => tech_tree.confirm = Some(ConfirmAction::Abandon),
            UiAction::ReturnHangar => {
                let starter = starter_for_run(&run);
                replay.reset_for_new_combat();
                run.start_fresh_run(starter, fresh_seed(), RunPhase::Hangar);
            }
            UiAction::BriefingSelectSquadron(idx) => run.select_squadron_idx(idx),
            UiAction::Approach(i) => ops::choose_approach(&mut run, i),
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
                if run.squadron.len() > 1 && !run.shop.removal_used_here && run.gold >= run.shop_remove_cost() {
                    tech_tree.confirm = Some(ConfirmAction::Scrap(uid));
                }
            }
            UiAction::ShopLeave => run.leave_black_market(),
            UiAction::ReplayNextAngle => replay.next_angle(),
            UiAction::QuickRestart => {
                let starter = starter_for_run(&run);
                replay.reset_for_new_combat();
                run.quick_sortie(starter, fresh_seed());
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
    mut tech_tree: ResMut<OverlayState>,
) {
    if !run.active || menu.open || run.phase == RunPhase::InCombat {
        tech_tree.open = false;
        return;
    }
    if tech_tree.confirm.is_some() {
        if keys.just_pressed(KeyCode::Escape) { tech_tree.confirm = None; }
        else if keys.just_pressed(KeyCode::Enter) { tech_tree.accept(&mut run); }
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
                let seed = run.seed;
                if keys.just_pressed(KeyCode::Enter) {
                    run.quick_sortie(plane, seed);
                } else {
                    run.start_fresh_run(plane, seed, RunPhase::OpeningEvent);
                }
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
            if keys.just_pressed(KeyCode::Escape) {
                tech_tree.confirm = Some(ConfirmAction::Abandon);
                return;
            }
            let mut reach = run.reachable_nodes();
            reach.sort_unstable();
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
                tech_tree.inspect_stop(&mut run);
            }
        }
        RunPhase::Briefing => {
            if keys.just_pressed(KeyCode::Escape) {
                tech_tree.back_to_map(&mut run);
                return;
            }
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
            for (i, key) in [KeyCode::KeyZ, KeyCode::KeyX, KeyCode::KeyC].iter().enumerate() {
                if keys.just_pressed(*key) { ops::choose_approach(&mut run, i); }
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
                if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA) {
                    run.selected_reward_idx = run.selected_reward_idx.saturating_sub(1);
                } else if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD) {
                    run.selected_reward_idx = (run.selected_reward_idx + 1).min(n.saturating_sub(1));
                } else if keys.just_pressed(KeyCode::KeyK) {
                    run.claim_kit();
                } else if keys.just_pressed(KeyCode::Digit1) && n >= 1 {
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
            if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::ArrowRight) {
                let i = run.squadron.iter().position(|a| Some(a.uid) == run.hangar_selected_uid).unwrap_or(0);
                let next = if keys.just_pressed(KeyCode::ArrowLeft) { i.saturating_sub(1) } else { (i + 1).min(run.squadron.len()-1) };
                run.hangar_selected_uid = Some(run.squadron[next].uid);
            }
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
            if replay.can_interrupt() {
                if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::KeyR) {
                    let starter = starter_for_run(&run);
                    replay.reset_for_new_combat();
                    if keys.just_pressed(KeyCode::KeyR) {
                        run.quick_sortie(starter, fresh_seed());
                    } else {
                        run.start_fresh_run(starter, fresh_seed(), RunPhase::OpeningEvent);
                    }
                } else if keys.just_pressed(KeyCode::Space) {
                    replay.next_angle();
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
                            "战场追踪  ·  {}  |  {}  ({:.1}s 后切入上帝视角 10 秒慢动作回放)",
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
                            "战斗回放  /  第 {} 遍    {}    交战目标  {}{slow}",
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
    tech_tree: Res<OverlayState>,
    registry: Res<AircraftRegistry>,
    europe_tex: Option<Res<EuropeMapTexture>>,
    _bcam: Option<Res<BriefingCameraState>>,
    font: Res<NameplateFont>,
    mut stamp: ResMut<RenderedStamp>,
    roots: Query<Entity, With<RoguelikeUiRoot>>,
) {
    let mut next_stamp = RenderedStamp::from_state(
        &run,
        assist.mode,
        &replay,
        tech_tree.open,
        font.supports_cjk,
    );
    next_stamp.confirm = tech_tree.confirm;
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
        RunPhase::Briefing => build_briefing_screen(&mut commands, &run, &registry, f, cjk, tech_tree.before_briefing.is_some()),
        RunPhase::PostCombatReward => build_post_combat_drop_screen(&mut commands, &run, &registry, f, cjk),
        RunPhase::RepairHangar => build_repair_hangar_screen(&mut commands, &run, f, cjk),
        RunPhase::BlackMarket => build_black_market_screen(&mut commands, &run, &registry, f, cjk),
        RunPhase::DeathReplay => build_death_replay_overlay(&mut commands, &run, &replay, f, cjk),
        RunPhase::RunVictory | RunPhase::RunDefeat => build_debrief_screen(&mut commands, &run, f, cjk),
        RunPhase::InCombat => {}
    }

    if let Some(action) = tech_tree.confirm {
        ops::confirm_dialog(&mut commands, &run, action, f, cjk);
    } else if tech_tree.open && run.phase != RunPhase::DeathReplay {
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
                        "科技树   [T]".to_string()
                    } else {
                        format!("科技树  {rank_txt}  [T]")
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
// The flight desk shares one layout and consistent action styles.
#[path = "ops_ui.rs"]
mod ops;
use ops::{build_hangar_screen, build_route_map_screen, build_briefing_screen};

fn build_post_combat_drop_screen(
    commands: &mut Commands,
    run: &RoguelikeRun,
    registry: &AircraftRegistry,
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

            ops::build_spoils(root, run, registry, font, cjk);
        });
}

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
                    "野战机库   /   一次免费整备"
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
                        "选择整备对象    ← / →"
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
                                width: px(275),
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
                                    if damaged { format!("[1] 全面修复   当前机体 {}%", ac.hull_percent(&run.buffs)) }
                                    else { "状态完好，无需维修".into() }
                                } else {
                                    if damaged { format!("[1] REPAIR   {}%", ac.hull_percent(&run.buffs)) } else { "No damage".into() }
                                }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(16.5), ..default() },
                                TextColor(ACCENT_GREEN),
                            ));
                            b.spawn((
                                Text::new(if cjk {
                                    if damaged { "修复所有部件和飞行员，消耗本次整备机会。" } else { "可改装本机，或选择一架受损战机。" }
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
                                        format!("[2]   升至第 {} 级改装", next_tier)
                                    } else {
                                        format!("[2] MAX FULL TIER {} (ALL 3 WT MODS!)", next_tier)
                                    }),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(16.5), ..default() },
                                    TextColor(BTN_PRIMARY_TEXT),
                                ));
                                b.spawn((
                                    Text::new(if cjk {
                                        WtMod::tier_summary_zh(next_tier)
                                    } else {
                                        WtMod::tier_summary_ascii(next_tier)
                                    }),
                                    TextFont { font: font.clone(), font_size: FontSize::Px(14.0), ..default() },
                                    TextColor(BTN_PRIMARY_TEXT),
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
                    "前线黑市   /   补充战备"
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
                                "二、购买机体改装（选 1 架战机直接升满下一级 3 项改装）"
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
                        UiAction::QuickRestart,
                        BtnStyle::Primary,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(if cjk {
                                "快速再战  (R)"
                            } else {
                                "Quick restart (R)"
                            }),
                            TextFont { font: font.clone(), font_size: FontSize::Px(16.0), ..default() },
                            TextColor(BTN_PRIMARY_TEXT),
                        ));
                    });

                    ops::button(bar, font, UiAction::RestartCampaign, BtnStyle::Secondary,
                        if cjk { "自选战役  (Enter)" } else { "Plan campaign (Enter)" });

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
                            width: percent(31),
                            min_height: px(180),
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
                                Text::new(if cjk { choice.flavor_zh.as_str() } else { "" }),
                                TextFont { font: font.clone(), font_size: FontSize::Px(12.0), ..default() },
                                TextColor(TEXT_SECONDARY),
                            ));
                        });
                        card.spawn((
                            Text::new(if cjk {
                                if sel { "确认    Enter".into() } else { format!("选择    {}", idx + 1) }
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
                    "A / D 选择     Enter 确认     也可点击卡片或按对应数字键直接选择"
                } else {
                    "A / D to select     Enter to confirm     Click or press the number to choose directly"
                }),
                TextFont { font: font.clone(), font_size: FontSize::Px(13.0), ..default() },
                TextColor(TEXT_PRIMARY),
                BackgroundColor(PANEL_BG),
                Node { padding: UiRect::all(px(8)), ..default() },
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

#[cfg(test)]
mod campaign_ui_tests {
    use super::*;

    #[test]
    fn backing_out_of_a_briefing_restores_route_and_rng_but_never_rerolls_events() {
        let mut run = RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 93, RunPhase::RouteMap);
        let mut ui = OverlayState::default();
        let rng = run.rng_state;
        ui.inspect_stop(&mut run);
        assert_eq!(run.phase, RunPhase::Briefing);
        let yaw = run.briefing.arena_yaw_rad;
        ui.back_to_map(&mut run);
        assert_eq!(run.phase, RunPhase::RouteMap);
        assert!(run.current_node.is_none() && run.seen_variants.is_empty());
        assert_eq!(run.rng_state, rng);
        ui.inspect_stop(&mut run);
        assert_eq!(run.briefing.arena_yaw_rad, yaw);
        ui.back_to_map(&mut run);
        run.map.nodes[0].tier = RoomTier::Event;
        ui.inspect_stop(&mut run);
        assert_eq!(run.phase, RunPhase::RandomEvent);
        assert!(ui.before_briefing.is_none());
    }
}
