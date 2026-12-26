//! Complete Slay-the-Spire × WWII Air-Combat Roguelike Client UI:
//!
//! 1. **Hangar Ready Room (`RunPhase::Hangar`)**: 5 Nations × 10–11 WT 2.61 Fighters
//!    illustrated tech-tree preview + full-screen starter artwork + AI Assist selector.
//! 2. **Opening Positive Event & Mystery Random Events (`OpeningEvent` / `RandomEvent`)**.
//! 3. **WWII Europe Strategic Route Map (`RouteMap`)**: Real European coastline
//!    cartography texture, Ireland / Corsica / North Africa starts -> Berlin Boss,
//!    6 POI types (`小怪 / 事件 / 王牌 / 机库 / 黑市 / 柏林`) & Squadron bar.
//! 4. **Pre-Combat Briefing (`Briefing`)**: Squadron, projected approach chart and enemy recon.
//! 5. **Post-Combat Nation-Locked Aircraft Drops & Gold (`PostCombatReward`)**.
//! 6. **Forward Repair Hangar (`RepairHangar`)**: Repair 1 plane to 100% OR max 1 full Mod Tier.
//! 7. **European Black Market (`BlackMarket`)**: Buy 1 of 3 same-nation planes `[-1..+2 BR]`,
//!    buy a full Mod Tier upgrade, or remove a plane with Gold.
//! 8. **Cinematic Death Replay Overlay (`DeathReplay`)**: Interruptible killer cam ->
//!    auto-looping God's-Eye 10s slow-mo replay with instant Next-Run button.
//! 9. **Campaign Victory / Defeat Debrief (`RunVictory` / `RunDefeat`)**.

use bevy::prelude::*;
use openthunder::planes;
use openthunder::settings::Settings;

use crate::ai::NameplateFont;
use crate::aircraft::{AircraftRegistry, AircraftSpec};
use crate::death_replay::{DeathReplayState, ReplayStage};
use crate::europe_briefing::EuropeMapTexture;
use crate::menu::GameMenu;
use crate::pilot_assist::{PilotAssistMode, PilotAssistState};
use crate::roguelike::{
    DropOrigin, MAP_COLUMNS, RoguelikeRun, RoomTier, RunPhase, STARTER_PLANES, WtMod, plane_br,
};
use crate::ui_theme::*;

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
    ClaimKit,
    Confirm,
    Cancel,
    PickEventChoice(usize),
    MapSelectNode(usize),
    MapView(ops::chart::Control),
    MapLaunchSelected,
    MapReturnHangar,
    // Briefing controls
    BriefingSelectSquadron(usize),
    Approach(usize),
    BriefingLaunch,
    BriefingBack,
    // Tech Tree Reference Overlay Modal toggle (top-right on Hangar & plane selection screens!)
    ToggleTechTree,
    TreeSetEra(usize),
    TreeFlySelected,
    // War Thunder 61-map Propeller Air Map Selector toggle (`[L]` key / top-right button)
    ToggleMapPicker,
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
    Restart(RestartMode),
}

#[derive(Clone, Copy, Debug)]
enum RestartMode {
    Quick,
    Plan,
    SameMap,
    Hangar,
}

#[derive(Component, Clone, Copy)]
enum BtnStyle {
    Control,
    Card {
        selected: bool,
    },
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
pub(super) struct OverlayState {
    pub(super) open: bool,
    pub(super) tree_era: usize,
    pub(super) tree_preview: Option<&'static str>,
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
    tree_era: usize,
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
        tree_era: usize,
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
        let mut sq_sig =
            (run.squadron.len() as u64).wrapping_mul(31) ^ (run.active_aircraft_idx as u64);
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
            tree_era,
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
        install_type_style(app);
        app.init_resource::<RenderedStamp>()
            .init_resource::<air_art::Library>()
            .add_systems(Startup, air_art::load_stationery)
            .init_resource::<OverlayState>()
            .init_resource::<ops::chart::View>()
            .add_systems(
                Update,
                (
                    handle_ui_buttons,
                    handle_ui_keyboard,
                    rebuild_roguelike_ui,
                    poster::focus,
                    poster::inspect,
                    air_art::resolve,
                    ops::chart::update,
                    ops::chart::clip_segments,
                    ops::briefing_chart::update,
                    update_live_dynamic_ui,
                    style_interactive_buttons,
                )
                    .chain()
                    .before(crate::menu::toggle_menu),
            );
    }
}

fn stat_bars_for_spec(spec: &AircraftSpec) -> [(f32, String); 4] {
    let wep_hp = (spec.max_power
        * if spec.has_wep {
            spec.wep_multiplier
        } else {
            1.0
        })
        / 745.7;
    let pwr_ratio = wep_hp / spec.mass.max(1000.0);
    let wing_load = spec.mass / spec.wing_area.max(1.0);
    let vne_kmh = spec.max_ias * 3.6;
    let roll_lock = spec.aileron_effective_speed * 3.6;
    [
        (
            ((vne_kmh - 500.0) / 420.0).clamp(0.14, 1.0),
            format!("Vne {:.0} km/h", vne_kmh),
        ),
        (
            ((pwr_ratio - 0.28) / 0.42).clamp(0.16, 1.0),
            format!("{:.0} hp ({:.0} hp/t)", wep_hp, pwr_ratio * 1000.0),
        ),
        (
            ((215.0 - wing_load) / 145.0).clamp(0.16, 1.0),
            format!("{:.0} kg/m2", wing_load),
        ),
        (
            ((roll_lock - 180.0) / 310.0).clamp(0.14, 1.0),
            format!("锁舵 {:.0} km/h", roll_lock),
        ),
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

fn start_from_hangar(run: &mut RoguelikeRun) {
    run.start_fresh_run(run.player_plane.clone(), run.seed, RunPhase::OpeningEvent);
}

fn starter_for_run(run: &RoguelikeRun) -> String {
    STARTER_PLANES
        .iter()
        .copied()
        .find(|&p| crate::roguelike::plane_nation(p) == run.nation)
        .unwrap_or(STARTER_PLANES[0])
        .to_string()
}

impl RestartMode {
    fn start(self, run: &mut RoguelikeRun, replay: &mut DeathReplayState) {
        let starter = starter_for_run(run);
        replay.reset_for_new_combat();
        match self {
            Self::Quick => run.quick_sortie(starter, fresh_seed()),
            Self::Plan => run.start_fresh_run(starter, fresh_seed(), RunPhase::OpeningEvent),
            Self::SameMap => run.start_fresh_run(starter, run.seed, RunPhase::OpeningEvent),
            Self::Hangar => run.start_fresh_run(starter, fresh_seed(), RunPhase::Hangar),
        }
    }
}

impl OverlayState {
    // A briefing is still a preview. Once a stop resolves an event, opens a
    // shop or launches combat, there is no route snapshot to roll back to.
    fn inspect_stop(&mut self, run: &mut RoguelikeRun) {
        let reachable = run.reachable_nodes();
        let Some(id) = run
            .selected_node
            .filter(|id| reachable.contains(id))
            .or_else(|| reachable.first().copied())
        else {
            return;
        };
        self.before_briefing = run.preview_sortie(id).map(|_| run.clone());
        run.enter_map_node(id);
    }

    fn back_to_map(&mut self, run: &mut RoguelikeRun) {
        if run.phase != RunPhase::Briefing {
            return;
        }
        if let Some(mut old) = self.before_briefing.take() {
            old.campaign_elapsed_secs = run.campaign_elapsed_secs;
            old.pending_hangar_refresh = true;
            *run = old;
        }
    }

    fn accept(&mut self, run: &mut RoguelikeRun) {
        match self.confirm.take() {
            Some(ConfirmAction::Abandon) => {
                run.start_fresh_run(starter_for_run(run), fresh_seed(), RunPhase::Hangar)
            }
            Some(ConfirmAction::Scrap(uid)) => {
                run.shop_remove_plane(uid);
            }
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
    mut chart: ResMut<ops::chart::View>,
    mut wt_maps: Option<ResMut<crate::wt_maps::WtMapManager>>,
    interactions: Query<(&Interaction, &UiAction), Changed<Interaction>>,
) {
    if run.phase != RunPhase::Briefing && tech_tree.before_briefing.is_some() {
        tech_tree.before_briefing = None;
    }
    if !run.active || menu.open || run.phase == RunPhase::InCombat {
        tech_tree.open = false;
        return;
    }
    if wt_maps.as_deref().is_some_and(|m| m.picker_open) {
        return;
    }
    for (interaction, action) in &interactions {
        if *interaction != Interaction::Pressed {
            continue;
        }
        if tech_tree.open
            && !matches!(
                action,
                UiAction::ToggleTechTree | UiAction::TreeSetEra(_) | UiAction::TreeFlySelected
            )
        {
            continue;
        }
        if tech_tree.confirm.is_some() && !matches!(action, UiAction::Confirm | UiAction::Cancel) {
            continue;
        }
        match *action {
            UiAction::Confirm => tech_tree.accept(&mut run),
            UiAction::Cancel => tech_tree.confirm = None,
            UiAction::ClaimKit => run.claim_kit(),
            UiAction::ToggleTechTree => {
                tech_tree.open = !tech_tree.open;
                if tech_tree.open {
                    tech_tree.tree_preview = planes::find(&run.player_plane).map(|p| p.id);
                }
            }
            UiAction::TreeSetEra(era) => {
                tech_tree.tree_era = era.min(3);
            }
            UiAction::TreeFlySelected => {
                let target = tech_tree
                    .tree_preview
                    .or_else(|| planes::find(&run.player_plane).map(|p| p.id))
                    .unwrap_or(STARTER_PLANES[0]);
                replay.reset_for_new_combat();
                run.quick_sortie(target.to_string(), fresh_seed());
                tech_tree.open = false;
            }
            UiAction::ToggleMapPicker => {
                if let Some(ref mut mgr) = wt_maps {
                    mgr.picker_open = !mgr.picker_open;
                }
            }
            UiAction::HangarSelectPlane(idx) => {
                if let Some(&name) = STARTER_PLANES.get(idx) {
                    let seed = run.seed;
                    run.start_fresh_run(name.to_string(), seed, RunPhase::Hangar);
                    save_preferred_plane(name);
                }
            }
            UiAction::HangarSetAssist(mode) => assist.set_mode(mode),
            UiAction::HangarStartCampaign => start_from_hangar(&mut run),
            UiAction::PickEventChoice(idx) => run.apply_event_choice(idx),
            UiAction::MapView(control) => chart.request(control),
            UiAction::MapSelectNode(node_id) => {
                if run.reachable_nodes().contains(&node_id) {
                    run.selected_node = Some(node_id);
                    chart.request(ops::chart::Control::Reveal);
                }
            }
            UiAction::MapLaunchSelected => tech_tree.inspect_stop(&mut run),
            UiAction::BriefingBack => tech_tree.back_to_map(&mut run),
            UiAction::MapReturnHangar => tech_tree.confirm = Some(ConfirmAction::Abandon),
            UiAction::Restart(mode) => mode.start(&mut run, &mut replay),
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
                if run.squadron.len() > 1
                    && !run.shop.removal_used_here
                    && run.gold >= run.shop_remove_cost()
                {
                    tech_tree.confirm = Some(ConfirmAction::Scrap(uid));
                }
            }
            UiAction::ShopLeave => run.leave_black_market(),
            UiAction::ReplayNextAngle => replay.next_angle(),
        }
        break;
    }
}

/// Keyboard navigation & shortcuts across all screens (including Briefing hemisphere
/// tuning & Death Replay instant next-run interrupt!).
fn handle_ui_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    menu: Res<GameMenu>,
    wt_maps: Option<Res<crate::wt_maps::WtMapManager>>,
    mut run: ResMut<RoguelikeRun>,
    mut assist: ResMut<PilotAssistState>,
    mut replay: ResMut<DeathReplayState>,
    mut tech_tree: ResMut<OverlayState>,
) {
    if !run.active || menu.open || run.phase == RunPhase::InCombat {
        tech_tree.open = false;
        return;
    }
    if wt_maps.as_deref().is_some_and(|m| m.picker_open) {
        return;
    }
    if tech_tree.confirm.is_some() {
        if keys.just_pressed(KeyCode::Escape) {
            tech_tree.confirm = None;
        } else if keys.just_pressed(KeyCode::Enter) {
            tech_tree.accept(&mut run);
        }
        return;
    }
    if keys.just_pressed(KeyCode::KeyT) && run.phase != RunPhase::DeathReplay {
        tech_tree.open = !tech_tree.open;
        if tech_tree.open {
            tech_tree.tree_preview = planes::find(&run.player_plane).map(|p| p.id);
        }
        return;
    }
    if tech_tree.open {
        if keys.just_pressed(KeyCode::Escape) {
            tech_tree.open = false;
        } else if keys.just_pressed(KeyCode::Digit1) {
            tech_tree.tree_era = 0;
        } else if keys.just_pressed(KeyCode::Digit2) {
            tech_tree.tree_era = 1;
        } else if keys.just_pressed(KeyCode::Digit3) {
            tech_tree.tree_era = 2;
        } else if keys.just_pressed(KeyCode::Digit4) {
            tech_tree.tree_era = 3;
        } else if keys.just_pressed(KeyCode::KeyA) || keys.just_pressed(KeyCode::ArrowLeft) {
            tech_tree.tree_era = tech_tree.tree_era.saturating_sub(1);
        } else if keys.just_pressed(KeyCode::KeyD) || keys.just_pressed(KeyCode::ArrowRight) {
            tech_tree.tree_era = (tech_tree.tree_era + 1).min(3);
        } else if keys.just_pressed(KeyCode::Enter) {
            let target = tech_tree
                .tree_preview
                .or_else(|| planes::find(&run.player_plane).map(|p| p.id))
                .unwrap_or(STARTER_PLANES[0]);
            replay.reset_for_new_combat();
            run.quick_sortie(target.to_string(), fresh_seed());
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
            if keys.any_just_pressed([
                KeyCode::ArrowLeft,
                KeyCode::KeyA,
                KeyCode::ArrowUp,
                KeyCode::KeyW,
            ]) {
                let nxt = cur.saturating_sub(1);
                if nxt != cur {
                    let seed = run.seed;
                    run.start_fresh_run(STARTER_PLANES[nxt].to_string(), seed, RunPhase::Hangar);
                    save_preferred_plane(STARTER_PLANES[nxt]);
                }
            } else if keys.any_just_pressed([
                KeyCode::ArrowRight,
                KeyCode::KeyD,
                KeyCode::ArrowDown,
                KeyCode::KeyS,
            ]) {
                let nxt = (cur + 1).min(STARTER_PLANES.len() - 1);
                if nxt != cur {
                    let seed = run.seed;
                    run.start_fresh_run(STARTER_PLANES[nxt].to_string(), seed, RunPhase::Hangar);
                    save_preferred_plane(STARTER_PLANES[nxt]);
                }
            } else if keys.any_just_pressed([KeyCode::Enter, KeyCode::Space]) {
                start_from_hangar(&mut run);
            }
        }
        RunPhase::OpeningEvent | RunPhase::RandomEvent => {
            let n = run.active_event.as_ref().map_or(0, |e| e.choices.len());
            if n == 0 {
                return;
            }
            if keys.any_just_pressed([
                KeyCode::ArrowLeft,
                KeyCode::KeyA,
                KeyCode::ArrowUp,
                KeyCode::KeyW,
            ]) {
                run.selected_event_idx = run.selected_event_idx.saturating_sub(1);
            } else if keys.any_just_pressed([
                KeyCode::ArrowRight,
                KeyCode::KeyD,
                KeyCode::ArrowDown,
                KeyCode::KeyS,
            ]) {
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
                run.briefing.azimuth_deg = (run.briefing.azimuth_deg - 15.0)
                    .max(-crate::roguelike::BRIEFING_MAX_AZIMUTH_DEG);
            }
            if keys.just_pressed(KeyCode::KeyD) || keys.just_pressed(KeyCode::ArrowRight) {
                run.briefing.azimuth_deg = (run.briefing.azimuth_deg + 15.0)
                    .min(crate::roguelike::BRIEFING_MAX_AZIMUTH_DEG);
            }
            for (i, key) in [KeyCode::KeyZ, KeyCode::KeyX, KeyCode::KeyC]
                .iter()
                .enumerate()
            {
                if keys.just_pressed(*key) {
                    ops::choose_approach(&mut run, i);
                }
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
                } else if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD)
                {
                    run.selected_reward_idx =
                        (run.selected_reward_idx + 1).min(n.saturating_sub(1));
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
                let i = run
                    .squadron
                    .iter()
                    .position(|a| Some(a.uid) == run.hangar_selected_uid)
                    .unwrap_or(0);
                let next = if keys.just_pressed(KeyCode::ArrowLeft) {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(run.squadron.len() - 1)
                };
                run.hangar_selected_uid = Some(run.squadron[next].uid);
            }
            if let Some(uid) = run
                .hangar_selected_uid
                .or_else(|| run.squadron.first().map(|ac| ac.uid))
            {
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
        RunPhase::DeathReplay | RunPhase::RunVictory | RunPhase::RunDefeat => {
            let in_replay = run.phase == RunPhase::DeathReplay;
            if in_replay && !replay.can_interrupt() {
                return;
            }
            let mode = if keys.just_pressed(KeyCode::KeyR) {
                RestartMode::Quick
            } else if keys.just_pressed(KeyCode::KeyF) {
                RestartMode::SameMap
            } else if keys.just_pressed(KeyCode::Enter) {
                RestartMode::Plan
            } else if keys.just_pressed(KeyCode::Escape) {
                RestartMode::Hangar
            } else {
                if in_replay && keys.just_pressed(KeyCode::Space) {
                    replay.next_angle();
                }
                return;
            };
            mode.start(&mut run, &mut replay);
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
                        if cjk {
                            "  【慢动作 · 致命瞬间】"
                        } else {
                            "  [SLOW-MO IMPACT]"
                        }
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
                    *col = TextColor(if replay.is_slow_mo {
                        ACCENT_GOLD
                    } else {
                        ACCENT_CYAN
                    });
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
            *bg = BackgroundColor(if replay.is_slow_mo { ACCENT_GOLD } else { RED });
        }
    }
}

fn style_interactive_buttons(
    mut buttons: Query<
        (
            &Interaction,
            &BtnStyle,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        Changed<Interaction>,
    >,
) {
    for (state, style, mut bg, mut border) in &mut buttons {
        let hover = *state != Interaction::None;
        let (fill, edge) = match *style {
            BtnStyle::Card { selected } => (
                match (selected, hover) {
                    (true, true) => BTN_PRIMARY_HOVER,
                    (true, false) => RED,
                    (false, true) => Color::srgb_u8(255, 204, 134),
                    (false, false) => PAPER,
                },
                Color::NONE,
            ),
            BtnStyle::Control => (
                if hover { CARD_HOVER } else { SHADE },
                if hover { PAPER } else { BORDER_SUBTLE },
            ),
            BtnStyle::Node {
                tier,
                reachable,
                selected,
                cleared,
            } => {
                let base = node_colors(tier, reachable, selected, cleared);
                if hover && reachable {
                    (
                        if selected {
                            BTN_PRIMARY_HOVER
                        } else {
                            CARD_HOVER
                        },
                        PAPER,
                    )
                } else {
                    base
                }
            }
        };
        bg.0 = fill;
        *border = BorderColor::all(edge);
    }
}
fn node_colors(tier: RoomTier, reachable: bool, selected: bool, cleared: bool) -> (Color, Color) {
    if selected {
        (RED, PAPER)
    } else if cleared {
        (SHADE, ACCENT_GREEN)
    } else if reachable {
        (INK, PAPER)
    } else if tier == RoomTier::BigBoss {
        (INK, ACCENT_RED)
    } else {
        (INK, INK)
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
    stationery: Res<air_art::Stationery>,
    maps: Option<Res<crate::wt_maps::WtMapManager>>,
    font: Res<NameplateFont>,
    mut stamp: ResMut<RenderedStamp>,
    roots: Query<Entity, With<RoguelikeUiRoot>>,
) {
    let mut next_stamp = RenderedStamp::from_state(
        &run,
        assist.mode,
        &replay,
        tech_tree.open,
        tech_tree.tree_era,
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

    let mut d = poster::Desk::new(&stationery, &font.source, cjk);
    d.maps = maps.is_some();
    commands
        .spawn((
            poster::at(0., 0., 100., 100.),
            GlobalZIndex(18),
            RoguelikeUiRoot,
        ))
        .with_children(|p| match run.phase {
            RunPhase::Hangar => poster::ready_room(p, &run, assist.mode, &d),
            RunPhase::OpeningEvent | RunPhase::RandomEvent => poster::event(p, &run, &d),
            RunPhase::RouteMap => ops::route(p, &run, &d),
            RunPhase::Briefing => {
                ops::briefing(p, &run, &registry, &d, tech_tree.before_briefing.is_some())
            }
            RunPhase::PostCombatReward => fleet::rewards(p, &run, &registry, &d),
            RunPhase::RepairHangar => fleet::repair(p, &run, &d),
            RunPhase::BlackMarket => fleet::market(p, &run, &registry, &d),
            RunPhase::DeathReplay => fleet::replay(p, &replay, &d),
            RunPhase::RunVictory | RunPhase::RunDefeat => fleet::debrief(p, &run, &d),
            RunPhase::InCombat => {}
        });
    if let Some(action) = tech_tree.confirm {
        ops::confirm_dialog(&mut commands, &run, action, &d);
    } else if tech_tree.open && run.phase != RunPhase::DeathReplay {
        poster::tree(&mut commands, &run, tech_tree.tree_era, tech_tree.tree_preview, &d);
    }
}
#[path = "air_art.rs"]
pub(crate) mod air_art;
#[path = "fleet_ui.rs"]
mod fleet;
#[path = "ops_ui.rs"]
mod ops;
#[path = "poster_ui.rs"]
pub(crate) mod poster;

#[cfg(test)]
mod campaign_ui_tests {
    use super::*;

    #[test]
    fn hangar_launch_keys_open_supplies_for_the_selected_aircraft() {
        for key in [KeyCode::Enter, KeyCode::Space] {
            for name in STARTER_PLANES {
                let mut keys = ButtonInput::default();
                keys.press(key);
                let mut app = App::new();
                app.insert_resource(keys)
                    .insert_resource(RoguelikeRun::new_campaign(
                        true,
                        name.to_owned(),
                        93,
                        RunPhase::Hangar,
                    ))
                    .init_resource::<GameMenu>()
                    .init_resource::<OverlayState>()
                    .init_resource::<PilotAssistState>()
                    .init_resource::<DeathReplayState>()
                    .add_systems(Update, handle_ui_keyboard);
                app.update();
                let run = app.world().resource::<RoguelikeRun>();
                assert_eq!(run.player_plane, name);
                assert_eq!(run.phase, RunPhase::OpeningEvent);
                assert_eq!(run.seed, 93);
                assert!(!run.active_event.as_ref().unwrap().choices.is_empty());
                assert!(!run.pending_launch_encounter);
            }
        }
    }

    #[test]
    fn retry_preserves_the_opening_and_first_encounters_but_resets_all_progress() {
        let mut replay = DeathReplayState::default();
        for name in STARTER_PLANES {
            let mut run = RoguelikeRun::new_campaign(true, name.into(), 93, RunPhase::OpeningEvent);
            let opening = |r: &RoguelikeRun| {
                r.active_event
                    .as_ref()
                    .unwrap()
                    .choices
                    .iter()
                    .map(|c| c.title_ascii.clone())
                    .collect::<Vec<_>>()
            };
            let encounters = |r: &RoguelikeRun| {
                r.map.columns[0]
                    .iter()
                    .map(|&id| {
                        let (objective, encounter) = r.preview_sortie(id).unwrap();
                        (
                            objective,
                            encounter.variant_id,
                            encounter.enemies[0].lateral_m,
                        )
                    })
                    .collect::<Vec<_>>()
            };
            let expected = (opening(&run), encounters(&run), run.gold);
            run.apply_event_choice(0);
            run.enter_map_node(1);
            run.gold += 123;
            run.kills += 5;
            run.phase = RunPhase::DeathReplay;
            replay.stage = ReplayStage::KillerCam;
            RestartMode::SameMap.start(&mut run, &mut replay);
            assert_eq!(run.seed, 93);
            assert_eq!(run.player_plane, name);
            assert_eq!(run.phase, RunPhase::OpeningEvent);
            assert_eq!(replay.stage, ReplayStage::Idle);
            assert_eq!(run.kills, 0);
            assert!(run.current_node.is_none() && run.seen_variants.is_empty());
            assert_eq!((opening(&run), encounters(&run), run.gold), expected);
        }
    }

    #[test]
    fn backing_out_of_a_briefing_restores_route_and_rng_but_never_rerolls_events() {
        let mut run =
            RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 93, RunPhase::RouteMap);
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
