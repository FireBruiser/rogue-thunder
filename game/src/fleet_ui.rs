//! Illustrated offers and squadron management. All prices and capabilities come from the run.
use super::*;
use crate::roguelike::MARKET_SLOTS;
use air_art::painting;
use poster::{Desk, at, block, centered, left, name_size, sprite};

fn card(
    p: &mut ChildSpawnerCommands,
    n: Node,
    action: Option<UiAction>,
    selected: bool,
    draw: impl FnOnce(&mut ChildSpawnerCommands, Color),
) {
    let (bg, fg) = if selected {
        (RED, PAPER)
    } else if action.is_some() {
        (PAPER, INK)
    } else {
        (SHADE, TEXT_SECONDARY)
    };
    let mut entity = p.spawn((n, BackgroundColor(bg)));
    if let Some(a) = action {
        entity.insert((Button, a, poster::Tint(bg)));
    }
    entity.with_children(|b| draw(b, fg));
}

pub(super) fn rewards(
    p: &mut ChildSpawnerCommands,
    r: &RoguelikeRun,
    registry: &AircraftRegistry,
    d: &Desk,
) {
    let l = |z, e| d.lang(z, e);
    d.scene(p, 2, 0.33);
    if r.inventory.pilot == Some(crate::rewards::Perk::Bvvd) {
        let msg = l("BVVD   /   战后金币 ×5", "BVVD   /   REWARD ×5");
        p.spawn((at(54., 15., 43., 7.), sprite(&d.art.tab, INK)));
        centered(p, at(54., 15., 43., 7.), d.bold, msg, 1.43, ACCENT_GOLD);
    }
    if let Some(g) = &r.pending_miniboss_grant {
        d.veil(p, 63.);
        d.header(p, r, "战机晋升", "PROMOTION");
        poster::inset(p, 0.85, |p| {
            left(
                p,
                at(4., 19., 42., 6.),
                d.bold,
                format!(
                    "{}    /    +{} G",
                    l("击败王牌", "ACE DOWN"),
                    r.last_gold_earned
                ),
                1.58,
                ACCENT_GOLD,
            );
            left(
                p,
                at(4., 27., 42., 10.),
                d.plane_font(),
                d.plane(g.granted_plane),
                name_size(d.plane(g.granted_plane), 41., 3.35),
                PAPER,
            );
            left(
                p,
                at(4., 38., 42., 6.),
                d.bold,
                format!(
                    "{}     /     {}     /     BR {:.1}",
                    l(g.line_name_zh, g.line_name_ascii),
                    planes::rank_label(g.granted_rank, d.cjk),
                    plane_br(g.granted_plane)
                ),
                1.42,
                PAPER,
            );
            let note = if g.salvage_gold > 0 {
                format!(
                    "{}   +{} G",
                    l("战机已满改，回收备件", "Max tier. Salvage"),
                    g.salvage_gold
                )
            } else if let Some(t) = g.fallback_upgraded_tier {
                let reason = if r.hangar_full() {
                    l("机库已满，当前战机免费升至", "Hangar full. Free upgrade to")
                } else {
                    l("已达本线顶级，免费改装至", "Top of line. Free upgrade to")
                };
                format!("{reason}    T{t}")
            } else {
                format!(
                    "{}    /    {}",
                    d.plane(&g.from_plane),
                    l("原机保留，新机已入库", "Retained. New aircraft added.")
                )
            };
            left(p, at(4., 45., 42., 5.), d.font, note, 1.25, PAPER);
            if let Some(rank) = g.newly_unlocked_rank {
                left(
                    p,
                    at(4., 51., 40., 5.),
                    d.bold,
                    format!(
                        "{}   {}",
                        l("已解锁", "Unlocked"),
                        planes::rank_label(rank, d.cjk)
                    ),
                    1.4,
                    ACCENT_GOLD,
                );
            }
            block(p, at(4., 59., 38., 0.25), BORDER_SUBTLE);
            if let Some(spec) = registry.get(g.granted_plane) {
                let bars = stat_bars_for_spec(spec);
                let guns = spec
                    .guns
                    .iter()
                    .map(|g| format!("{}x {}", g.muzzles.len(), g.name))
                    .collect::<Vec<_>>()
                    .join("  +  ");
                let roll = if d.cjk {
                    bars[3].1.clone()
                } else {
                    bars[3].1.replace("锁舵", "Roll limit")
                };
                left(
                    p,
                    at(4., 60., 40., 21.),
                    d.font,
                    format!(
                        "{}     /     {}\n{}     /     {}\n{}",
                        bars[0].1, bars[1].1, bars[2].1, roll, guns
                    ),
                    1.25,
                    PAPER,
                );
            }
            p.spawn((at(46., 24., 51., 51.), BackgroundColor(PAPER), reward_tear::Print::Promotion));
            p.spawn((at(46.45, 24.8, 50.1, 49.4), painting(g.granted_plane)));
        });
        d.base(p, l("王牌战奖励已发放", "Promotion applied"));
        d.primary(
            p,
            UiAction::AckMiniBossGrant,
            l("返回航线", "Return"),
            "Enter",
        );
        return;
    }
    d.veil(p, 50.);
    d.header(p, r, "战后补给", "REWARDS");
    let title = if r.last_gold_earned > 0 {
        format!(
            "{}     +{} G",
            l("任务完成", "Mission complete"),
            r.last_gold_earned
        )
    } else {
        l("选择战机", "Choose aircraft").into()
    };
    left(p, at(10.4, 16.5, 65., 6.), d.bold, title, 1.55, PAPER);
    let full = r.hangar_full();
    let count = r.reward_choices.len();
    for (i, o) in r.reward_choices.iter().enumerate() {
        let x = 50. + (i as f32 - count as f32 / 2.) * 27. + 0.9;
        let selected = !full && r.pending_reward == Some(RewardChoice::Aircraft(i));
        card(
            p,
            at(x, if selected { 24.6 } else { 26. }, 25.2, 38.5),
            (!full).then_some(UiAction::SelectReward(RewardChoice::Aircraft(i))),
            selected,
            |b, fg| {
                b.spawn((at(1.55, 1.95, 96.9, 62.), painting(o.plane_name)));
                if selected { reward_ui::badge(b, d); }
                if full {
                    block(b, at(1.55, 1.95, 96.9, 62.), INK.with_alpha(0.40));
                    b.spawn((at(21., 25., 58., 15.), sprite(&d.art.tab, INK)));
                    centered(
                        b,
                        at(21., 25., 58., 15.),
                        d.bold,
                        l("机库已满", "Hangar full"),
                        1.48,
                        ACCENT_GOLD,
                    );
                }
                let kind = match o.origin {
                    DropOrigin::SameLineNext => l("同线晋升", "Successor"),
                    DropOrigin::ParallelLine => l("平行机型", "Alternate"),
                };
                left(
                    b,
                    at(5., 65., 91., 9.),
                    d.font,
                    format!(
                        "0{}    {kind} {:02}   /   {}   /   BR {:.1}",
                        i + 1,
                        o.line_idx + 1,
                        planes::rank_label(o.tech_rank, d.cjk),
                        o.br
                    ),
                    1.03,
                    fg,
                );
                let name = d.plane(o.plane_name);
                left(
                    b,
                    at(5., 74., 93., 14.),
                    d.plane_font(),
                    name,
                    name_size(name, 22.6, 1.75),
                    fg,
                );
                if let Some(s) = registry.get(o.plane_name) {
                    let (climb, dash, _) = crate::roguelike::aircraft_climb_and_dash(s);
                    left(
                        b,
                        at(5., 88., 92., 9.),
                        d.font,
                        format!(
                            "{}  {:.1} m/s      {}  {:.0} km/h",
                            l("爬升", "Climb"),
                            climb,
                            l("冲刺", "Dash"),
                            dash * 3.6
                        ),
                        1.02,
                        fg,
                    );
                }
            },
        );
    }
    let salvage = r.pending_reward == Some(RewardChoice::Salvage);
    let parts = l("回收备件   +20 G", "Salvage  +20 G");
    d.tab(p, at(39., 70., 22., 8.2),
        UiAction::SelectReward(RewardChoice::Salvage), parts, "4", salvage);

    let selected = match r.pending_reward {
        Some(RewardChoice::Aircraft(i)) => r.reward_choices.get(i)
            .map(|o| (d.plane(o.plane_name), l("确认收编", "Claim aircraft"))),
        Some(RewardChoice::Salvage) => Some((parts, l("确认回收", "Salvage"))),
        _ => None,
    };
    let hint = match r.pending_reward {
        Some(RewardChoice::Salvage) => l("放弃其他奖励，获得 20 G", "Take 20 G instead of the other rewards"),
        Some(RewardChoice::Aircraft(_)) => l("新机加入机库，保留原有战机", "Add the aircraft to the hangar and keep your current aircraft"),
        _ if full => l("机库已满，可选择回收备件换取金币", "Hangar full. Salvage parts for gold, then confirm"),
        _ => l("点击选项或按 A / D 选择，再在右下角确认", "Click or press A / D to select, then confirm"),
    };
    reward_ui::footer(p, d, selected, hint);
}

pub(super) fn repair(p: &mut ChildSpawnerCommands, r: &RoguelikeRun, d: &Desk) {
    let l = |z, e| d.lang(z, e);
    d.scene(p, 1, 0.16);
    d.veil(p, 68.);
    d.header(p, r, "维修机库", "SERVICE");
    let badge_text = if r.has_quartermaster() {
        l("老地勤特权 · 修+改双享", "CREW CHIEF · REPAIR + UPGRADE")
    } else {
        l("免费整备  × 1", "1 FREE SERVICE")
    };
    p.spawn((at(6.5, 19., if r.has_quartermaster() { 24. } else { 15. }, 5.7), sprite(&d.art.brush, RED)));
    centered(p, at(6.5, 19., if r.has_quartermaster() { 24. } else { 15. }, 5.7), d.bold, badge_text, 1.24, PAPER);
    left(p, at(8., 25.7, 47., 8.4), d.bold, l("选择整备项目", "Choose a service"), 2.73, PAPER);
    let sub = if !r.status_banner.is_empty() {
        r.status_banner.as_str()
    } else if r.has_quartermaster() {
        l("老地勤总管在岗：可免费全面修复一次，再免费整级升级一次！", "Crew Chief active: claim BOTH 1 free repair AND 1 free tier upgrade!")
    } else {
        l("选择一项服务，再进入机库选择飞机。", "Choose one option, then select an aircraft in the hangar.")
    };
    left(p, at(8., 34., 45., 6.5), d.font, sub, 1.21, PAPER);
    let damaged = if r.hangar_repaired { 0 } else { r.squadron.iter().filter(|a| a.is_damaged(&r.buffs)).count() };
    let upgrades = if r.hangar_upgraded { 0 } else { r.squadron.iter().filter(|a| a.can_upgrade_tier()).count() };
    for (y, mode, key, caption, description, count, empty) in [
        (44., FleetMode::Repair, "1", l("全面修复", "Full repair"),
            l("修复全部部件，恢复飞行员状态", "Restore all aircraft parts and pilot health"),
            damaged, if r.hangar_repaired { l("本次已修", "Done") } else { l("全部完好", "No damage") }),
        (62., FleetMode::Upgrade, "2", l("升级飞机", "Upgrade aircraft"),
            l("提升一级，同步安装三个部件", "Install all three upgrades in the next tier"),
            upgrades, if r.hangar_upgraded { l("本次已改", "Done") } else { l("全部满级", "Max tier") }),
    ] {
        let bg = INK;
        p.spawn((Button, at(6.4, y, 38., 15.5), UiAction::Panel(Panel::Fleet(mode)),
            poster::Tint(bg), sprite(&d.art.tab, bg))).with_children(|b| {
            b.spawn((at(0., 0., 100., 100.), sprite(&d.art.outline, PAPER)));
            b.spawn(at(7.8, 18., 11., 33.)).with_children(|k| poster::key(k, d.bold, key, PAPER));
            left(b, at(21., 9., 49., 48.), d.bold, caption, if d.cjk { 1.86 } else { 1.53 }, PAPER);
            let status = if count == 0 { empty.into() } else {
                format!("{} {}", count, l("架可选", "eligible"))
            };
            centered(b, at(67., 12., 24., 43.), d.bold, status, 1.18, ACCENT_GOLD);
            block(b, at(11., 56., 77., 0.78), BORDER_SUBTLE);
            left(b, at(11., 60., 78., 31.), d.font, description, 1.15, PAPER);
        });
    }
    d.base(p, l("确认后消耗本次免费机会并返回航线", "Confirming uses this free service and returns to the route"));
    d.primary(p, UiAction::RepairLeave, l("直接离开", "Leave hangar"), "Esc");
}

// Aircraft and perk cards use the same price and availability treatment.
struct OfferCard<'a> {
    key: usize,
    price: u32,
    action: UiAction,
    selected: bool,
    unavailable: Option<&'a str>,
    name: &'a str,
    category: String,
    detail: String,
}

fn offer_card(p: &mut ChildSpawnerCommands, d: &Desk, offer: OfferCard, art: impl Bundle) {
    let index = offer.key - 1;
    let x = 2.5 + (index % MARKET_SLOTS) as f32 * 32.;
    let y = if index < MARKET_SLOTS { 20.8 } else { 49.8 };
    let enabled = offer.unavailable.is_none();
    card(
        p,
        at(x, y, 31., 20.8),
        enabled.then_some(offer.action),
        offer.selected,
        |b, fg| {
            if index < MARKET_SLOTS {
                // Transparent aircraft thumbnails sit on the same drafting grid.
                block(b, at(1.3, 3.3, 40.8, 93.4), Color::srgb_u8(233, 209, 166));
                let rule = INK.with_alpha(0.10);
                for i in 1..6 {
                    block(b, at(1.3 + i as f32 * 6.8, 3.3, 0.24, 93.4), rule);
                }
                for i in 1..5 {
                    block(b, at(1.3, 3.3 + i as f32 * 18.68, 40.8, 0.64), rule);
                }
            }
            b.spawn((at(1.3, 3.3, 40.8, 93.4), art));
            if !enabled {
                block(b, at(1.3, 3.3, 40.8, 93.4), INK.with_alpha(0.38));
            }
            let accent = if enabled && !offer.selected { RED } else { ACCENT_GOLD };
            left(
                b,
                at(45., 3., 53., 17.),
                d.bold,
                offer.category,
                1.04,
                accent,
            );
            left(
                b,
                at(45., 19., 53., 25.),
                d.bold,
                offer.name,
                name_size(offer.name, 15.7, 1.74),
                fg,
            );
            let detail_size = name_size(&offer.detail, 16., 1.10).max(1.0);
            left(b, at(45., 43., 53., 25.), d.font, offer.detail, detail_size, fg);

            b.spawn((
                at(43., 70., 56., 26.),
                sprite(&d.art.tab, if enabled { INK } else { PANEL_BG }),
            ));
            if let Some(reason) = offer.unavailable {
                centered(b, at(45., 70., 29., 26.), d.bold, reason, 1.1, PAPER);
            } else {
                centered(
                    b,
                    at(45., 70., 29., 26.),
                    d.bold,
                    format!("[{}]  {}", offer.key, if offer.selected { d.lang("已选", "Selected") } else { d.lang("选择", "Select") }),
                    1.24,
                    PAPER,
                );
            }
            centered(
                b,
                at(73., 70., 23., 26.),
                d.bold,
                format!("{} G", offer.price),
                1.48,
                if enabled { ACCENT_GOLD } else { TEXT_MUTED },
            );
        },
    );
}

fn market_summary(perk: crate::rewards::Perk, cjk: bool) -> &'static str {
    use crate::rewards::Perk::*;
    if cjk {
        return match perk {
            Booster => "+2000 kgf 推力，持续 60 秒",
            Magic => "前方 10° 自动追踪",
            Engineer => "减油门维修，弹药无限",
            Bvvd => "战后金币 ×5，苏系击落播报",
            Proximity => "主炮 14m 近炸引信擦边即爆",
            Stalinium => "结构+50%，不断翼，免死1次",
            Cryo => "射速+45%，备弹+50%，不过热",
            Alloy => "战后自愈 45% · 战损衰减减半",
            Turret => "后方 60°/750m 自动双联尾炮",
            Rockets => "8 枚近炸高爆火箭齐射，共 3 轮",
            Chaff => "850m 致盲 5 秒，共 5 次",
            NanoRepair => "灭火并回血 60%，共 2 次",
            RedBaron => "座机 BR 越落后，出力火力越强",
            Quartermaster => "战后全队修30% · 维修升级双享",
            RedComet => "35% 闪避敌弹 · 2 次自动改出",
            MartinBaker => "坠机弹射空中换乘备用机续战",
            _ => perk.entry().summary,
        };
    }
    match perk {
        Alpha => "Y toggles the AoA limit",
        Carbon => "Airframe mass -50%",
        Tunnel => "Wing lift +30%",
        Fuel => "Engine power +50%",
        Booster => "+2000 kgf for 60 seconds",
        Shield => "30 s of invulnerability",
        Missile => "One AIM-9M missile",
        Magic => "Auto-aim in a 10° cone",
        Star => "Pilot armor, 10 s time stop",
        Engineer => "Repair and endless ammo",
        Bvvd => "Combat rewards ×5",
        Mavrick => "Immune to G forces",
        Proximity => "14 m proximity fuse shells",
        Stalinium => "+50% HP, no wing rip, 1 fatal save",
        Cryo => "+45% RoF, +50% ammo, zero overheat",
        Alloy => "+45% post-combat heal, half dmg penalty",
        Turret => "Auto rear twin-.50 turret (750 m)",
        Rockets => "8x proximity HE rockets (3 salvos)",
        Chaff => "Blinds nearby foes 5 s (5 uses)",
        NanoRepair => "Extinguish + 60% heal (2 uses)",
        RedBaron => "Huge power & dmg boost in low-BR planes",
        Quartermaster => "+30% post-win hangar heal & dual service",
        RedComet => "35% bullet dodge, 2 saves, endless WEP",
        MartinBaker => "Eject & hot-swap mid-air to reserve plane",
    }
}

pub(super) fn market(p: &mut ChildSpawnerCommands, r: &RoguelikeRun, d: &Desk) {
    use crate::rewards::Kind;
    let l = |z, e| d.lang(z, e);
    let ac = r.active_aircraft();
    let current = d.plane(&ac.plane_name);
    d.scene(p, 1, 0.73);
    d.header(p, r, "前线商店", "BLACK MARKET");

    poster::inset(p, 0.88, |p| {
        let aircraft_note = if r.hangar_full() {
            l(
                "机库已满，可通过下方「删除飞机」腾出位置",
                "Hangar full. Use Remove aircraft below to free a bay.",
            )
            .into()
        } else {
            format!(
                "{}    /    {}   {}    /    {}   {current}   BR {:.1}",
                l(planes::nation_short_zh(r.nation), r.nation),
                l("已解锁至", "Unlocked through"),
                planes::rank_label(r.unlocked_tech_rank, d.cjk),
                l("当前战机", "Current"),
                ac.br()
            )
        };
        let reward_note = l(
            "机体改装和挂载在机库选机安装    /    驾驶员随队换机",
            "Choose an aircraft in the hangar for mods and pods    /    Pilots follow the squadron",
        ).to_owned();
        for (y, title, note) in [
            (14.3, l("战机", "AIRCRAFT"), aircraft_note),
            (43.3, l("随机奖励", "PERKS"), reward_note),
        ] {
            p.spawn((
                at(1.7, y, 86., 5.7),
                sprite(&d.art.veil, INK.with_alpha(0.78)),
            ));
            p.spawn((at(1.7, y, 12., 5.7), sprite(&d.art.brush, RED)));
            centered(p, at(1.7, y, 12., 5.7), d.bold, title, 1.72, PAPER);
            left(p, at(14.2, y, 82., 5.7), d.bold, note, 1.16, PAPER);
        }
        for (i, o) in r.shop.plane_offers.iter().enumerate() {
            let unavailable = if o.purchased {
                Some(l("已售罄", "Sold"))
            } else if r.hangar_full() {
                Some(l("机库已满", "Full"))
            } else if r.gold < o.price {
                Some(l("余额不足", "Low funds"))
            } else {
                None
            };
            offer_card(
                p,
                d,
                OfferCard {
                    key: i + 1,
                    price: o.price,
                    action: UiAction::SelectReward(RewardChoice::ShopAircraft(i)),
                    selected: r.pending_reward == Some(RewardChoice::ShopAircraft(i)),
                    unavailable,
                    name: d.plane(o.plane_name),
                    category: format!(
                        "{}    /    BR {:.1}",
                        planes::rank_label(planes::tech_rank(o.plane_name), d.cjk),
                        o.br
                    ),
                    detail: format!(
                        "{}   {:+.1}",
                        l("对比当前战机  BR", "vs. selected BR"),
                        o.br - ac.br()
                    ),
                },
                painting(o.plane_name),
            );
        }
        for (i, o) in r.shop.reward_offers.iter().enumerate() {
            let e = o.perk.entry();
            let unavailable = if o.purchased {
                Some(l("已售罄", "Sold"))
            } else if !r.squadron.iter().any(|a| r.can_take_on(a, o.perk)) {
                Some(match e.kind {
                    Kind::Pilot if r.inventory.hired => l("已招募", "Hired"),
                    Kind::Airframe => l("已安装", "Fitted"),
                    _ => l("已拥有", "Owned"),
                })
            } else if r.gold < o.price {
                Some(l("余额不足", "Low funds"))
            } else {
                None
            };
            let kind = match e.kind {
                Kind::Airframe => l("机体改装", "Airframe"),
                Kind::Pod => l("挂载", "Pod"),
                Kind::Pilot if r.inventory.pilot.is_some() => {
                    l("驾驶员  /  替换现役", "Pilot  /  Replace")
                }
                Kind::Pilot => l("驾驶员", "Pilot"),
            };
            offer_card(
                p,
                d,
                OfferCard {
                    key: i + MARKET_SLOTS + 1,
                    price: o.price,
                    action: UiAction::ShopBuyReward(i),
                    selected: r.pending_reward == Some(RewardChoice::ShopPilot(i)),
                    unavailable,
                    name: l(e.name, e.en),
                    category: kind.into(),
                    detail: market_summary(o.perk, d.cjk).into(),
                },
                (d.art.perk(o.perk, 1.16), reward_tear::Print::Shop(i)),
            );
        }

        block(p, at(2.5, 73., 95., 13.7), PANEL_BG);
        block(p, at(2.5, 73., 0.36, 13.7), ACCENT_GOLD);
        left(p, at(4., 74., 19., 6.5), d.bold, l("机库服务", "Hangar services"), 1.78, ACCENT_GOLD);
        left(p, at(4., 80.4, 19., 5.), d.font, l("选择服务后进入机库选机", "Choose a service, then a plane"), 1.1, PAPER);
        let upgrade = r.squadron.iter().filter(|a| a.can_upgrade_tier())
            .map(|a| RoguelikeRun::shop_upgrade_cost(a.mod_tier)).min()
            .map(|price| if d.cjk { format!("{price} G 起") } else { format!("From {price} G") })
            .unwrap_or_else(|| l("已全满级", "Max tier").to_owned());
        for (x, mode, title, price, key) in [
            (35.5, FleetMode::Remove, l("删除飞机", "Remove aircraft"), format!("{} G", r.shop_remove_cost()), "Del"),
            (66.5, FleetMode::Upgrade, l("升级飞机", "Upgrade aircraft"), upgrade, "U"),
        ] {
            p.spawn((
                Button, at(x, 75.65, 29., 8.4), UiAction::Panel(Panel::Fleet(mode)),
                poster::Tint(INK), sprite(&d.art.tab, INK),
            )).with_children(|b| {
                b.spawn((at(0., 0., 100., 100.), sprite(&d.art.outline, PAPER)));
                centered(b, at(6., 0., 46., 100.), d.bold, title, if d.cjk { 1.59 } else { 1.26 }, PAPER);
                block(b, at(52., 25., 0.24, 50.), BORDER_SUBTLE);
                centered(b, at(52., 0., 25., 100.), d.bold, price, 1.3, ACCENT_GOLD);
                b.spawn(at(75., 0., 15., 100.)).with_children(|k| poster::key(k, d.bold, key, PAPER));
            });
        }

    });
    let purchase = match r.pending_reward {
        Some(RewardChoice::ShopAircraft(i)) => r.shop.plane_offers.get(i)
            .map(|o| (d.plane(o.plane_name), o.price, l("购买后加入机库", "Add this aircraft to the hangar"))),
        Some(RewardChoice::ShopPilot(i)) => r.shop.reward_offers.get(i).map(|o| {
            let e = o.perk.entry();
            let notice = if r.inventory.pilot.is_some() { l("将替换现役驾驶员", "Replaces the current pilot") }
                else { l("招募为中队驾驶员", "Recruit as squadron pilot") };
            (l(e.name, e.en), o.price, notice)
        }),
        _ => None,
    };
    if let Some((name, price, notice)) = purchase {
        let action = format!("{}   {price} G", l("确认购买", "Buy"));
        reward_ui::footer(p, d, Some((name, &action)), notice);
        return;
    }
    let info = if d.cjk && !r.status_banner.is_empty() {
        r.status_banner.as_str()
    } else {
        l(
            "点击商品或按 1 – 6 选择    /    确认后才扣款",
            "Select an item with a click or 1–6    /    Confirm to pay",
        )
    };
    d.base(p, info);
    d.primary(
        p,
        UiAction::ShopLeave,
        l("返回航线", "Leave market"),
        "Enter",
    );
}

fn restart_buttons(p: &mut ChildSpawnerCommands, d: &Desk, replay: bool) {
    d.base(p, "");
    d.tab(
        p,
        at(4., 92., 12., 6.5),
        UiAction::Restart(RestartMode::Hangar),
        d.lang("机库", "Hangar"),
        "Esc",
        false,
    );
    if replay {
        d.tab(
            p,
            at(17., 92., 17.5, 6.5),
            UiAction::ReplayNextAngle,
            d.lang("重看换机位", "New angle"),
            "Space",
            false,
        );
    }
    d.tab(
        p,
        poster::secondary_slot(),
        UiAction::Restart(RestartMode::SameMap),
        d.lang("同图重试", "Retry"),
        "F",
        false,
    );
    d.primary(
        p,
        UiAction::Restart(RestartMode::NewRun),
        d.lang("新战役", "New run"),
        "R / Enter",
    );
}
pub(super) fn replay(p: &mut ChildSpawnerCommands, run: &RoguelikeRun, state: &DeathReplayState, d: &Desk) {
    d.header(p, run, "战斗回放", "COMBAT FILM");
    p.spawn((at(0., 13.8, 100., 6.5), BackgroundColor(PANEL_BG))).with_children(|b| {
        b.spawn((
            Text::new("..."),
            LiveReplayStatusText,
            TextFont {
                font: d.font.clone(),
                font_size: FontSize::Vw(1.27),
                ..default()
            },
            TextColor(PAPER),
        ));
    });
    p.spawn((at(0., 13.2, 100., 0.6), BackgroundColor(SHADE)))
        .with_children(|b| {
            b.spawn((
                at(0., 0., 0., 100.),
                LiveReplayBarFill,
                BackgroundColor(RED),
            ));
        });
    if state.can_interrupt() {
        restart_buttons(p, d, true);
    }
}
pub(super) fn debrief(p: &mut ChildSpawnerCommands, r: &RoguelikeRun, d: &Desk) {
    let win = r.phase == RunPhase::RunVictory;
    if win {
        d.art.hangar(
            p,
            STARTER_PLANES
                .iter()
                .position(|n| crate::roguelike::plane_nation(n) == r.nation)
                .unwrap_or(0),
        );
    } else {
        d.scene(p, 3, 0.11);
    }
    d.veil(p, 50.);
    d.header(p, r, "欧洲战役", "DEBRIEF");
    poster::inset(p, 0.86, |p| {
        left(
            p,
            at(3., 16., 41., 12.),
            d.bold,
            if win {
                d.lang("战役胜利", "VICTORY")
            } else {
                d.lang("行动中止", "DEFEAT")
            },
            4.4,
            PAPER,
        );
        let cause = if win {
            d.lang("攻克柏林    /    VICTORY", "Berlin secured")
        } else {
            &r.defeat_cause
        };
        left(p, at(3., 29., 38., 7.), d.font, cause, 1.31, ACCENT_GOLD);
        let time = r.campaign_elapsed_secs as u32;
        for (i, (key, val)) in [
            (d.lang("击落敌机", "Kills"), r.kills.to_string()),
            (d.lang("完成空战", "Battles"), r.rooms_cleared.to_string()),
            (d.lang("探索事件", "Events"), r.events_visited.to_string()),
            (
                d.lang("战役用时", "Time"),
                format!("{:02}:{:02}", time / 60, time % 60),
            ),
            (d.lang("剩余军费", "Funds"), format!("{} G", r.gold)),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 39. + i as f32 * 8.6;
            if i == 0 {
                p.spawn((at(0.5, y, 32., 8.6), sprite(&d.art.brush, RED)));
            }
            block(p, at(4., y + 8.5, 24., 0.12), BORDER_SUBTLE);
            left(p, at(5., y, 16., 8.5), d.bold, key, 1.55, PAPER);
            left(p, at(20., y, 13., 8.5), d.model, val, 2.03, PAPER);
        }
        let h = (53. / r.squadron.len() as f32).min(5.6);
        let top = 85. - h * r.squadron.len() as f32 - 7.;
        block(p, at(59., top, 39., 85. - top), INK.with_alpha(0.9));
        left(
            p,
            at(61., top, 35., 6.),
            d.bold,
            d.lang("中队战绩", "Squadron"),
            1.43,
            ACCENT_GOLD,
        );
        for (i, ac) in r.squadron.iter().enumerate() {
            let y = top + 6. + i as f32 * h;
            left(
                p,
                at(61., y, 17., h),
                d.plane_font(),
                d.plane(&ac.plane_name),
                name_size(d.plane(&ac.plane_name), 16.5, 1.35_f32.min(h * 0.39)),
                PAPER,
            );
            left(
                p,
                at(79., y, 19., h),
                d.font,
                format!(
                    "BR {:.1}  /  T{}  /  {} {}",
                    ac.br(),
                    ac.mod_tier,
                    ac.kills,
                    d.lang("击落", "kills")
                ),
                1.15_f32.min(h * 0.34),
                PAPER,
            );
        }
    });
    restart_buttons(p, d, false);
}
