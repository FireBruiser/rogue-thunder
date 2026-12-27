//! Persistent campaign navigation. These views never advance or regenerate a room.
use super::*;
use crate::rewards::{Award, AwardState, Kind, Perk, Store};
use crate::roguelike::{HANGAR_CAPACITY, OwnedAircraft};
use poster::{Desk, Tint, at, block, centered, left, name_size, sprite};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Panel {
    Fleet(FleetMode),
    Rewards,
    Map,
    Gold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FleetMode {
    Browse,
    Deploy,
    Rack(Option<Perk>),
    Upgrade,
    Repair,
    Remove,
    Purchase(usize),
    Transfer { perk: Perk, row: usize },
}

impl FleetMode {
    // Both the keyboard and the pointer use the same eligibility check.
    fn blocked(self, r: &RoguelikeRun, ac: &OwnedAircraft, cjk: bool) -> Option<&'static str> {
        let l = |zh, en| if cjk { zh } else { en };
        let unavailable = Some(l("不可用", "Unavailable"));
        match self {
            Self::Browse => unavailable,
            Self::Deploy => (r.phase != RunPhase::Briefing).then_some(l("不可用", "Unavailable")),
            Self::Rack(None) => unavailable,
            Self::Rack(Some(perk)) | Self::Transfer { perk, .. } => {
                (!r.can_manage_stores() || !r.has_pod(perk)).then_some(l("不可用", "Unavailable"))
            }
            Self::Repair if r.phase == RunPhase::RepairHangar => {
                if r.hangar_repaired {
                    Some(l("已修过", "Done"))
                } else {
                    (!ac.is_damaged(&r.buffs)).then_some(l("状态完好", "No damage"))
                }
            }
            Self::Repair => unavailable,
            Self::Upgrade if !ac.can_upgrade_tier() => Some(l("已满级", "Max tier")),
            Self::Upgrade if r.phase == RunPhase::RepairHangar => {
                r.hangar_upgraded.then_some(l("已改过", "Done"))
            }
            _ if r.phase != RunPhase::BlackMarket => unavailable,
            Self::Upgrade if r.gold < RoguelikeRun::shop_upgrade_cost(ac.mod_tier) => {
                Some(l("金币不足", "Low funds"))
            }
            Self::Remove if r.squadron.len() == 1 => Some(l("需保留一架飞机", "Keep one aircraft")),
            Self::Remove if !r.can_shop_remove(ac.uid) => Some(l("金币不足", "Low funds")),
            Self::Purchase(i) => {
                let Some(o) = r.shop.reward_offers.get(i) else {
                    return unavailable;
                };
                if o.purchased {
                    Some(l("已售罄", "Sold"))
                } else if !r.can_take_on(ac, o.perk) {
                    Some(l("已安装", "Fitted"))
                } else if r.gold < o.price {
                    Some(l("金币不足", "Low funds"))
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

#[derive(Component)]
pub(super) struct NavButton;
#[derive(Component)]
pub(super) struct NavIcon;

pub(super) const PAGE: usize = 6;

impl OverlayState {
    pub(super) fn toggle_panel(&mut self, panel: Panel, run: &RoguelikeRun) {
        if self.panel.is_some_and(|p| p.same_tab(panel)) {
            self.close_panel(run);
            return;
        }
        self.panel = Some(panel);
        self.cursor = if let Panel::Fleet(mode) = panel {
            let uid = reward_ui::selected(run).uid;
            let current = run.squadron.iter().position(|a| a.uid == uid).unwrap_or(0);
            let available = |a: &OwnedAircraft| mode.blocked(run, a, true).is_none();
            if mode != FleetMode::Browse && !available(&run.squadron[current]) {
                run.squadron.iter().position(available).unwrap_or(current)
            } else {
                current
            }
        } else {
            0
        };
    }

    pub(super) fn close_panel(&mut self, run: &RoguelikeRun) {
        if matches!(self.panel, Some(Panel::Fleet(FleetMode::Rack(_)))) {
            self.panel = Some(Panel::hangar(run));
        } else if let Some(Panel::Fleet(FleetMode::Transfer { row, .. })) = self.panel {
            self.panel = Some(Panel::Rewards);
            self.cursor = row;
        } else {
            self.panel = None;
        }
    }

    pub(super) fn toggle_rack(&mut self, run: &RoguelikeRun) {
        match self.panel {
            Some(Panel::Fleet(FleetMode::Rack(_))) => self.close_panel(run),
            Some(Panel::Fleet(FleetMode::Browse | FleetMode::Deploy)) => {
                let selected = run
                    .squadron
                    .get(self.cursor)
                    .and_then(|a| a.loadout.pod)
                    .or_else(|| rack_items(run).first().map(|(s, _)| *s))
                    .map(|s| s.perk);
                self.panel = Some(Panel::Fleet(FleetMode::Rack(selected)));
            }
            _ => {}
        }
    }

    pub(super) fn choose_store(&mut self, run: &RoguelikeRun, perk: Perk) {
        if matches!(self.panel, Some(Panel::Fleet(FleetMode::Rack(_)))) && run.has_pod(perk) {
            self.panel = Some(Panel::Fleet(FleetMode::Rack(Some(perk))));
        }
    }

    pub(super) fn cycle_store(&mut self, run: &RoguelikeRun, forward: bool) {
        let Some(Panel::Fleet(FleetMode::Rack(Some(perk)))) = self.panel else {
            return;
        };
        let stores = rack_items(run);
        let Some(i) = stores.iter().position(|(s, _)| s.perk == perk) else {
            return;
        };
        let step = if forward { 1 } else { stores.len() - 1 };
        self.choose_store(run, stores[(i + step) % stores.len()].0.perk);
    }

    pub(super) fn buy_reward(&mut self, run: &mut RoguelikeRun, index: usize) {
        let Some(o) = run.shop.reward_offers.get(index) else {
            return;
        };
        if run.phase != RunPhase::BlackMarket || o.purchased || run.gold < o.price {
            return;
        }
        if o.perk.entry().kind == Kind::Pilot {
            reward_ui::select(run, RewardChoice::ShopPilot(index));
        } else if run.squadron.iter().any(|ac| run.can_take_on(ac, o.perk)) {
            run.pending_reward = None;
            self.toggle_panel(Panel::Fleet(FleetMode::Purchase(index)), run);
        }
    }

    pub(super) fn apply_panel(&mut self, run: &mut RoguelikeRun) {
        let Some(panel) = self.panel else {
            return;
        };
        if let Some(perk) = panel.transferable(run, self.cursor) {
            let mode = FleetMode::Transfer {
                perk,
                row: self.cursor,
            };
            self.toggle_panel(Panel::Fleet(mode), run);
            return;
        }
        let Panel::Fleet(mode) = panel else {
            return;
        };
        let Some(ac) = run.squadron.get(self.cursor) else {
            return;
        };
        if mode.blocked(run, ac, true).is_some() {
            return;
        }
        let uid = ac.uid;
        let done = match mode {
            FleetMode::Browse | FleetMode::Rack(None) => false,
            FleetMode::Rack(Some(perk)) => {
                run.fit_pod(uid, perk);
                false
            }
            FleetMode::Deploy => {
                run.select_squadron_idx(self.cursor);
                true
            }
            FleetMode::Repair => run.hangar_repair_aircraft(uid),
            FleetMode::Upgrade if run.phase == RunPhase::RepairHangar => {
                run.hangar_upgrade_aircraft(uid)
            }
            FleetMode::Upgrade => run.shop_buy_upgrade(uid),
            FleetMode::Remove => {
                self.confirm = Some(ConfirmAction::Scrap(uid));
                false
            }
            FleetMode::Purchase(slot) => run.shop_buy_reward_for(slot, self.cursor),
            FleetMode::Transfer { perk, .. } => {
                run.fit_pod(uid, perk);
                true
            }
        };
        if done {
            self.close_panel(run);
        }
    }
}

impl Panel {
    pub(super) fn hangar(run: &RoguelikeRun) -> Self {
        Self::Fleet(if run.phase == RunPhase::Briefing {
            FleetMode::Deploy
        } else {
            FleetMode::Browse
        })
    }

    fn same_tab(self, other: Self) -> bool {
        matches!((self, other), (Self::Fleet(_), Self::Fleet(_))) || self == other
    }

    pub(super) fn navigate(
        self,
        run: &RoguelikeRun,
        i: usize,
        keys: &ButtonInput<KeyCode>,
    ) -> usize {
        let count = match self {
            Self::Fleet(_) => {
                if let Some(row) = [
                    KeyCode::Digit1,
                    KeyCode::Digit2,
                    KeyCode::Digit3,
                    KeyCode::Digit4,
                    KeyCode::Digit5,
                    KeyCode::Digit6,
                ]
                .iter()
                .position(|&key| keys.just_pressed(key))
                .filter(|&row| row < run.squadron.len())
                {
                    return row;
                }
                run.squadron.len()
            }
            Self::Rewards => run.inventory.history.len(),
            Self::Gold => run.ledger.len(),
            Self::Map => return 0,
        };
        let step = if self == Self::Gold { PAGE } else { 1 };
        let last = count.saturating_sub(1);
        let next = if keys.any_just_pressed([KeyCode::KeyW, KeyCode::ArrowUp]) {
            i.saturating_sub(step)
        } else if keys.any_just_pressed([KeyCode::KeyS, KeyCode::ArrowDown]) {
            i + step
        } else if matches!(self, Self::Fleet(_)) {
            i
        } else if keys.any_just_pressed([KeyCode::KeyA, KeyCode::ArrowLeft]) {
            i.saturating_sub(PAGE)
        } else if keys.any_just_pressed([KeyCode::KeyD, KeyCode::ArrowRight]) {
            i + PAGE
        } else {
            i
        };
        next.min(last)
    }

    pub(super) fn transferable(self, run: &RoguelikeRun, i: usize) -> Option<Perk> {
        if self != Self::Rewards || !run.can_manage_stores() {
            return None;
        }
        let index = run.inventory.history.len().checked_sub(i + 1)?;
        match run.inventory.history.get(index)? {
            Award::Perk { perk, .. }
                if perk.entry().kind == Kind::Pod
                    && run.award_state(index) == AwardState::Active =>
            {
                Some(*perk)
            }
            _ => None,
        }
    }

    pub(super) fn draw(self, p: &mut ChildSpawnerCommands, r: &RoguelikeRun, d: &Desk, i: usize) {
        let (zh, en) = match self {
            Self::Fleet(mode) => match mode {
                FleetMode::Browse => ("机库", "HANGAR"),
                FleetMode::Rack(_) => ("挂载库", "ORDNANCE"),
                FleetMode::Deploy => ("选择战机", "DEPLOY"),
                FleetMode::Remove => ("删除飞机", "REMOVE"),
                FleetMode::Repair => ("全面修复", "REPAIR"),
                FleetMode::Upgrade => ("升级飞机", "UPGRADE"),
                FleetMode::Purchase(_) => ("安装奖励", "INSTALL"),
                FleetMode::Transfer { .. } => ("装卸挂载", "LOADOUT"),
            },
            Self::Rewards => ("奖励列表", "REWARDS"),
            Self::Map => ("战役地图", "CAMPAIGN MAP"),
            Self::Gold => ("金币明细", "FINANCES"),
        };
        d.scene(p, if self == Self::Map { 3 } else { 1 }, 0.76);
        d.header(p, r, zh, en);
        d.base(p, "");
        match self {
            Self::Fleet(mode) => {
                fleet(p, r, d, i, mode);
                if mode != FleetMode::Browse {
                    return;
                }
            }
            Self::Rewards => history(p, r, d, i),
            Self::Map => ops::overview(p, r, d),
            Self::Gold => finances(p, r, d, i),
        }
        d.primary(p, UiAction::ClosePanel, d.lang("返回", "Back"), "Esc");
    }
}

pub(super) fn bar(p: &mut ChildSpawnerCommands, r: &RoguelikeRun, d: &Desk) {
    use Panel::*;
    let button = |p: &mut ChildSpawnerCommands, slot: usize, action: UiAction, text: String| {
        let active =
            matches!(action, UiAction::Panel(tab) if d.panel.is_some_and(|p| p.same_tab(tab)));
        let bg = if active { RED } else { INK };
        let x = 46. + 12.65 * slot as f32;
        let y = if r.phase == RunPhase::Hangar { 4. } else { 2. };
        p.spawn((
            Button,
            at(x, y, 12.05, 6.),
            action,
            NavButton,
            Tint(bg),
            sprite(&d.art.tab, bg),
        ))
        .with_children(|b| {
            b.spawn((at(0., 0., 100., 100.), sprite(&d.art.outline, PAPER)));
            b.spawn((
                Node {
                    display: if active { Display::Flex } else { Display::None },
                    width: vw(1.75),
                    height: vw(1.52),
                    margin: UiRect::right(vw(0.5)),
                    ..default()
                },
                NavIcon,
            ))
            .with_children(|icon| match action {
                UiAction::Panel(Fleet(_)) => {
                    icon.spawn((at(0., 19., 100., 62.), sprite(&d.art.silhouettes[0], PAPER)));
                }
                UiAction::Panel(Map) => {
                    icon.spawn((at(0., 4., 100., 92.), sprite(&d.art.map, PAPER)));
                }
                UiAction::ToggleTechTree => {
                    icon.spawn((at(0., 6., 100., 88.), sprite(&d.art.tree, PAPER)));
                }
                UiAction::Panel(Gold) => {
                    for y in [23., 43., 63., 83.] {
                        block(
                            icon,
                            Node {
                                border_radius: BorderRadius::MAX,
                                ..at(1., y, 55., 15.)
                            },
                            PAPER,
                        );
                    }
                    block(
                        icon,
                        Node {
                            border_radius: BorderRadius::MAX,
                            ..at(38., 0., 61., 71.)
                        },
                        RED,
                    );
                    block(
                        icon,
                        Node {
                            border_radius: BorderRadius::MAX,
                            ..at(43., 1., 54., 62.)
                        },
                        PAPER,
                    );
                    centered(icon, at(43., 0., 54., 62.), d.model, "G", 0.93, RED);
                }
                _ => {
                    for (x, angle) in [(19., 0.32), (59., -0.32)] {
                        icon.spawn((
                            at(x, 49., 22., 48.),
                            BackgroundColor(PAPER),
                            UiTransform::from_rotation(Rot2::radians(angle)),
                        ));
                    }
                    block(
                        icon,
                        Node {
                            border_radius: BorderRadius::MAX,
                            ..at(18., 0., 64., 74.)
                        },
                        PAPER,
                    );
                    centered(icon, at(18., 0., 64., 74.), d.bold, "★", 0.91, RED);
                }
            });
            b.spawn((
                Text::new(text),
                TextFont {
                    font: d.bold.clone(),
                    font_size: FontSize::Vw(if d.cjk { 1.32 } else { 1.12 }),
                    ..default()
                },
                TextLayout::no_wrap(),
                TextColor(PAPER),
            ));
        });
    };
    if r.phase == RunPhase::Hangar {
        button(p, 2, UiAction::Book, d.lang("奖励图鉴", "Guide").into());
        button(
            p,
            3,
            UiAction::ToggleTechTree,
            d.lang("科技树", "Tech tree").into(),
        );
        return;
    }
    let fleet = format!(
        "{} {}/{}",
        d.lang("机库", "Hangar"),
        r.squadron.len(),
        HANGAR_CAPACITY
    );
    button(p, 0, UiAction::Panel(Panel::hangar(r)), fleet);
    button(
        p,
        1,
        UiAction::Panel(Rewards),
        d.lang("奖励列表", "Rewards").into(),
    );
    button(p, 2, UiAction::Panel(Map), d.lang("地图", "Map").into());
    button(p, 3, UiAction::Panel(Gold), format!("{} G", r.gold));
}

fn pager(p: &mut ChildSpawnerCommands, d: &Desk, i: usize, n: usize) {
    if n <= PAGE {
        return;
    }
    let page = i / PAGE;
    if page > 0 {
        d.tab(
            p,
            at(38., 92., 11., 6.5),
            UiAction::PanelItem((page - 1) * PAGE),
            d.lang("上一页", "Previous"),
            "A",
            false,
        );
    }
    centered(
        p,
        at(49., 92., 8., 6.5),
        d.bold,
        format!("{} / {}", page + 1, n.div_ceil(PAGE)),
        1.35,
        PAPER,
    );
    if (page + 1) * PAGE < n {
        d.tab(
            p,
            at(57., 92., 11., 6.5),
            UiAction::PanelItem((page + 1) * PAGE),
            d.lang("下一页", "Next"),
            "D",
            false,
        );
    }
}

fn airframe_name<'a>(d: &Desk, ac: &'a OwnedAircraft) -> &'a str {
    d.plane(&ac.plane_name)
}

const PANEL_SCALE: f32 = 0.88;

fn fleet(p: &mut ChildSpawnerCommands, r: &RoguelikeRun, d: &Desk, i: usize, mode: FleetMode) {
    let l = |z, e| d.lang(z, e);
    let selected = i.min(r.squadron.len() - 1);
    let ac = &r.squadron[selected];
    poster::inset(p, PANEL_SCALE, |p| fleet_list(p, r, d, selected, mode));
    if let FleetMode::Rack(armed) = mode {
        rack(p, r, d, selected, armed);
        return;
    }
    poster::inset(p, PANEL_SCALE, |p| aircraft_details(p, r, d, ac, mode));
    if matches!(mode, FleetMode::Browse | FleetMode::Deploy) {
        d.tab(
            p,
            poster::secondary_slot(),
            UiAction::Rack,
            l("挂载库", "Ordnance"),
            "P",
            false,
        );
    }
    if mode != FleetMode::Browse {
        fleet_controls(p, r, d, ac, mode);
        return;
    }
    left(
        p,
        at(4., 91., 55., 8.5),
        d.font,
        format!(
            "{}   /   {} {}",
            l(
                "W / S   查看战机     /     金色为已完成的改装",
                "W / S   Aircraft     /     Gold bars show installed tiers"
            ),
            l("机库最高等级", "Highest rank"),
            planes::rank_label(r.max_owned_rank(), d.cjk)
        ),
        1.25,
        PAPER,
    );
}

fn fleet_list(
    p: &mut ChildSpawnerCommands,
    r: &RoguelikeRun,
    d: &Desk,
    selected: usize,
    mode: FleetMode,
) {
    let l = |z, e| d.lang(z, e);
    let current = reward_ui::selected(r).uid;
    for slot in 0..HANGAR_CAPACITY {
        let y = 16. + slot as f32 * 11.95;
        let pos = at(2.5, y, 48.5, 10.95);
        let Some(ac) = r.squadron.get(slot) else {
            block(p, pos, INK.with_alpha(0.68));
            left(
                p,
                at(4., y, 43., 10.95),
                d.bold,
                format!("0{}      /      {}", slot + 1, l("空机位", "Empty bay")),
                1.23,
                TEXT_MUTED,
            );
            continue;
        };
        let chosen = selected == slot;
        let bg = if chosen { RED } else { INK };
        p.spawn((
            Button,
            pos,
            Tint(bg),
            sprite(&d.art.tab, bg),
            UiAction::PanelItem(slot),
        ))
        .with_children(|b| {
            let name = airframe_name(d, ac);
            left(
                b,
                at(7., 5., 5., 90.),
                d.model,
                format!("0{}", slot + 1),
                1.6,
                PAPER,
            );
            left(
                b,
                at(15., 5., 54., 49.),
                d.bold,
                name,
                name_size(name, 24.5, 1.64),
                PAPER,
            );
            if let FleetMode::Rack(armed) = mode {
                let detail = ac
                    .loadout
                    .pod
                    .map(|s| store_title(s, d))
                    .unwrap_or_else(|| l("空挂点", "Empty hardpoint").to_owned());
                left(
                    b,
                    at(15., 53., 57., 42.),
                    d.font,
                    &detail,
                    name_size(&detail, 25., 1.18),
                    if ac.loadout.pod.is_some() {
                        PAPER
                    } else {
                        TEXT_SECONDARY
                    },
                );
                let tag = if chosen {
                    l("目标飞机", "Target")
                } else if armed.is_some_and(|perk| r.equipped(ac, perk)) {
                    l("已挂载", "Equipped")
                } else {
                    ""
                };
                centered(
                    b,
                    at(69., 0., 23., 100.),
                    d.bold,
                    tag,
                    1.34,
                    if chosen { PAPER } else { ACCENT_GOLD },
                );
                return;
            }
            let mark = match mode {
                FleetMode::Repair if ac.is_damaged(&r.buffs) => format!(
                    "   /   {} {}%",
                    l("飞行员", "Pilot"),
                    ac.pilot_percent(&r.buffs)
                ),
                FleetMode::Repair => l("   /   状态完好", "   /   Intact").into(),
                FleetMode::Upgrade
                    if ac.can_upgrade_tier() && r.phase == RunPhase::RepairHangar =>
                {
                    format!("   /   {} T{}", l("免费升至", "Free tier"), ac.mod_tier + 1)
                }
                FleetMode::Upgrade if ac.can_upgrade_tier() => {
                    format!("   /   {} G", RoguelikeRun::shop_upgrade_cost(ac.mod_tier))
                }
                FleetMode::Upgrade => l("   /   已满级", "   /   Max tier").into(),
                FleetMode::Purchase(slot)
                    if r.shop
                        .reward_offers
                        .get(slot)
                        .is_some_and(|o| !r.can_take_on(ac, o.perk)) =>
                {
                    l("   /   已安装", "   /   Fitted").into()
                }
                FleetMode::Transfer { perk, .. } if r.equipped(ac, perk) => {
                    l("   /   已挂载", "   /   Fitted").into()
                }
                _ if ac.uid == current => l("   /   当前", "   /   Current").into(),
                _ => String::new(),
            };
            left(
                b,
                at(15., 52., 57., 42.),
                d.font,
                format!(
                    "BR {:.1}   /   {} {}%{mark}",
                    ac.br(),
                    l("机体", "Hull"),
                    ac.hull_percent(&r.buffs)
                ),
                1.13,
                PAPER,
            );
            centered(
                b,
                at(71., 8., 20., 41.),
                d.bold,
                format!("T{}   /   4", ac.mod_tier),
                1.34,
                PAPER,
            );
            for tier in 0..4 {
                block(
                    b,
                    at(71. + tier as f32 * 5.3, 62., 4.4, 11.),
                    if tier < ac.mod_tier {
                        ACCENT_GOLD
                    } else {
                        BORDER_SUBTLE
                    },
                );
            }
        });
    }
}

fn aircraft_details(
    p: &mut ChildSpawnerCommands,
    r: &RoguelikeRun,
    d: &Desk,
    ac: &OwnedAircraft,
    mode: FleetMode,
) {
    let l = |z, e| d.lang(z, e);
    let name = airframe_name(d, ac);
    block(p, at(52.5, 16., 45., 70.8), PANEL_BG);
    if let Some(spec) = planes::find(&ac.plane_name) {
        block(p, at(54., 18., 17., 19.), PAPER);
        p.spawn((at(54., 18., 17., 19.), air_art::painting(spec.id)));
    }
    left(
        p,
        at(72.6, 18., 24., 7.5),
        d.plane_font(),
        name,
        name_size(name, 23., 2.),
        PAPER,
    );
    left(
        p,
        at(72.6, 26., 24., 5.),
        d.bold,
        ac.tier_label(d.cjk),
        1.34,
        ACCENT_GOLD,
    );
    left(
        p,
        at(72.6, 31.4, 24., 5.),
        d.font,
        format!(
            "BR {:.1}    /    {} {}    /    {} {}%",
            ac.br(),
            l("击落", "Kills"),
            ac.kills,
            l("机体", "Hull"),
            ac.hull_percent(&r.buffs)
        ),
        1.14,
        PAPER,
    );
    if mode == FleetMode::Repair {
        use crate::damage::AircraftPart;
        for (j, part) in AircraftPart::ALL.into_iter().enumerate() {
            let health = ac
                .part_integrity
                .map_or(1., |a| a[part.index()])
                .clamp(0., 1.);
            let color = if health == 1. {
                TEXT_SECONDARY
            } else {
                ACCENT_GOLD
            };
            let y = 39. + j as f32 * 7.8;
            left(p, at(54., y, 9., 5.7), d.bold, d.part(part), 1.25, color);
            block(p, at(64., y + 2.18, 23., 1.36), SHADE);
            block(p, at(64., y + 2.18, 23. * health, 1.36), color);
            centered(
                p,
                at(88., y, 8., 5.7),
                d.bold,
                format!("{:.0}%", health * 100.),
                1.31,
                color,
            );
        }
        return;
    }
    for tier in 1..=4 {
        let y = 39. + (tier - 1) as f32 * 6.4;
        let applied = ac.mod_tier >= tier;
        let next = mode == FleetMode::Upgrade && ac.mod_tier + 1 == tier;
        block(
            p,
            at(54., y, 42., 5.9),
            if next {
                RED
            } else if applied {
                SHADE
            } else {
                INK
            },
        );
        left(
            p,
            at(55., y, 7., 5.9),
            d.bold,
            format!("T{tier}"),
            1.46,
            if applied {
                ACCENT_GOLD
            } else if next {
                PAPER
            } else {
                TEXT_MUTED
            },
        );
        for (j, m) in WtMod::tier_mods(tier).iter().enumerate() {
            centered(
                p,
                at(60. + j as f32 * 11.8, y, 11.7, 5.9),
                d.bold,
                m.name(d.cjk),
                name_size(m.name(d.cjk), 11., 1.21),
                if next || ac.has_mod(*m) {
                    PAPER
                } else {
                    TEXT_MUTED
                },
            );
        }
    }
    let perk_name = |p: Perk| l(p.entry().name, p.entry().en);
    let mods = ac
        .loadout
        .mods
        .iter()
        .copied()
        .map(perk_name)
        .collect::<Vec<_>>()
        .join(" / ");
    for (j, (key, value)) in [
        (l("机体改装", "Mods"), mods),
        (
            l("挂载", "Pod"),
            ac.loadout
                .pod
                .map(|s| store_title(s, d))
                .unwrap_or_default(),
        ),
        (
            l("驾驶员", "Pilot"),
            r.inventory.pilot.map(perk_name).unwrap_or_default().into(),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 65.8 + j as f32 * 6.5;
        left(p, at(54.5, y, 8., 6.), d.bold, key, 1.19, ACCENT_GOLD);
        let value = if value.is_empty() {
            l("无", "None")
        } else {
            &value
        };
        left(
            p,
            at(63., y, 33., 6.),
            d.font,
            value,
            name_size(value, 32., 1.25).max(1.0),
            PAPER,
        );
    }
}

fn fleet_controls(
    p: &mut ChildSpawnerCommands,
    r: &RoguelikeRun,
    d: &Desk,
    ac: &OwnedAircraft,
    mode: FleetMode,
) {
    let l = |z, e| d.lang(z, e);
    let name = airframe_name(d, ac);
    let (summary, action, cost) = match mode {
        FleetMode::Browse | FleetMode::Rack(_) => return,
        FleetMode::Deploy => (
            l("设为本次出战飞机", "Select for this sortie").to_owned(),
            l("确认选机", "Select"),
            0,
        ),
        FleetMode::Repair => (
            l(
                "免费整备    /    全部部件和飞行员恢复至 100%",
                "Free service    /    Restore all parts and pilot to 100%",
            )
            .into(),
            l("确认修复", "Repair"),
            0,
        ),
        FleetMode::Remove => (
            l(
                "机体改装会一并删除，挂载退回库存",
                "Lose upgrades and mods. Pods return to storage.",
            )
            .to_owned(),
            l("删除飞机", "Remove"),
            r.shop_remove_cost(),
        ),
        FleetMode::Upgrade if ac.can_upgrade_tier() => (
            format!(
                "T{} → T{}    /    {}",
                ac.mod_tier,
                ac.mod_tier + 1,
                if r.phase == RunPhase::RepairHangar {
                    l(
                        "免费整备    /    升级三个部件",
                        "Free service    /    Three upgrades",
                    )
                } else {
                    l("一次升级三个部件", "Upgrade three parts")
                }
            ),
            l("确认升级", "Upgrade"),
            if r.phase == RunPhase::RepairHangar {
                0
            } else {
                RoguelikeRun::shop_upgrade_cost(ac.mod_tier)
            },
        ),
        FleetMode::Upgrade => (l("已完成全部改装", "Fully upgraded").to_owned(), "", 0),
        FleetMode::Purchase(slot) => {
            let o = &r.shop.reward_offers[slot];
            let e = o.perk.entry();
            let note = match e.kind {
                Kind::Airframe => l("绑定本机", "Bound to this aircraft"),
                _ if ac.loadout.pod.is_some() => l("原挂载退回库存", "Current pod goes to storage"),
                _ => l("挂载可转移", "Transferable pod"),
            };
            (
                format!("{}    /    {note}", l(e.name, e.en)),
                l("购买安装", "Install"),
                o.price,
            )
        }
        FleetMode::Transfer { perk, .. } => {
            let e = perk.entry();
            let verb = if r.equipped(ac, perk) {
                l("卸下挂载", "Unequip")
            } else {
                l("装到本机", "Equip")
            };
            let note = if r.equipped(ac, perk) {
                l("退回库存", "Return to storage")
            } else if ac.loadout.pod.is_some() {
                l("原挂载退回库存", "Current pod goes to storage")
            } else {
                l("保留剩余用量", "Keep remaining charge")
            };
            (format!("{}    /    {note}", l(e.name, e.en)), verb, 0)
        }
    };
    let deploy = mode == FleetMode::Deploy;
    let width = if deploy { 39. } else { 53. };
    let hint = format!(
        "{}     /     {name}",
        l("点击战机或 W / S 选择", "Click or W / S to select")
    );
    left(
        p,
        at(4., 91., 55., 3.8),
        d.font,
        &hint,
        name_size(&hint, width, 1.04),
        TEXT_SECONDARY,
    );
    let blocked = mode.blocked(r, ac, d.cjk);
    let summary = if cost > 0 && blocked.is_some() {
        format!("{summary}    /    {cost} G")
    } else {
        summary
    };
    left(
        p,
        at(4., 94.6, 55., 4.5),
        d.bold,
        &summary,
        name_size(&summary, width, 1.28),
        ACCENT_GOLD,
    );
    d.tab(
        p,
        if deploy {
            at(45., 92., 15., 6.5)
        } else {
            poster::secondary_slot()
        },
        UiAction::ClosePanel,
        l("返回", "Back"),
        "Esc",
        false,
    );
    if let Some(reason) = blocked {
        p.spawn((poster::primary_slot(), sprite(&d.art.tab, SHADE)));
        centered(
            p,
            poster::primary_slot(),
            d.bold,
            reason,
            1.28,
            TEXT_SECONDARY,
        );
    } else {
        let caption = if cost > 0 {
            format!("{action}   {cost} G")
        } else {
            action.to_owned()
        };
        d.primary(p, UiAction::ApplyPanel, &caption, "Enter");
    }
}

// Keep the same rows when a store changes hands so another click cannot select a different pod.
fn rack_items(r: &RoguelikeRun) -> Vec<(Store, Option<usize>)> {
    let mut stores: Vec<_> = r.stores().collect();
    stores.sort_by_key(|(s, _)| s.perk as usize);
    stores
}

fn rack(
    p: &mut ChildSpawnerCommands,
    r: &RoguelikeRun,
    d: &Desk,
    target: usize,
    selected: Option<Perk>,
) {
    let l = |z, e| d.lang(z, e);
    let stores = rack_items(r);
    let choice = stores
        .iter()
        .find(|(s, _)| Some(s.perk) == selected)
        .copied();
    let ac = &r.squadron[target];
    let plane = |i: usize| format!("{:02}  {}", i + 1, airframe_name(d, &r.squadron[i]));
    d.tab(
        p,
        poster::secondary_slot(),
        UiAction::ClosePanel,
        l("返回机库", "Hangar"),
        "Esc",
        false,
    );
    poster::inset(p, PANEL_SCALE, |p| {
        block(p, at(52.5, 16., 45., 70.8), PANEL_BG);
        left(
            p,
            at(54., 16.4, 20., 6.4),
            d.bold,
            l("可用挂载", "Available stores"),
            1.65,
            PAPER,
        );
        centered(
            p,
            at(75., 16.4, 21., 6.4),
            d.bold,
            format!(
                "{} {}     /     {} {}",
                l("库存", "Stored"),
                r.inventory.rack.len(),
                l("已装机", "Fitted"),
                stores.len() - r.inventory.rack.len()
            ),
            1.21,
            ACCENT_GOLD,
        );
        // Keep text and pointer targets above the description even with all eight pods.
        let columns = if stores.len() > 4 { 2 } else { 1 };
        let compact = columns == 2;
        let rows = stores.len().div_ceil(columns);
        let pitch = 45.4
            / if rows == 3 || rows > 4 {
                rows as f32
            } else {
                4.
            };
        let width = if compact { 21.1 } else { 43.1 };
        for (i, &(store, holder)) in stores.iter().enumerate() {
            let x = 53.45 + (i % columns) as f32 * (width + 0.9);
            let y = 23.5 + (i / columns) as f32 * pitch;
            let entry = store.perk.entry();
            let chosen = selected == Some(store.perk);
            let bg = if chosen { RED } else { SHADE };
            let location = holder
                .map(plane)
                .unwrap_or_else(|| l("库存", "In storage").into());
            let amount = store.amount_label(d.cjk);
            p.spawn((
                Button,
                at(x, y, width, pitch - 0.85),
                UiAction::ChoosePod(store.perk),
                Tint(bg),
                BackgroundColor(bg),
            ))
            .with_children(|b| {
                if compact {
                    let name = l(entry.name, entry.en);
                    let aspect = 9.38 / (pitch - 0.85);
                    b.spawn((at(2., 6., 22., 88.), d.art.perk(store.perk, aspect)));
                    left(
                        b,
                        at(28., 6., 69., 44.),
                        d.bold,
                        name,
                        name_size(name, 14., 1.33),
                        PAPER,
                    );
                    left(
                        b,
                        at(28., 51., 46., 42.),
                        d.font,
                        &location,
                        name_size(&location, 9.6, 1.07),
                        if chosen { PAPER } else { TEXT_SECONDARY },
                    );
                    centered(
                        b,
                        at(73., 51., 24., 42.),
                        d.bold,
                        &amount,
                        name_size(&amount, 4.8, 1.1),
                        if chosen { PAPER } else { ACCENT_GOLD },
                    );
                    return;
                }
                let aspect = 13.32 / (pitch - 0.85);
                b.spawn((at(1., 6., 15.3, 88.), d.art.perk(store.perk, aspect)));
                left(
                    b,
                    at(20., 5., 54., 50.),
                    d.bold,
                    l(entry.name, entry.en),
                    1.57,
                    PAPER,
                );
                left(
                    b,
                    at(20., 54., 66., 40.),
                    d.font,
                    &location,
                    name_size(&location, 27., 1.1),
                    if chosen { PAPER } else { TEXT_SECONDARY },
                );
                centered(
                    b,
                    at(74., 0., 24., 100.),
                    d.bold,
                    amount,
                    1.34,
                    if chosen { PAPER } else { ACCENT_GOLD },
                );
            });
        }
        let Some((store, _)) = choice else {
            centered(
                p,
                at(53., 40., 44., 8.),
                d.bold,
                l("暂无挂载", "No stores yet"),
                2.1,
                PAPER,
            );
            centered(
                p,
                at(53., 49., 44., 6.),
                d.font,
                l(
                    "在事件或前线商店获得挂载后即可装机",
                    "Collect pods from events or buy them at a market.",
                ),
                1.16,
                TEXT_SECONDARY,
            );
            return;
        };
        let e = store.perk.entry();
        if stores.len() <= 2 {
            let top = 24. + pitch * stores.len() as f32;
            let height = 68.5 - top;
            p.spawn((
                at(53.45, top, 43.1, height),
                d.art.perk(store.perk, 43.1 * 16. / (9. * height)),
            ));
        }
        block(p, at(54., 69.9, 42., 0.19), BORDER_SUBTLE);
        left(
            p,
            at(54., 71., 42., 13.8),
            d.font,
            l(e.details, e.english),
            1.13,
            PAPER,
        );
    });
    let Some((store, holder)) = choice else {
        return;
    };
    let e = store.perk.entry();
    let action = match holder {
        Some(i) if i == target => l("卸下挂载", "Unequip"),
        Some(_) => l("转移挂载", "Transfer"),
        None => l("安装挂载", "Install"),
    };
    let from = holder
        .map(plane)
        .unwrap_or_else(|| l("库存", "Storage").into());
    let to = if holder == Some(target) {
        l("库存", "Storage").to_owned()
    } else {
        plane(target)
    };
    let summary = format!("{}    /    {from}  →  {to}", l(e.name, e.en));
    let note = if holder != Some(target)
        && let Some(old) = ac.loadout.pod
    {
        format!(
            "{}   {}   {}",
            l("替换后", "Current pod"),
            store_title(old, d),
            l("将退回库存", "will return to storage")
        )
    } else {
        l(
            "W / S   选择飞机     /     A / D   选择挂载",
            "W / S   Choose aircraft     /     A / D   Choose store",
        )
        .into()
    };
    left(
        p,
        at(4., 91., 55., 3.8),
        d.font,
        &note,
        name_size(&note, 50., 1.08),
        TEXT_SECONDARY,
    );
    left(
        p,
        at(4., 94.6, 55., 4.5),
        d.bold,
        &summary,
        name_size(&summary, 50., 1.34),
        ACCENT_GOLD,
    );
    if r.can_manage_stores() {
        d.primary(p, UiAction::ApplyPanel, action, "Enter");
    } else {
        centered(
            p,
            poster::primary_slot(),
            d.bold,
            l("战役已结束", "Campaign ended"),
            1.4,
            TEXT_MUTED,
        );
    }
}

fn store_title(s: Store, d: &Desk) -> String {
    let name = d.lang(s.perk.entry().name, s.perk.entry().en);
    let amt = s.amount_label(d.cjk);
    if !amt.is_empty() && s.perk.is_consumable_pod() {
        format!("{name}    {amt}")
    } else {
        name.into()
    }
}
struct EntryView {
    name: String,
    detail: String,
    category: String,
    location: String,
    state: AwardState,
}

fn describe(r: &RoguelikeRun, d: &Desk, index: usize) -> EntryView {
    let l = |z, e| d.lang(z, e);
    let state = r.award_state(index);
    let aircraft = |uid| {
        r.squadron
            .iter()
            .find(|a| a.uid == uid)
            .map(|a| airframe_name(d, a))
            .unwrap_or("")
    };
    let squad = l("全中队", "Squadron");
    let (name, detail, category, active) = match &r.inventory.history[index] {
        Award::Perk {
            perk,
            aircraft: uid,
        } => {
            let e = perk.entry();
            let (kind, location) = match e.kind {
                Kind::Airframe => (l("机体改装", "Airframe"), aircraft(*uid).to_owned()),
                Kind::Pilot => (l("驾驶员", "Pilot"), l("现役", "Active").to_owned()),
                Kind::Pod => {
                    let mut location = String::new();
                    if let Some((s, holder)) = r.stores().find(|(s, _)| s.perk == *perk) {
                        location = holder
                            .map_or(l("库存", "Reserve"), |i| airframe_name(d, &r.squadron[i]))
                            .to_owned();
                        let amt = s.amount_label(d.cjk);
                        if !amt.is_empty() && s.perk.is_consumable_pod() {
                            location += &format!("    /    {amt}");
                        }
                    }
                    (l("挂载", "Pod"), location)
                }
            };
            (
                l(e.name, e.en).into(),
                l(e.details, e.english).into(),
                kind,
                location,
            )
        }
        Award::Plane { name, .. } => (
            d.plane(name).into(),
            format!(
                "{}    /    BR {:.1}",
                planes::rank_label(planes::tech_rank(name), d.cjk),
                plane_br(name)
            ),
            l("战机", "Aircraft"),
            l("已入库", "In hangar").into(),
        ),
        Award::Upgrade { name, tier, .. } => (
            format!("{}   T{tier}", d.plane(name)),
            if d.cjk {
                WtMod::tier_summary_zh(*tier)
            } else {
                WtMod::tier_summary_ascii(*tier)
            }
            .into(),
            l("王牌晋升", "Promotion"),
            l("已安装", "Installed").into(),
        ),
        Award::Event { choice, .. } => (
            d.lang(&choice.title_zh, &choice.title_ascii).into(),
            d.lang(&choice.effect_zh, &choice.effect_ascii).into(),
            l("事件", "Event"),
            l("生效中", "Active").into(),
        ),
        Award::SpecialSpoils {
            title_zh,
            title_ascii,
            detail_zh,
            detail_ascii,
        } => (
            d.lang(title_zh, title_ascii).into(),
            d.lang(detail_zh, detail_ascii).into(),
            l("战利品", "Spoils"),
            squad.into(),
        ),
    };
    let location = match state {
        AwardState::Active => active,
        AwardState::Used => l("已用完", "Used up").into(),
        AwardState::Replaced => l("已替换", "Replaced").into(),
        AwardState::Removed => l("已拆解", "Dismantled").into(),
    };
    EntryView {
        name,
        detail,
        category: category.into(),
        state,
        location,
    }
}

fn history(p: &mut ChildSpawnerCommands, r: &RoguelikeRun, d: &Desk, i: usize) {
    let l = |z, e| d.lang(z, e);
    let log = &r.inventory.history;
    if log.is_empty() {
        centered(
            p,
            at(10., 35., 80., 13.),
            d.bold,
            l("本次战役尚未获得奖励", "No rewards yet"),
            2.6,
            PAPER,
        );
        centered(
            p,
            at(10., 49., 80., 7.),
            d.font,
            l(
                "领取奖励后即可在这里查看",
                "Collected rewards will appear here.",
            ),
            1.42,
            TEXT_SECONDARY,
        );
        return;
    }
    let i = i.min(log.len() - 1);
    let n = log.len();
    poster::inset(p, PANEL_SCALE, |p| {
        let first = i / PAGE * PAGE;
        let grey = Color::srgb_u8(55, 65, 68);
        let ash = Color::srgb_u8(184, 191, 191);
        for row in first..(first + PAGE).min(n) {
            let idx = n - 1 - row;
            let item = describe(r, d, idx);
            let y = 16. + (row - first) as f32 * 11.95;
            let off = item.state != AwardState::Active;
            let selected = i == row;
            let fg = if off { ash } else { PAPER };
            let bg = if off {
                grey
            } else if selected {
                RED
            } else {
                INK
            };
            let mut button = p.spawn((
                Button,
                at(2.5, y, 54., 10.95),
                UiAction::PanelItem(row),
                BackgroundColor(bg),
            ));
            if !off {
                button.insert(Tint(bg));
            }
            button.with_children(|b| {
                if selected {
                    block(b, at(0., 0., 0.85, 100.), ACCENT_GOLD);
                }
                match &log[idx] {
                    Award::Perk { perk, .. } if !off => {
                        b.spawn((at(2., 5., 12., 90.), d.art.perk(*perk, 1.18)));
                    }
                    Award::Plane { name, .. } | Award::Upgrade { name, .. } if !off => {
                        b.spawn((at(2., 5., 12., 90.), air_art::painting(name)));
                    }
                    _ => centered(
                        b,
                        at(2., 0., 12., 100.),
                        d.model,
                        format!("{:02}", idx + 1),
                        1.97,
                        fg,
                    ),
                }
                left(
                    b,
                    at(16., 5., 60., 52.),
                    d.bold,
                    &item.name,
                    name_size(&item.name, 30.6, 1.61),
                    fg,
                );
                let line = if off {
                    item.category
                } else {
                    format!("{}    /    {}", item.category, item.location)
                };
                left(
                    b,
                    at(16., 53., 72., 40.),
                    d.font,
                    &line,
                    name_size(&line, 36., 1.16),
                    fg,
                );
                if off {
                    centered(b, at(79., 0., 20., 100.), d.bold, item.location, 1.35, ash);
                } else {
                    centered(
                        b,
                        at(82., 0., 16., 100.),
                        d.model,
                        format!("{:02}", idx + 1),
                        1.4,
                        ACCENT_GOLD,
                    );
                }
            });
        }
        let idx = n - 1 - i;
        let item = describe(r, d, idx);
        let off = item.state != AwardState::Active;
        let fg = if off { ash } else { PAPER };
        block(
            p,
            at(58., 16., 39.5, 70.7),
            if off { grey } else { PANEL_BG },
        );
        match &log[idx] {
            Award::Perk { perk, .. } => {
                p.spawn((at(58.5, 16.9, 38.5, 34.5), d.art.perk(*perk, 1.98)));
            }
            Award::Plane { name, .. } | Award::Upgrade { name, .. } => {
                block(p, at(58.5, 16.9, 38.5, 34.5), PAPER);
                p.spawn((at(58.5, 16.9, 38.5, 34.5), air_art::painting(name)));
            }
            _ => {
                p.spawn((at(58.5, 16.9, 38.5, 34.5), d.art.scene(2)));
            }
        }
        if off {
            block(p, at(58.5, 16.9, 38.5, 34.5), grey.with_alpha(0.78));
        }
        p.spawn((
            at(58.5, 45., 18., 6.4),
            sprite(&d.art.tab, if off { INK } else { RED }),
        ));
        centered(p, at(58.5, 45., 18., 6.4), d.bold, item.category, 1.35, fg);
        left(
            p,
            at(60., 52., 35.5, 7.),
            d.bold,
            &item.name,
            name_size(&item.name, 35., 2.),
            fg,
        );
        left(
            p,
            at(60., 59., 35.5, 5.8),
            d.bold,
            &item.location,
            name_size(&item.location, 35., 1.31),
            if off { ash } else { ACCENT_GOLD },
        );
        let action = Panel::Rewards.transferable(r, i);
        left(
            p,
            at(60., 65., 35.5, if action.is_some() { 11. } else { 18. }),
            d.font,
            item.detail,
            1.14,
            fg,
        );
        if action.is_some() {
            d.tab(
                p,
                at(59., 77.2, 37.5, 7.8),
                UiAction::ApplyPanel,
                l("进入机库装卸挂载", "Manage pod in hangar"),
                "Enter",
                false,
            );
        }
    });
    left(
        p,
        at(4., 91., 32., 8.5),
        d.font,
        format!(
            "{} {n} {}    /    W S   {}",
            l("已获得", "Total"),
            l("项", "items"),
            l("查看详情", "Details")
        ),
        1.26,
        PAPER,
    );
    pager(p, d, i, n);
}

fn finances(p: &mut ChildSpawnerCommands, r: &RoguelikeRun, d: &Desk, i: usize) {
    let l = |z, e| d.lang(z, e);
    let income: i64 = r.ledger.iter().map(|t| t.change.max(0)).sum();
    let cost: i64 = r.ledger.iter().map(|t| (-t.change).max(0)).sum();
    poster::inset(p, PANEL_SCALE, |p| {
        block(p, at(2.5, 16., 29., 70.7), PANEL_BG);
        for (j, (name, value)) in [
            (l("可用金币", "Balance"), r.gold as i64),
            (l("累计收入", "Income"), income),
            (l("累计支出", "Expenses"), cost),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 18. + j as f32 * 22.;
            left(p, at(5., y, 24., 7.), d.bold, name, 1.42, PAPER);
            left(
                p,
                at(5., y + 6., 24., 13.),
                d.bold,
                format!("{value} G"),
                3.14,
                if j == 0 { ACCENT_GOLD } else { PAPER },
            );
            if j < 2 {
                block(p, at(5., y + 20., 24., 0.22), BORDER_SUBTLE);
            }
        }
        block(p, at(33., 16., 64.5, 70.7), PANEL_BG);
        for (x, name) in [
            (36., l("收支项目", "Transaction")),
            (66., l("变动", "Change")),
            (83., l("余额", "Balance")),
        ] {
            left(p, at(x, 17., 14., 7.), d.bold, name, 1.32, ACCENT_GOLD);
        }
        let first = i / PAGE * PAGE;
        for (j, t) in r.ledger.iter().rev().skip(first).take(PAGE).enumerate() {
            let y = 25. + j as f32 * 10.;
            block(p, at(35., y, 60., 0.2), BORDER_SUBTLE);
            left(
                p,
                at(36., y, 28., 10.),
                d.bold,
                t.reason[usize::from(!d.cjk)],
                1.46,
                PAPER,
            );
            left(
                p,
                at(66., y, 15., 10.),
                d.bold,
                format!("{:+} G", t.change),
                1.53,
                if t.change > 0 {
                    ACCENT_GREEN
                } else {
                    ACCENT_RED
                },
            );
            left(
                p,
                at(83., y, 13., 10.),
                d.bold,
                format!("{} G", t.balance),
                1.49,
                PAPER,
            );
        }
    });
    left(
        p,
        at(4., 91., 32., 8.5),
        d.font,
        l("本局收支，最新记录在前", "This run, most recent first"),
        1.2,
        PAPER,
    );
    pager(p, d, i, r.ledger.len());
}
