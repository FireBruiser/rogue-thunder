//! Illustrated offers and squadron management. All prices and capabilities come from the run.
use super::*;
use air_art::painting;
use poster::{Desk, at, block, centered, left, sprite};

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
        entity.insert((Button, a, BtnStyle::Card { selected }));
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
    if let Some(g) = &r.pending_miniboss_grant {
        d.veil(p, 63.);
        d.header(p, r, "战机晋升", "PROMOTION");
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
            d.model,
            g.granted_plane,
            3.35,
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
        let note = if let Some(t) = g.fallback_upgraded_tier {
            format!(
                "{}    T{t}",
                l("已达本线顶级，免费改装至", "Top of line. Free upgrade to")
            )
        } else {
            format!(
                "{}    /    {}",
                g.from_plane,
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
        block(p, at(46., 24., 51., 51.), PAPER);
        p.spawn((at(46.45, 24.8, 50.1, 49.4), painting(g.granted_plane)));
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
    let title = if r.field_offer.is_some() {
        format!(
            "{}     +{} G",
            l("任务完成", "Mission complete"),
            r.last_gold_earned
        )
    } else {
        l("选择战机", "Choose aircraft").into()
    };
    left(p, at(3., 15., 46., 8.), d.bold, title, 2.02, PAPER);
    let count = r.reward_choices.len();
    for (i, o) in r.reward_choices.iter().enumerate() {
        let x = 50. + (i as f32 - count as f32 / 2.) * 32. + 0.7;
        let selected = i == r.selected_reward_idx;
        card(
            p,
            at(x, if selected { 24. } else { 25.5 }, 30.6, 45.),
            Some(UiAction::ClaimDropPlane(i)),
            selected,
            |b, fg| {
                b.spawn((at(1.55, 1.95, 96.9, 62.), painting(o.plane_name)));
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
                    1.16,
                    fg,
                );
                left(b, at(5., 74., 93., 14.), d.model, o.plane_name, 2.18, fg);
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
                        1.15,
                        fg,
                    );
                }
            },
        );
    }
    if let Some(kit) = r.field_offer {
        let (name, detail) = kit.card(d.cjk);
        d.tab(
            p,
            at(7., 74., 86., 10.),
            UiAction::ClaimKit,
            format!(
                "{name}     /     {detail}     /     {}",
                l("全中队本局有效", "Squadron, this run")
            ),
            "K",
            false,
        );
    }
    d.base(
        p,
        format!(
            "{}   {}%       A / D   {}      Enter   {}     /     {}",
            r.player_plane,
            r.hull_percent(),
            l("选择", "Select"),
            l("收编", "Claim"),
            l("战损保留，可在机库修复", "Repair damage at hangars")
        ),
    );
    d.primary(
        p,
        UiAction::SkipDropPlane,
        l("回收备件   +20 G", "Salvage  +20 G"),
        "4",
    );
}

pub(super) fn repair(p: &mut ChildSpawnerCommands, r: &RoguelikeRun, d: &Desk) {
    let l = |z, e| d.lang(z, e);
    d.scene(p, 1, 0.39);
    d.header(p, r, "维修机库", "HANGAR");
    let sel = r
        .squadron
        .iter()
        .position(|a| Some(a.uid) == r.hangar_selected_uid)
        .unwrap_or(0);
    let page = sel / 6;
    let a = &r.squadron[sel];
    for (i, ac) in r.squadron.iter().skip(page * 6).take(6).enumerate() {
        let n = at(
            2.4 + (i % 3) as f32 * 21.85,
            17.5 + (i / 3) as f32 * 34.9,
            20.55,
            32.65,
        );
        card(
            p,
            n,
            Some(UiAction::RepairSelectPlane(ac.uid)),
            a.uid == ac.uid,
            |b, fg| {
                if let Some(model) = planes::find(&ac.plane_name) {
                    b.spawn((at(2., 2., 96., 60.5), painting(model.id)));
                }
                left(
                    b,
                    at(6., 65., 92., 15.),
                    d.model,
                    &ac.plane_name,
                    if d.art.model.is_some() { 1.68 } else { 1.22 },
                    fg,
                );
                left(
                    b,
                    at(6., 80., 92., 16.),
                    d.font,
                    format!(
                        "BR {:.1}    /    T{}    /    {}%",
                        ac.br(),
                        ac.mod_tier,
                        ac.hull_percent(&r.buffs)
                    ),
                    1.12,
                    fg,
                );
            },
        );
    }
    block(p, at(68.5, 17.5, 29., 67.6), PANEL_BG);
    left(
        p,
        at(70.4, 20., 26., 6.),
        d.bold,
        l("一次免费整备", "One free service"),
        1.52,
        ACCENT_GOLD,
    );
    left(
        p,
        at(70.4, 26., 26., 7.),
        d.model,
        &a.plane_name,
        2.1,
        PAPER,
    );
    left(
        p,
        at(70.4, 33., 26., 5.),
        d.font,
        a.tier_label(d.cjk),
        1.22,
        PAPER,
    );
    for (i, (caption, hp)) in [
        (l("机体", "Hull"), a.hull_percent(&r.buffs)),
        (l("飞行员", "Pilot"), a.pilot_percent(&r.buffs)),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 39. + i as f32 * 7.;
        left(
            p,
            at(70.4, y, 26., 4.),
            d.font,
            format!("{caption}      {hp}%"),
            1.16,
            PAPER,
        );
        block(p, at(70.4, y + 4.6, 25., 0.8), SHADE);
        block(
            p,
            at(70.4, y + 4.6, hp as f32 * 0.25, 0.8),
            if hp == 100 { PAPER } else { ACCENT_RED },
        );
    }
    if a.is_damaged(&r.buffs) {
        d.tab(
            p,
            at(70., 54., 26., 7.3),
            UiAction::RepairDoFix(a.uid),
            l("全面修复", "Full repair"),
            "1",
            true,
        );
    } else {
        centered(
            p,
            at(70., 54., 26., 7.),
            d.bold,
            l("状态完好，无需维修", "No repairs needed"),
            1.29,
            TEXT_SECONDARY,
        );
    }
    if a.can_upgrade_tier() {
        let tier = a.mod_tier + 1;
        d.tab(
            p,
            at(70., 63., 26., 7.3),
            UiAction::RepairDoUpgrade(a.uid),
            format!("{}  T{tier}", l("整级改装", "Upgrade to")),
            "2",
            !a.is_damaged(&r.buffs),
        );
        left(
            p,
            at(70.4, 71., 25., 12.),
            d.font,
            l(
                WtMod::tier_summary_zh(tier),
                WtMod::tier_summary_ascii(tier),
            ),
            1.01,
            TEXT_SECONDARY,
        );
    } else {
        centered(
            p,
            at(70., 65., 26., 6.),
            d.bold,
            l("已完成全部改装", "Fully upgraded"),
            1.3,
            PAPER,
        );
    }
    d.base(
        p,
        format!(
            "← / →   {}     {:02}  /  {:02}",
            l("选择战机", "Select aircraft"),
            sel + 1,
            r.squadron.len()
        ),
    );
    if page > 0 {
        d.tab(
            p,
            at(34., 91., 12., 6.6),
            UiAction::RepairSelectPlane(r.squadron[page * 6 - 1].uid),
            l("上一页", "Previous"),
            "",
            false,
        );
    }
    if let Some(next) = r.squadron.get(page * 6 + 6) {
        d.tab(
            p,
            at(46.5, 91., 12., 6.6),
            UiAction::RepairSelectPlane(next.uid),
            l("下一页", "Next"),
            "",
            false,
        );
    }
    d.primary(
        p,
        UiAction::RepairLeave,
        l("直接离开", "Leave hangar"),
        "Esc",
    );
}

pub(super) fn market(
    p: &mut ChildSpawnerCommands,
    r: &RoguelikeRun,
    registry: &AircraftRegistry,
    d: &Desk,
) {
    let l = |z, e| d.lang(z, e);
    d.scene(p, 1, 0.50);
    d.header(p, r, "前线黑市", "MARKET");
    for (i, o) in r.shop.plane_offers.iter().enumerate() {
        let can = !o.purchased && r.gold >= o.price;
        card(
            p,
            at(2.4 + i as f32 * 32.1, 16.5, 30.9, 37.),
            can.then_some(UiAction::ShopBuyPlane(i)),
            false,
            |b, fg| {
                b.spawn((
                    at(1.4, 2., 97.2, 58.),
                    painting(o.plane_name),
                    air_art::PrintSlice(0.11, 0.826),
                ));
                left(
                    b,
                    at(4., 61., 93., 14.),
                    d.model,
                    format!("0{}    {}", i + 1, o.plane_name),
                    1.78,
                    fg,
                );
                if let Some(s) = registry.get(o.plane_name) {
                    let stats = stat_bars_for_spec(s);
                    left(
                        b,
                        at(4., 75., 94., 10.),
                        d.font,
                        format!("{}   /   {}   /   {}", stats[0].1, stats[1].1, stats[2].1),
                        0.97,
                        fg,
                    );
                }
                let status = if o.purchased {
                    l("已售罄", "SOLD")
                } else if can {
                    l("购入", "BUY")
                } else {
                    l("军费不足", "Low funds")
                };
                left(
                    b,
                    at(4., 85., 94., 13.),
                    d.bold,
                    format!(
                        "BR {:.1}  ({:+.1})    /    {} G    {status}",
                        o.br, o.br_delta, o.price
                    ),
                    1.28,
                    if can { RED } else { PAPER },
                );
            },
        );
    }
    for remove in [false, true] {
        let x = if remove { 51. } else { 2.4 };
        let uid = if remove {
            r.shop.selected_remove_uid
        } else {
            r.shop.selected_upgrade_uid
        };
        let idx = r
            .squadron
            .iter()
            .position(|a| Some(a.uid) == uid)
            .unwrap_or(0);
        let ac = &r.squadron[idx];
        let len = r.squadron.len();
        block(p, at(x, 56.8, 46.6, 29.4), PANEL_BG);
        left(
            p,
            at(x + 2., 58., 32., 5.2),
            d.bold,
            if remove {
                l("拆解战机", "Dismantle")
            } else {
                l("整级改装", "Upgrades")
            },
            1.56,
            ACCENT_GOLD,
        );
        left(
            p,
            at(x + 38., 58., 8., 5.2),
            d.font,
            format!("{} / {len}", idx + 1),
            1.18,
            PAPER,
        );
        if len > 1 {
            for (dx, target, title) in [
                (1., (idx + len - 1) % len, "<"),
                (40., (idx + 1) % len, ">"),
            ] {
                let id = r.squadron[target].uid;
                d.tab(
                    p,
                    at(x + dx, 64., 5.5, 6.),
                    if remove {
                        UiAction::ShopSelectRemovePlane(id)
                    } else {
                        UiAction::ShopSelectUpgradePlane(id)
                    },
                    title,
                    "",
                    false,
                );
            }
        }
        centered(
            p,
            at(x + 6.5, 64., 33.5, 6.),
            d.model,
            format!(
                "{}    /    T{}    /    BR {:.1}",
                ac.plane_name,
                ac.mod_tier,
                ac.br()
            ),
            1.59,
            PAPER,
        );
        let (action, cost, title, disabled) = if remove {
            (
                UiAction::ShopDoRemove(ac.uid),
                r.shop_remove_cost(),
                l("拆解移除", "Dismantle").to_owned(),
                if r.shop.removal_used_here {
                    Some(l("已使用本次拆解机会", "Already used"))
                } else if len == 1 {
                    Some(l("需保留至少一架战机", "Keep at least one plane"))
                } else {
                    None
                },
            )
        } else {
            (
                UiAction::ShopDoUpgrade(ac.uid),
                RoguelikeRun::shop_upgrade_cost(ac.mod_tier),
                format!("{} T{}", l("升级至", "Upgrade to"), ac.mod_tier + 1),
                (!ac.can_upgrade_tier()).then_some(l("已完成全部改装", "Fully upgraded")),
            )
        };
        let pos = at(x + 4., 73., 38.6, 8.);
        if let Some(reason) = disabled {
            centered(p, pos, d.bold, reason, 1.27, TEXT_MUTED);
        } else if cost > r.gold {
            centered(
                p,
                pos,
                d.font,
                format!(
                    "{title}    {cost} G     /    {}",
                    l("军费不足", "Low funds")
                ),
                1.2,
                ACCENT_ORANGE,
            );
        } else {
            d.tab(
                p,
                pos,
                action,
                format!("{title}     /     {cost} G"),
                "",
                !remove,
            );
        }
    }
    let info = if d.cjk && !r.status_banner.is_empty() {
        r.status_banner.clone()
    } else {
        format!(
            "{}   {}      /      1 – 3    {}",
            l("科技树", "Research"),
            planes::rank_label(r.unlocked_tech_rank, d.cjk),
            l("购入战机", "Buy aircraft")
        )
    };
    d.base(p, info);
    d.primary(
        p,
        UiAction::ShopLeave,
        l("完成交易", "Leave market"),
        "Enter",
    );
}

fn restart_buttons(p: &mut ChildSpawnerCommands, d: &Desk, replay: bool) {
    d.base(p, "");
    d.tab(
        p,
        at(1.7, 90.7, 14., 7.2),
        UiAction::Restart(RestartMode::Hangar),
        d.lang("机库", "Hangar"),
        "Esc",
        false,
    );
    if replay {
        d.tab(
            p,
            at(16.3, 90.7, 20., 7.2),
            UiAction::ReplayNextAngle,
            d.lang("重看换机位", "New angle"),
            "Space",
            false,
        );
    }
    d.tab(
        p,
        at(36.8, 90.7, 17., 7.2),
        UiAction::Restart(RestartMode::SameMap),
        d.lang("同图重试", "Retry"),
        "F",
        false,
    );
    d.tab(
        p,
        at(54.2, 90.7, 18.9, 7.2),
        UiAction::Restart(RestartMode::Plan),
        d.lang("新战役", "New run"),
        "Enter",
        false,
    );
    d.primary(
        p,
        UiAction::Restart(RestartMode::Quick),
        d.lang("快速再战", "Quick start"),
        "R",
    );
}
pub(super) fn replay(p: &mut ChildSpawnerCommands, state: &DeathReplayState, d: &Desk) {
    d.heading(p, d.lang("战斗回放", "REPLAY"), "COMBAT FILM");
    p.spawn(at(35., 1., 62., 11.)).with_children(|b| {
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
            d.model,
            &ac.plane_name,
            1.35_f32.min(h * 0.39),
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
    restart_buttons(p, d, false);
}
