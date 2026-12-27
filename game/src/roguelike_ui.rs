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
//! 7. **European Black Market (`BlackMarket`)**: Aircraft, rewards and paid hangar services.
//! 8. **Cinematic Death Replay Overlay (`DeathReplay`)**: Interruptible killer cam ->
//!    auto-looping God's-Eye 10s slow-mo replay with instant Next-Run button.
//! 9. **Campaign Victory / Defeat Debrief (`RunVictory` / `RunDefeat`)**.

use bevy::prelude::*;
use openthunder::planes;
use openthunder::settings::Settings;

use crate::ai::NameplateFont;
use crate::audio::{AudioEventQueue, Cue};
use crate::aircraft::{AircraftRegistry, AircraftSpec};
use crate::death_replay::{DeathReplayState, ReplayStage};
use crate::europe_briefing::EuropeMapTexture;
use crate::menu::GameMenu;
use crate::pilot_assist::{PilotAssistMode, PilotAssistState};
use crate::roguelike::{
    DropOrigin, MAP_COLUMNS, RewardChoice, RoguelikeRun, RoomTier, RunPhase, STARTER_PLANES, WtMod, plane_br,
};
use crate::ui_theme::*;
use campaign::{FleetMode, Panel};

#[derive(Component)]
struct RoguelikeUiRoot;

#[derive(Component)]
struct LiveReplayStatusText;

#[derive(Component)]
struct LiveReplayBarFill;

#[derive(Component, Clone, Copy, Debug)]
enum UiAction {
    Book,
    Panel(Panel),
    PanelItem(usize),
    ClosePanel,
    InspectReward(usize),
    ApplyPanel,
    Rack,
    ChoosePod(crate::rewards::Perk),
    HangarSelectPlane(usize),
    HangarSetAssist(PilotAssistMode),
    HangarStartCampaign,
    SelectReward(RewardChoice),
    ConfirmReward,
    ClearReward,
    Confirm,
    Cancel,
    MapSelectNode(usize),
    MapView(ops::chart::Control),
    MapLaunchSelected,
    MapReturnHangar,
    // Briefing controls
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
    AckMiniBossGrant,
    // Repair Hangar
    RepairLeave,
    // Black Market
    ShopBuyReward(usize),
    ShopLeave,
    // Death Replay & Debrief
    ReplayNextAngle,
    Restart(RestartMode),
}

#[derive(Clone, Copy, Debug)]
enum RestartMode {
    NewRun,
    SameMap,
    Hangar,
}


#[derive(Clone, Copy, PartialEq, Eq)]
enum ConfirmAction {
    Abandon,
    Scrap(u64),
    LaunchDamaged(u64),
}

#[derive(Resource, Default)]
pub(super) struct OverlayState {
    pub(super) book: Option<usize>,
    panel: Option<Panel>,
    cursor: usize,
    pub(super) open: bool,
    pub(super) tree_era: usize,
    pub(super) tree_preview: Option<&'static str>,
    before_briefing: Option<RoguelikeRun>,
    confirm: Option<ConfirmAction>,
}

#[derive(Resource, Default, PartialEq, Eq)]
struct RenderedStamp {
    book: Option<usize>,
    panel: Option<Panel>,
    cursor: usize,
    acquisitions: usize,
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
    pending_reward: Option<RewardChoice>,
    active_event_id: u32,
    briefing_alt_i: i32,
    briefing_az_i: i32,
    reward_len: usize,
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
            RunPhase::BossIntro | RunPhase::InCombat => 5,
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
                .wrapping_add(
                    a.loadout
                        .pod
                        .map_or(0, |store| (store.perk as u64 + 1) << 30),
                )
                .wrapping_add((a.hull_percent(&run.buffs) as u64) << 20);
        }
        let mut sh_sig = 0;
        for (i, sold) in run.shop.plane_offers.iter().map(|o| o.purchased)
            .chain(run.shop.reward_offers.iter().map(|o| o.purchased)).enumerate()
        {
            if sold { sh_sig |= 1u64 << i; }
        }
        let replay_stage = match replay.stage {
            ReplayStage::Idle => 0,
            ReplayStage::KillerCam => 1,
            ReplayStage::GodEyeRewind => 2,
        };
        Self {
            initialized: true,
            book: None,
            panel: None,
            cursor: 0,
            acquisitions: run.inventory.history.len(),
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
            pending_reward: run.pending_reward,
            active_event_id: run.active_event.as_ref().map_or(0, |e| e.event_id),
            briefing_alt_i: (run.briefing.alt_frac * 100.0).round() as i32,
            briefing_az_i: run.briefing.azimuth_deg.round() as i32,
            reward_len: run.reward_choices.len(),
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

// Resolve all screen changes after input, before any outgoing widgets are replaced.
#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
pub(crate) struct PreparePage;

pub struct RoguelikeUiPlugin;

impl Plugin for RoguelikeUiPlugin {
    fn build(&self, app: &mut App) {
        install_type_style(app);
        paint::install(app);
        reward_tear::install(app);
        app.init_resource::<RenderedStamp>()
            .init_resource::<BattleCut>()
            .init_resource::<air_art::Library>()
            .add_systems(Startup, air_art::load_stationery)
            .init_resource::<OverlayState>()
            .init_resource::<ops::chart::View>()
            .add_systems(
                Update,
                (handle_ui_buttons, handle_ui_keyboard)
                    .chain()
                    .run_if(page_turn::input_ready)
                    .before(crate::menu::toggle_menu),
            )
            .add_systems(
                Update,
                (reward_tear::advance, page_turn::advance)
                    .chain()
                    .in_set(PreparePage)
                    .after(crate::menu::toggle_menu),
            )
            .add_systems(
                Update,
                (
                    rebuild_roguelike_ui.run_if(page_ready).run_if(page_turn::show_page),
                    poster::focus,
                    poster::inspect,
                    air_art::resolve,
                    ops::chart::update,
                    ops::chart::clip_segments,
                    ops::briefing_chart::update,
                    update_live_dynamic_ui,
                )
                    .chain()
                    .after(PreparePage),
            )
            .add_systems(PostUpdate, (page_turn::dialogs, page_turn::rattle).before(bevy::ui::UiSystems::Prepare));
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
            Self::NewRun => run.start_fresh_run(starter, fresh_seed(), RunPhase::OpeningEvent),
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
            // Returning to the route cancels the sortie preview, but keeps hangar work.
            old.inventory.rack = std::mem::take(&mut run.inventory.rack);
            for plane in &mut old.squadron {
                if let Some(current) = run.squadron.iter().find(|a| a.uid == plane.uid) {
                    plane.loadout.pod = current.loadout.pod;
                }
            }
            old.campaign_elapsed_secs = run.campaign_elapsed_secs;
            old.pending_hangar_refresh = true;
            *run = old;
        }
    }

    fn toggle_book(&mut self) {
        self.book = self.book.is_none().then_some(0);
    }

    fn request_launch(&mut self, run: &mut RoguelikeRun) {
        if run.phase != RunPhase::Briefing {
            return;
        }
        let aircraft = run.active_aircraft();
        if aircraft.is_damaged(&run.buffs) {
            self.confirm = Some(ConfirmAction::LaunchDamaged(aircraft.uid));
        } else {
            run.launch_from_briefing();
        }
    }

    fn accept(&mut self, run: &mut RoguelikeRun) {
        match self.confirm.take() {
            Some(ConfirmAction::Abandon) => {
                run.start_fresh_run(starter_for_run(run), fresh_seed(), RunPhase::Hangar)
            }
            Some(ConfirmAction::LaunchDamaged(uid)) => {
                if run.phase == RunPhase::Briefing && run.active_aircraft().uid == uid {
                    run.launch_from_briefing();
                }
            }
            Some(ConfirmAction::Scrap(uid)) => {
                if run.shop_remove_plane(uid) {
                    self.close_panel(run);
                }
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
    if run.phase != RunPhase::Briefing {
        if tech_tree.before_briefing.is_some() {
            tech_tree.before_briefing = None;
        }
        if matches!(tech_tree.confirm, Some(ConfirmAction::LaunchDamaged(_))) {
            tech_tree.confirm = None;
        }
    }
    if !run.active || menu.open || matches!(run.phase, RunPhase::InCombat | RunPhase::BossIntro) {
        tech_tree.open = false;
        tech_tree.book = None;
        tech_tree.panel = None;
        return;
    }
    for (interaction, action) in &interactions {
        if *interaction != Interaction::Pressed {
            continue;
        }
        if wt_maps.as_deref().is_some_and(|m| m.picker_open) {
            if !matches!(action, UiAction::Panel(_)) {
                continue;
            }
            if let Some(ref mut mgr) = wt_maps { mgr.picker_open = false; }
        }
        if tech_tree.panel.is_some() && !matches!(action,
            UiAction::Panel(_) | UiAction::PanelItem(_) | UiAction::ClosePanel |
            UiAction::ApplyPanel | UiAction::Rack | UiAction::ChoosePod(_) |
            UiAction::Confirm | UiAction::Cancel |
            UiAction::MapView(_) | UiAction::ToggleMapPicker)
        {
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
        if tech_tree.book.is_some()
            && !matches!(
                action,
                UiAction::Book | UiAction::InspectReward(_)
            )
        {
            continue;
        }
        match *action {
            UiAction::Book => tech_tree.toggle_book(),
            UiAction::Panel(panel) => {
                if run.phase == RunPhase::BlackMarket && matches!(panel, Panel::Fleet(FleetMode::Upgrade | FleetMode::Remove)) {
                    run.pending_reward = None;
                }
                tech_tree.toggle_panel(panel, &run);
            }
            UiAction::PanelItem(i) => tech_tree.cursor = i,
            UiAction::ClosePanel => tech_tree.close_panel(&run),
            UiAction::InspectReward(i) => tech_tree.book = Some(i),
            UiAction::ApplyPanel => tech_tree.apply_panel(&mut run),
            UiAction::Rack => tech_tree.toggle_rack(&run),
            UiAction::ChoosePod(perk) => tech_tree.choose_store(&run, perk),
            UiAction::Confirm => tech_tree.accept(&mut run),
            UiAction::Cancel => tech_tree.confirm = None,
            UiAction::SelectReward(choice) => reward_ui::select(&mut run, choice),
            UiAction::ConfirmReward => reward_ui::confirm(&mut run),
            UiAction::ClearReward => run.pending_reward = None,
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
            UiAction::Approach(i) => ops::choose_approach(&mut run, i),
            UiAction::BriefingLaunch => tech_tree.request_launch(&mut run),
            UiAction::AckMiniBossGrant => run.acknowledge_miniboss_grant(),
            UiAction::RepairLeave => run.leave_repair_hangar(),
            UiAction::ShopBuyReward(idx) => tech_tree.buy_reward(&mut run, idx),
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
    if !run.active || menu.open || matches!(run.phase, RunPhase::InCombat | RunPhase::BossIntro) {
        tech_tree.open = false;
        return;
    }
    if wt_maps.as_deref().is_some_and(|m| m.picker_open) {
        return;
    }
    if tech_tree.confirm.is_some() {
        // A click and Enter on the same frame must not also accept a new dialog.
        if tech_tree.is_changed() {
            return;
        }
        if keys.just_pressed(KeyCode::Escape) {
            tech_tree.confirm = None;
        } else if keys.just_pressed(KeyCode::Enter) {
            tech_tree.accept(&mut run);
        }
        return;
    }
    if run.phase != RunPhase::Hangar {
        if let Some((_, panel)) = [
            (KeyCode::KeyH, Panel::hangar(&run)),
            (KeyCode::KeyB, Panel::Rewards),
            (KeyCode::KeyL, Panel::Map),
            (KeyCode::KeyG, Panel::Gold),
        ].into_iter().find(|(key, _)| keys.just_pressed(*key)) {
            tech_tree.toggle_panel(panel, &run);
            return;
        }
        if let Some(panel) = tech_tree.panel {
            if keys.just_pressed(KeyCode::Escape) {
                tech_tree.close_panel(&run);
            } else if keys.just_pressed(KeyCode::Enter) {
                tech_tree.apply_panel(&mut run);
            } else if keys.just_pressed(KeyCode::KeyP) {
                tech_tree.toggle_rack(&run);
            } else if matches!(panel, Panel::Fleet(FleetMode::Rack(_)))
                && keys.any_just_pressed([KeyCode::KeyA, KeyCode::KeyD, KeyCode::ArrowLeft, KeyCode::ArrowRight])
            {
                tech_tree.cycle_store(&run, keys.any_just_pressed([KeyCode::KeyD, KeyCode::ArrowRight]));
            } else {
                tech_tree.cursor = panel.navigate(&run, tech_tree.cursor, &keys);
            }
            return;
        }
    }
    if !tech_tree.open && run.phase == RunPhase::Hangar && keys.just_pressed(KeyCode::KeyB) {
        tech_tree.toggle_book();
        return;
    }
    if let Some(i) = tech_tree.book {
        let n = crate::rewards::BOOK.len();
        if keys.just_pressed(KeyCode::Escape) {
            tech_tree.book = None;
        } else if keys.just_pressed(KeyCode::KeyQ) {
            tech_tree.book = Some(i % 12);
        } else if keys.just_pressed(KeyCode::KeyE) {
            tech_tree.book = Some((12 + i % 12).min(n - 1));
        } else {
            for (letters, offset) in [
                ([KeyCode::KeyA, KeyCode::ArrowLeft], n - 1),
                ([KeyCode::KeyD, KeyCode::ArrowRight], 1),
                ([KeyCode::KeyW, KeyCode::ArrowUp], n - 4),
                ([KeyCode::KeyS, KeyCode::ArrowDown], 4),
            ] {
                if keys.any_just_pressed(letters) {
                    tech_tree.book = Some((i + offset) % n);
                }
            }
        }
        return;
    }
    if keys.just_pressed(KeyCode::KeyT) && run.phase == RunPhase::Hangar {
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
        RunPhase::OpeningEvent | RunPhase::RandomEvent => reward_ui::navigate(&mut run, &keys),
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
            ];
            for (i, dk) in digit_keys.iter().enumerate() {
                if keys.just_pressed(*dk) && i < run.squadron.len() {
                    tech_tree.toggle_panel(Panel::hangar(&run), &run);
                    tech_tree.cursor = i;
                    return;
                }
            }
            if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
                tech_tree.request_launch(&mut run);
            }
        }
        RunPhase::PostCombatReward => {
            if run.pending_miniboss_grant.is_some() {
                if keys.just_pressed(KeyCode::Enter) {
                    run.acknowledge_miniboss_grant();
                }
            } else {
                reward_ui::navigate(&mut run, &keys);
            }
        }
        RunPhase::RepairHangar => {
            if keys.just_pressed(KeyCode::Digit1) {
                tech_tree.toggle_panel(Panel::Fleet(FleetMode::Repair), &run);
            } else if keys.just_pressed(KeyCode::Digit2) {
                tech_tree.toggle_panel(Panel::Fleet(FleetMode::Upgrade), &run);
            } else if keys.just_pressed(KeyCode::Escape) {
                run.leave_repair_hangar();
            }
        }
        RunPhase::BlackMarket => {
            let slots = [
                KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3,
                KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6,
            ];
            if let Some(slot) = slots.iter().position(|&k| keys.just_pressed(k)) {
                let split = crate::roguelike::MARKET_SLOTS;
                if slot < split {
                    reward_ui::select(&mut run, RewardChoice::ShopAircraft(slot));
                } else {
                    tech_tree.buy_reward(&mut run, slot - split);
                }
            } else if keys.just_pressed(KeyCode::Delete) {
                run.pending_reward = None;
                tech_tree.toggle_panel(Panel::Fleet(FleetMode::Remove), &run);
            } else if keys.just_pressed(KeyCode::KeyU) {
                run.pending_reward = None;
                tech_tree.toggle_panel(Panel::Fleet(FleetMode::Upgrade), &run);
            } else if run.pending_reward.is_some() {
                if keys.just_pressed(KeyCode::Escape) {
                    run.pending_reward = None;
                } else if keys.just_pressed(KeyCode::Enter) {
                    reward_ui::confirm(&mut run);
                }
            } else if keys.any_just_pressed([KeyCode::Enter, KeyCode::Escape]) {
                run.leave_black_market();
            }
        }
        RunPhase::DeathReplay | RunPhase::RunVictory | RunPhase::RunDefeat => {
            let in_replay = run.phase == RunPhase::DeathReplay;
            if in_replay && !replay.can_interrupt() {
                return;
            }
            let mode = if keys.any_just_pressed([KeyCode::KeyR, KeyCode::Enter]) {
                RestartMode::NewRun
            } else if keys.just_pressed(KeyCode::KeyF) {
                RestartMode::SameMap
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
        RunPhase::BossIntro | RunPhase::InCombat => {}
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
                            planes::display_name(&replay.killer_name, true),
                            replay.cause_zh,
                            rem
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
                            planes::display_name(&replay.killer_name, true)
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
    instruments: Res<crate::hud::instruments::Instruments>,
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
    next_stamp.book = tech_tree.book;
    next_stamp.panel = tech_tree.panel;
    next_stamp.cursor = tech_tree.cursor;
    if *stamp == next_stamp {
        return;
    }
    *stamp = next_stamp;

    for e in &roots {
        commands.entity(e).despawn();
    }
    if !run.active || matches!(run.phase, RunPhase::InCombat | RunPhase::BossIntro) {
        return;
    }

    let cjk = font.supports_cjk;

    let mut d = poster::Desk::new(&stationery, &font.source, cjk);
    d.maps = maps.is_some();
    d.panel = tech_tree.panel;
    commands
        .spawn((
            poster::at(0., 0., 100., 100.),
            GlobalZIndex(18),
            RoguelikeUiRoot,
        ))
        .with_children(|p| match run.phase {
            _ if tech_tree.panel.is_some() => tech_tree.panel.unwrap().draw(p, &run, &d, tech_tree.cursor),
            _ if tech_tree.book.is_some() => reward_ui::book(p, &d, tech_tree.book.unwrap()),
            RunPhase::Hangar => poster::ready_room(p, &run, assist.mode, &d),
            RunPhase::OpeningEvent | RunPhase::RandomEvent => poster::event(p, &run, &d),
            RunPhase::RouteMap => ops::route(p, &run, &d),
            RunPhase::Briefing => {
                ops::briefing(p, &run, &registry, &d, tech_tree.before_briefing.is_some())
            }
            RunPhase::PostCombatReward => fleet::rewards(p, &run, &registry, &d),
            RunPhase::RepairHangar => fleet::repair(p, &run, &d),
            RunPhase::BlackMarket => fleet::market(p, &run, &d),
            RunPhase::DeathReplay => fleet::replay(p, &run, &replay, &d),
            RunPhase::RunVictory | RunPhase::RunDefeat => fleet::debrief(p, &run, &d),
            RunPhase::BossIntro | RunPhase::InCombat => {}
        });
    if let Some(action) = tech_tree.confirm {
        ops::confirm_dialog(&mut commands, &run, action, &d, &instruments);
    } else if tech_tree.open && run.phase != RunPhase::DeathReplay {
        poster::tree(
            &mut commands,
            &run,
            tech_tree.tree_era,
            tech_tree.tree_preview,
            &d,
        );
    }
}
#[path = "air_art.rs"]
pub(crate) mod air_art;
#[path = "campaign_ui.rs"]
pub(crate) mod campaign;
#[path = "fleet_ui.rs"]
mod fleet;
#[path = "ops_ui.rs"]
mod ops;
#[path = "paint_ui.rs"]
pub(crate) mod paint;
#[path = "poster_ui.rs"]
pub(crate) mod poster;
#[path = "page_turn.rs"]
mod page_turn;
pub(crate) use page_turn::BattleCut;
#[path = "reward_tear.rs"]
mod reward_tear;
pub(crate) use reward_tear::page_ready;
#[path = "reward_ui.rs"]
mod reward_ui;

#[cfg(test)]
mod campaign_ui_tests {
    use super::*;

    fn market_with_reserve() -> RoguelikeRun {
        let mut run = RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 93, RunPhase::RouteMap);
        run.add_plane_to_squadron("P-36C Hawk").unwrap();
        run.select_squadron_idx(0);
        run.gold = 500;
        let first = run.map.columns[0][0];
        run.map.nodes[first].tier = RoomTier::BlackMarket;
        assert!(run.enter_map_node(first));
        run
    }

    #[test]
    fn hangar_services_only_charge_on_confirmation_and_never_remove_the_last_aircraft() {
        let mut run = market_with_reserve();
        let mut ui = OverlayState::default();
        let initial = run.active_aircraft().uid;
        ui.toggle_panel(Panel::Fleet(FleetMode::Upgrade), &run);
        ui.cursor = 1;
        ui.close_panel(&run);
        assert_eq!((run.gold, run.squadron[1].mod_tier), (500, 0));
        ui.toggle_panel(Panel::Fleet(FleetMode::Upgrade), &run);
        ui.cursor = 1;
        ui.apply_panel(&mut run);
        assert_eq!((run.gold, run.squadron[1].mod_tier), (435, 1));
        assert!(ui.panel.is_none() && run.active_aircraft().uid == initial);
        ui.toggle_panel(Panel::Fleet(FleetMode::Remove), &run);
        ui.cursor = 1;
        ui.apply_panel(&mut run);
        assert!(ui.confirm == Some(ConfirmAction::Scrap(run.squadron[1].uid)));
        assert_eq!((run.gold, run.squadron.len()), (435, 2));
        ui.accept(&mut run);
        assert!(ui.panel.is_none() && run.active_aircraft().uid == initial);
        ui.toggle_panel(Panel::Fleet(FleetMode::Remove), &run);
        ui.apply_panel(&mut run);
        assert!(ui.confirm.is_none());
        assert_eq!((run.gold, run.squadron.len()), (390, 1));
    }

    #[test]
    fn installing_shop_rewards_uses_the_chosen_aircraft_and_preserves_the_sortie() {
        use crate::rewards::{Award, Perk::*};
        let mut run = market_with_reserve();
        let mut ui = OverlayState::default();
        let initial = run.active_aircraft().uid;
        assert!(run.grant_perk(Carbon));
        for (o, perk) in run.shop.reward_offers.iter_mut().zip([Carbon, Shield, Bvvd]) {
            o.perk = perk;
        }
        ui.buy_reward(&mut run, 0);
        assert_eq!(ui.panel, Some(Panel::Fleet(FleetMode::Purchase(0))));
        assert_eq!(ui.cursor, 1);
        ui.cursor = 0;
        ui.apply_panel(&mut run);
        assert!(!run.shop.reward_offers[0].purchased && run.gold == 500);
        for slot in 0..2 {
            if slot == 1 { ui.buy_reward(&mut run, slot); }
            ui.cursor = 1;
            ui.apply_panel(&mut run);
            assert!(ui.panel.is_none() && run.shop.reward_offers[slot].purchased);
            assert!(matches!(run.inventory.history.last(), Some(Award::Perk { aircraft, .. })
                if *aircraft == run.squadron[1].uid));
        }
        ui.buy_reward(&mut run, 2);
        assert!(ui.panel.is_none() && run.inventory.pilot.is_none());
        assert_eq!(run.pending_reward, Some(RewardChoice::ShopPilot(2)));
        reward_ui::confirm(&mut run);
        assert!(ui.panel.is_none() && run.inventory.pilot == Some(Bvvd));
        assert!(run.equipped(&run.squadron[1], Shield) && run.equipped(&run.squadron[1], Carbon));
        assert!(!run.equipped(run.active_aircraft(), Shield));
        assert_eq!(run.active_aircraft().uid, initial);
        assert_eq!(run.preferred_uid, Some(initial));
    }

    #[test]
    fn pod_selection_returns_to_the_same_reward_and_preserves_charge() {
        use crate::rewards::Perk::*;
        let mut run = market_with_reserve();
        run.leave_black_market();
        assert!(run.grant_perk(Shield) && run.grant_perk(Carbon));
        run.active_aircraft_mut().loadout.pod.as_mut().unwrap().seconds = 9.;
        let mut ui = OverlayState::default();
        ui.toggle_panel(Panel::Rewards, &run);
        ui.cursor = 1;
        ui.apply_panel(&mut run);
        ui.cursor = 1;
        ui.close_panel(&run);
        assert_eq!((ui.panel, ui.cursor), (Some(Panel::Rewards), 1));
        assert!(run.equipped(run.active_aircraft(), Shield));
        ui.apply_panel(&mut run);
        ui.cursor = 1;
        ui.apply_panel(&mut run);
        assert_eq!((ui.panel, ui.cursor), (Some(Panel::Rewards), 1));
        assert_eq!(run.squadron[1].loadout.pod.unwrap().seconds, 9.);
        assert!(run.active_aircraft().loadout.pod.is_none());
    }

    #[test]
    fn free_hangar_service_requires_a_valid_target_and_never_spends_gold() {
        use crate::damage::AircraftPart;
        for service in [FleetMode::Repair, FleetMode::Upgrade] {
            let mut run = market_with_reserve();
            run.leave_black_market();
            let next = run.reachable_nodes()[0];
            run.map.nodes[next].tier = RoomTier::RepairHangar;
            let mut damage = [1.; AircraftPart::ALL.len()];
            damage[AircraftPart::Pilot.index()] = 0.4;
            run.squadron[1].part_integrity = Some(damage);
            for _ in 0..4 { run.squadron[0].upgrade_full_tier(); }
            run.gold = 0;
            assert!(run.enter_map_node(next));
            let mut ui = OverlayState::default();
            let mode = Panel::Fleet(service);
            ui.toggle_panel(mode, &run);
            assert_eq!(ui.cursor, 1);
            ui.cursor = 0;
            ui.apply_panel(&mut run);
            assert_eq!(ui.panel, Some(mode));
            ui.close_panel(&run);
            assert_eq!(run.phase, RunPhase::RepairHangar);
            ui.toggle_panel(mode, &run);
            ui.apply_panel(&mut run);
            assert!(ui.panel.is_none() && run.phase == RunPhase::RouteMap);
            assert_eq!(run.gold, 0);
            assert_eq!(run.squadron[1].is_damaged(&run.buffs), service == FleetMode::Upgrade);
            assert_eq!(run.squadron[1].mod_tier, u8::from(service == FleetMode::Upgrade));
        }
    }

    #[test]
    fn rack_transfers_survive_cancelling_the_briefing_without_copying_stores() {
        use crate::rewards::Perk::*;
        let mut run = market_with_reserve();
        assert!(run.grant_perk(Shield));
        run.active_aircraft_mut().loadout.pod.as_mut().unwrap().seconds = 4.5;
        assert!(run.grant_perk(Magic));
        run.leave_black_market();
        let next = run.reachable_nodes()[0];
        run.map.nodes[next].tier = RoomTier::Skirmish;
        run.selected_node = Some(next);
        let mut ui = OverlayState::default();
        ui.inspect_stop(&mut run);
        assert_eq!(run.phase, RunPhase::Briefing);
        ui.toggle_panel(Panel::hangar(&run), &run);
        ui.toggle_rack(&run);
        ui.choose_store(&run, Shield);
        ui.cursor = 0;
        ui.apply_panel(&mut run);
        assert_eq!(run.inventory.rack[0].perk, Magic);
        ui.cursor = 1;
        ui.apply_panel(&mut run);
        ui.close_panel(&run);
        assert_eq!((ui.panel,ui.cursor), (Some(Panel::Fleet(FleetMode::Deploy)),1));
        ui.close_panel(&run);
        ui.back_to_map(&mut run);
        assert!(run.squadron[0].loadout.pod.is_none());
        assert_eq!(run.squadron[1].loadout.pod.unwrap().seconds, 4.5);
        assert_eq!(run.inventory.rack[0].perk, Magic);
        assert_eq!(run.stores().count(), 2);
        assert_eq!(run.inventory.history.len(), 2);
    }

    #[test]
    fn restarting_after_death_requires_a_fresh_opening_choice() {
        for phase in [RunPhase::DeathReplay, RunPhase::RunDefeat] {
            for key in [KeyCode::KeyR, KeyCode::Enter, KeyCode::KeyF] {
                let mut run = RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 93, phase);
                run.pending_reward = Some(RewardChoice::Event(1));
                let mut replay = DeathReplayState::default();
                replay.stage = ReplayStage::KillerCam;
                let mut app = App::new();
                app.insert_resource(run)
                    .insert_resource(replay)
                    .init_resource::<GameMenu>()
                    .init_resource::<OverlayState>()
                    .init_resource::<PilotAssistState>()
                    .add_systems(Update, handle_ui_keyboard);
                for press in [key, KeyCode::Enter] {
                    let mut keys = ButtonInput::default();
                    keys.press(press);
                    app.insert_resource(keys);
                    app.update();
                    let run = app.world().resource::<RoguelikeRun>();
                    assert_eq!(run.phase, RunPhase::OpeningEvent);
                    assert_eq!(run.pending_reward, None);
                    assert_eq!(run.active_event.as_ref().unwrap().choices.len(), 3);
                    assert!(!run.pending_launch_encounter);
                    assert!(run.inventory.history.is_empty());
                    if key == KeyCode::KeyF {
                        assert_eq!(run.seed, 93);
                    }
                }
            }
        }
    }

    #[test]
    fn reward_cards_can_be_reselected_or_cancelled_before_confirming_once() {
        let mut run = RoguelikeRun::new_campaign(
            true, STARTER_PLANES[0].into(), 93, RunPhase::OpeningEvent,
        );
        let press = |run: &mut RoguelikeRun, key| {
            let mut keys = ButtonInput::default();
            keys.press(key);
            reward_ui::navigate(run, &keys);
        };
        for key in [KeyCode::Digit1, KeyCode::Digit1, KeyCode::Escape, KeyCode::Enter] {
            press(&mut run, key);
        }
        assert_eq!(run.phase, RunPhase::OpeningEvent);
        assert_eq!(run.pending_reward, None);
        assert!(run.inventory.history.is_empty());
        press(&mut run, KeyCode::Digit1);
        press(&mut run, KeyCode::Digit2);
        assert_eq!(run.pending_reward, Some(RewardChoice::Event(1)));
        assert!(run.inventory.history.is_empty());
        reward_ui::confirm(&mut run);
        reward_ui::confirm(&mut run);
        assert_eq!(run.phase, RunPhase::RouteMap);
        assert_eq!(run.inventory.history.len(), 1);

        run.phase = RunPhase::PostCombatReward;
        let gold = run.gold;
        press(&mut run, KeyCode::Digit4);
        assert_eq!(run.pending_reward, Some(RewardChoice::Salvage));
        assert_eq!(run.gold, gold);
        press(&mut run, KeyCode::Enter);
        reward_ui::confirm(&mut run);
        assert_eq!(run.phase, RunPhase::RouteMap);
        assert_eq!(run.gold, gold + 20);
        assert_eq!(run.pending_reward, None);
    }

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
    fn damaged_sortie_needs_explicit_confirmation_for_each_part() {
        use crate::damage::AircraftPart;
        for part in AircraftPart::ALL {
            let mut run =
                RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 93, RunPhase::RouteMap);
            let mut ui = OverlayState::default();
            ui.inspect_stop(&mut run);
            let mut parts = [1.; AircraftPart::ALL.len()];
            parts[part.index()] = 0.84;
            run.active_aircraft_mut().part_integrity = Some(parts);
            let uid = run.active_aircraft().uid;
            ui.request_launch(&mut run);
            assert!(ui.confirm == Some(ConfirmAction::LaunchDamaged(uid)));
            assert!(ui.panel.is_none() && !run.pending_launch_encounter);
            assert_eq!(run.phase, RunPhase::Briefing);
            assert_eq!(run.active_aircraft().sorties, 0);
            ui.accept(&mut run);
            ui.accept(&mut run);
            assert!(ui.confirm.is_none() && run.pending_launch_encounter);
            assert_eq!(run.phase, RunPhase::InCombat);
            assert_eq!(run.active_aircraft().sorties, 1);
            assert_eq!(run.active_aircraft().part_integrity, Some(parts));
        }
    }

    #[test]
    fn launch_only_checks_the_selected_aircraft_and_rejects_stale_confirmations() {
        let mut run =
            RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 93, RunPhase::RouteMap);
        let mut ui = OverlayState::default();
        run.add_plane_to_squadron(STARTER_PLANES[0]).unwrap();
        run.select_squadron_idx(0);
        ui.inspect_stop(&mut run);
        run.squadron[0].part_integrity = Some([0.5; 6]);
        ui.request_launch(&mut run);
        assert!(ui.confirm.is_some());
        run.select_squadron_idx(1);
        ui.accept(&mut run);
        assert_eq!(run.phase, RunPhase::Briefing);
        assert!(!run.pending_launch_encounter);
        ui.request_launch(&mut run);
        assert!(ui.confirm.is_none() && run.pending_launch_encounter);
        assert_eq!(run.phase, RunPhase::InCombat);
        assert_eq!(run.squadron[0].sorties, 0);
        assert_eq!(run.squadron[1].sorties, 1);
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
