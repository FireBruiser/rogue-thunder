//! Campaign screens keep the live cartography and approach chart interactive.
use super::*;
use crate::roguelike::{ActiveEncounter, MapNode, Objective};
use poster::{Desk, at, block, centered, left, sprite};
fn copy(cjk: bool, zh: &'static str, en: &'static str) -> &'static str {
    if cjk { zh } else { en }
}
fn text(
    p: &mut ChildSpawnerCommands,
    f: &FontSource,
    t: impl Into<String>,
    size: f32,
    color: Color,
) {
    p.spawn((
        Text::new(t),
        TextFont {
            font: f.clone(),
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    ));
}
fn group() -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: vw(0.5),
        ..default()
    }
}
fn row() -> Node {
    Node {
        width: percent(100.),
        justify_content: JustifyContent::SpaceBetween,
        ..group()
    }
}

#[path = "route_chart.rs"]
pub(super) mod chart;
#[path = "briefing_chart.rs"]
pub(super) mod briefing_chart;

fn badge(run: &RoguelikeRun, n: &MapNode, cjk: bool) -> &'static str {
    if run.radio_stop(n) {
        return copy(cjk, "电台", "SIG");
    }
    // Future patrol goals are chosen against the last flown objective.
    // Show only the stop type until it becomes reachable.
    if n.tier == RoomTier::Skirmish
        && run.reachable_nodes().contains(&n.id)
        && let Some((goal, _)) = run.preview_sortie(n.id)
    {
        return match goal {
            Objective::Intercept => copy(cjk, "截击", "INT"),
            Objective::Breakaway => copy(cjk, "突围", "OUT"),
            Objective::Sweep => copy(cjk, "制空", "CAP"),
        };
    }
    n.tier.short_badge(cjk)
}
fn region(n: &MapNode, cjk: bool) -> &str {
    if cjk { &n.region_zh } else { &n.region_ascii }
}
fn foes(enc: &ActiveEncounter, goal: Objective) -> String {
    enc.enemies
        .iter()
        .enumerate()
        .map(|(i, e)| {
            if goal == Objective::Intercept && i == 0 {
                format!("* {}", e.plane_name)
            } else {
                e.plane_name.into()
            }
        })
        .collect::<Vec<String>>()
        .join("   /   ")
}

pub(super) fn route(root: &mut ChildSpawnerCommands, run: &RoguelikeRun, d: &Desk) {
    let cjk = d.cjk;
    let lang = |a, b| copy(cjk, a, b);
    let mut reach = run.reachable_nodes();
    reach.sort_unstable();
    let Some(id) = run
        .selected_node
        .filter(|i| reach.contains(i))
        .or_else(|| reach.first().copied())
    else {
        return;
    };
    let chosen = &run.map.nodes[id];

    d.scene(root, 3, 0.68);
    d.header(root, run, "欧洲航线", "EUROPE");
    root.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Stretch,
            ..at(1.5, 14.8, 71.5, 72.8)
        },
        BackgroundColor(INK),
    ))
    .with_children(|plot| {
        chart::build(plot, d.font, cjk);
        let mut kits = run
            .field_kits
            .iter()
            .map(|k| k.card(cjk).0)
            .collect::<Vec<_>>()
            .join("  /  ");
        if run.jammed_escort {
            kits.push_str(lang("    已阻断王牌增援", "   Ace escort blocked"));
        }
        if !kits.is_empty() {
            plot.spawn(Node {
                padding: UiRect::axes(px(10), px(4)),
                ..default()
            })
            .with_children(|p| text(p, d.font, kits, 14., PAPER));
        }
    });
    block(root, at(74., 14.8, 24.5, 72.8), PANEL_BG);
    left(
        root,
        at(75.7, 16., 22., 5.),
        d.bold,
        format!(
            "{}   {:02} / {:02}       W / S",
            lang("航线", "LEG"),
            chosen.col + 1,
            MAP_COLUMNS
        ),
        1.31,
        ACCENT_GOLD,
    );
    for (i, &other) in reach.iter().enumerate() {
        let n = &run.map.nodes[other];
        d.row(
            root,
            at(74.25, 22. + i as f32 * 6.7, 24., 6.65),
            UiAction::MapSelectNode(other),
            id == other,
            format!("{}    {}", badge(run, n, cjk), region(n, cjk)),
            if cjk { 1.4 } else { 1.09 },
        );
    }
    let list_top = 23.5 + reach.len() as f32 * 6.7;
    root.spawn(Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Start,
        justify_content: JustifyContent::Start,
        row_gap: vh(0.87),
        ..at(75.8, list_top, 21., 77. - list_top)
    })
    .with_children(|p| {
        let line = |b: &mut ChildSpawnerCommands, t: String, size: f32, color: Color| {
            b.spawn((
                Text::new(t),
                TextFont {
                    font: if size > 1.32 {
                        d.bold.clone()
                    } else {
                        d.font.clone()
                    },
                    font_size: FontSize::Vw(size),
                    ..default()
                },
                TextColor(color),
            ));
        };
        if let Some((goal, enc)) = run.preview_sortie(id) {
            let title = if chosen.tier == RoomTier::Skirmish {
                goal.label(cjk)
            } else {
                chosen.tier.label(cjk)
            };
            line(p, title.into(), 1.65, PAPER);
            line(p, goal.orders(cjk).into(), 1.15, PAPER);
            line(p, foes(&enc, goal), 1.08, TEXT_SECONDARY);
            let reward = match chosen.tier {
                RoomTier::Skirmish => format!(
                    "{}    {} – {} G",
                    lang("预计收益", "Earnings"),
                    42 + enc.bonus_gold_on_win,
                    67 + enc.bonus_gold_on_win
                ),
                RoomTier::MiniBoss => {
                    lang("击败王牌可晋升科技等级", "Defeat the ace to advance rank").into()
                }
                _ => lang("最后一战", "Final battle").into(),
            };
            line(p, reward, 1.22, ACCENT_GOLD);
            if chosen.tier == RoomTier::MiniBoss && run.jammed_escort {
                line(
                    p,
                    d.lang(&enc.subtitle_zh, &enc.subtitle_ascii).into(),
                    1.04,
                    ACCENT_GREEN,
                );
            }
        } else if run.radio_stop(chosen) {
            line(p, lang("敌方电台", "Radio decoy").into(), 1.65, PAPER);
            line(
                p,
                lang(
                    "强攻或侦察可阻断增援，下一次王牌战少一架护航机。",
                    "Raid or scout the radio to deny the next ace one escort.",
                )
                .into(),
                1.17,
                PAPER,
            );
            line(
                p,
                lang("侦察需要备用机和 30 G", "Scouting needs a reserve and 30 G").into(),
                1.1,
                if run.gold >= 30 && run.squadron.len() > 1 {
                    ACCENT_GREEN
                } else {
                    ACCENT_ORANGE
                },
            );
        } else {
            line(p, chosen.tier.label(cjk).into(), 1.6, PAPER);
            line(p, chosen.tier.briefing_intel(cjk).into(), 1.15, PAPER);
        }
        if !chosen.next.is_empty() {
            let next = chosen
                .next
                .iter()
                .map(|&j| {
                    let n = &run.map.nodes[j];
                    format!("{}  {}", badge(run, n, cjk), region(n, cjk))
                })
                .collect::<Vec<_>>()
                .join("\n");
            line(
                p,
                format!("{}\n{next}", lang("后续", "Next")),
                1.03,
                TEXT_SECONDARY,
            );
        }
    });
    d.tab(
        root,
        at(75., 79.7, 22.5, 6.4),
        UiAction::MapReturnHangar,
        lang("放弃战役", "Abandon"),
        "Esc",
        false,
    );
    d.base(
        root,
        format!(
            "{}   {}%      {}",
            run.player_plane,
            run.hull_percent(),
            d.lang(&run.status_banner, "")
        ),
    );
    d.primary(
        root,
        UiAction::MapLaunchSelected,
        if run.preview_sortie(id).is_some() {
            lang("查看出击简报", "Briefing")
        } else {
            lang("前往", "Proceed")
        },
        "Enter",
    );
}
const APPROACHES: [(f32, f32); 3] = [(0.25, 0.), (0.75, 0.), (0.50, -45.)];
pub(super) fn choose_approach(run: &mut RoguelikeRun, i: usize) {
    if let Some(&(climb, angle)) = APPROACHES.get(i) {
        run.briefing.alt_frac = climb;
        run.briefing.azimuth_deg = angle;
    }
}

pub(super) fn briefing(
    root: &mut ChildSpawnerCommands,
    run: &RoguelikeRun,
    registry: &AircraftRegistry,
    d: &Desk,
    can_back: bool,
) {
    let Some(enc) = &run.active_encounter else {
        return;
    };
    let Some(mut spec) = registry.get(&run.player_plane).cloned() else {
        return;
    };
    run.apply_upgrades_to_spec(&mut spec);
    let plan = run.briefing;
    let evaluate = |plan: crate::roguelike::BriefingPlan| {
        plan.evaluate_encounter(&spec, run.buffs.next_room_alt_bonus_m, &enc.enemies, |n| {
            registry.get(n).cloned()
        })
    };
    let env = evaluate(plan);

    let cjk = d.cjk;
    let l = |a, b| copy(cjk, a, b);
    block(root, at(0., 0., 100., 100.), INK);
    block(root, at(0., 13.2, 100., 74.9), Color::srgb_u8(227, 195, 139));
    block(root, at(0.65, 14., 98.7, 73.3), INK);
    block(root, at(0.77, 14.2, 98.46, 72.9), PAPER);
    d.header(root, run, "出击简报", "BRIEFING");

    let options = APPROACHES.map(|(alt_frac, azimuth_deg)| {
        evaluate(crate::roguelike::BriefingPlan { alt_frac, azimuth_deg, ..plan })
    });
    let selected = APPROACHES.iter().position(|&a| a == (plan.alt_frac, plan.azimuth_deg));
    briefing_chart::build(root, d, &env, &options, selected);
    block(root, at(1.13, 14.85, 22.55, 71.6), INK);
    if run.squadron.len() <= 3
        && let Some(m) = planes::find(&run.player_plane)
    {
        root.spawn((at(1.85, 49.6, 21.1, 19.1), air_art::painting(m.id)));
    }
    left(
        root,
        at(2.55, 16.5, 20., 6.),
        d.bold,
        run.objective.label(cjk),
        1.78,
        ACCENT_GOLD,
    );
    left(
        root,
        at(2.55, 22.5, 20., 8.),
        d.font,
        run.objective.orders(cjk),
        1.13,
        PAPER,
    );
    block(root, at(2.55, 31., 19.8, 0.17), BORDER_SUBTLE);
    let count = run.squadron.len();
    let step = (36.5 / count as f32).min(5.6);
    for (i, a) in run.squadron.iter().enumerate() {
        let hotkey = if i < 9 {
            format!("{}   ", i + 1)
        } else {
            String::new()
        };
        let caption = format!(
            "{hotkey}{}    {}%",
            a.plane_name,
            a.hull_percent(&run.buffs)
        );
        d.row(
            root,
            at(1.2, 32.2 + i as f32 * step, 22.4, step),
            UiAction::BriefingSelectSquadron(i),
            i == run.active_aircraft_idx,
            caption,
            1.19_f32.min(step * 0.41),
        );
    }
    block(root, at(2., 69.8, 20.8, 0.17), BORDER_SUBTLE);
    left(
        root,
        at(2.3, 70.5, 20.8, 4.1),
        d.bold,
        l("敌方编队", "Hostiles"),
        1.34,
        ACCENT_GOLD,
    );
    left(
        root,
        at(2.3, 74.5, 20.8, 6.2),
        d.font,
        foes(enc, run.objective),
        if enc.enemies.len() <= 2 { 1.08 } else { 0.93 },
        PAPER,
    );
    if enc.tier == RoomTier::MiniBoss
        && let Some(g) = run.ace_reward()
    {
        let bonus = g
            .fallback_upgraded_tier
            .map_or(g.granted_plane.to_string(), |t| format!("T{t}"));
        left(
            root,
            at(2.3, 81.1, 20.8, 4.4),
            d.font,
            format!("{}    {bonus}", l("胜利获得", "Reward")),
            1.14,
            ACCENT_GREEN,
        );
    } else if let Some(lead) = env.enemies.first() {
        left(
            root,
            at(2.3, 81.1, 20.8, 4.4),
            d.font,
            format!(
                "{}  /  {} {:.0}:{:.0} m/s",
                d.lang(lead.ai_intent_zh, lead.ai_intent_ascii),
                l("爬升", "Climb"),
                env.player_vy_max_mps,
                lead.vy_max_mps
            ),
            if cjk { 1.0 } else { 0.91 },
            TEXT_SECONDARY,
        );
    }
    block(root, at(24.1, 80.6, 74.77, 5.85), INK);
    left(
        root,
        at(25.6, 80.6, 72.5, 5.85),
        d.font,
        format!(
            "{}  {:.0} m   /   {:.0} km/h   /   {:.1} km       {}   {:+.0} m   /   {:+.0} km/h   /   {} {:+.0} m",
            l("入场", "Entry"),
            env.player_pos.y,
            env.entry_speed_mps * 3.6,
            env.standoff_dist_m / 1000.,
            l("对敌长机", "vs lead"),
            env.alt_advantage_m,
            env.speed_advantage_mps * 3.6,
            l("能量差", "Energy"),
            env.energy_advantage_m
        ),
        1.18,
        PAPER,
    );
    d.base(
        root,
        format!(
            "W / S   {} {:.0}%       A / D   {} {:+.0}°       Q / E   {}",
            l("爬升", "Climb"),
            plan.alt_frac * 100.,
            l("航向", "Heading"),
            plan.azimuth_deg,
            l("旋转视角", "Orbit view")
        ),
    );
    if can_back {
        d.tab(
            root,
            at(55.4, 90.4, 17.6, 8.),
            UiAction::BriefingBack,
            l("重选航线", "Routes"),
            "Esc",
            false,
        );
    }
    d.primary(
        root,
        UiAction::BriefingLaunch,
        l("确认出击", "Launch"),
        "Enter",
    );
}

pub(super) fn confirm_dialog(
    commands: &mut Commands,
    run: &RoguelikeRun,
    action: ConfirmAction,
    d: &Desk,
) {
    let lang = |a, b| d.lang(a, b);
    let (title, details) = match action {
        ConfirmAction::Abandon => (
            lang("放弃本次战役？", "Abandon campaign?"),
            lang(
                "返回机库将清除本局航线、中队和补给。",
                "This loses all campaign progress.",
            )
            .to_owned(),
        ),
        ConfirmAction::Scrap(uid) => {
            let plane = run
                .squadron
                .iter()
                .find(|p| p.uid == uid)
                .map(|p| p.plane_name.as_str())
                .unwrap_or("");
            (
                lang("永久移出中队？", "Remove aircraft?"),
                format!(
                    "{plane}     -{} G     {}",
                    run.shop_remove_cost(),
                    lang("无法撤销", "Permanent")
                ),
            )
        }
    };

    commands
        .spawn((
            at(0., 0., 100., 100.),
            GlobalZIndex(100),
            BackgroundColor(BG_OVERLAY_LIGHT),
            RoguelikeUiRoot,
        ))
        .with_children(|p| {
            block(p, at(27., 32., 46., 36.), INK);
            p.spawn((at(25., 31.4, 32., 1.3), sprite(&d.art.brush, RED)));
            centered(p, at(28., 35., 44., 8.), d.bold, title, 2.3, PAPER);
            centered(
                p,
                at(28., 44., 44., 7.),
                d.font,
                details,
                1.22,
                TEXT_SECONDARY,
            );
            d.tab(
                p,
                at(30., 55., 19., 8.),
                UiAction::Cancel,
                lang("取消", "Cancel"),
                "Esc",
                false,
            );
            d.tab(
                p,
                at(51., 55., 19., 8.),
                UiAction::Confirm,
                lang("确认", "Confirm"),
                "Enter",
                true,
            );
        });
}
