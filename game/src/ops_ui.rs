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
fn foes(enc: &ActiveEncounter, goal: Objective, cjk: bool) -> String {
    if enc.tier == RoomTier::BigBoss
        && let Some(lead) = enc.enemies.first()
        && enc.enemies.iter().all(|e| e.plane_name == lead.plane_name)
    {
        return format!("{} × {}", planes::display_name(lead.plane_name, cjk), enc.enemies.len());
    }
    enc.enemies
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let name = planes::display_name(e.plane_name, cjk);
            if goal == Objective::Intercept && i == 0 {
                format!("* {name}")
            } else {
                name.into()
            }
        })
        .collect::<Vec<String>>()
        .join("   /   ")
}

pub(super) fn overview(p: &mut ChildSpawnerCommands, r: &RoguelikeRun, d: &Desk) {
    p.spawn((Node {
        flex_direction: FlexDirection::Column, align_items: AlignItems::Stretch,
        ..at(4.,14.,92.,72.)
    }, BackgroundColor(INK))).with_children(|plot| chart::build(plot,d.font,d.cjk));
    let current = r.current_node.map(|id| {
        let node = &r.map.nodes[id];
        d.lang(&node.region_zh,&node.region_ascii)
    }).unwrap_or(d.lang("尚未出发","Not started"));
    let info = format!("{}   /   {}      {}   {} / {}",d.lang("当前位置","Current"),current,
        d.lang("航线进度","Route"),r.map.nodes.iter().filter(|n|n.cleared).count(),MAP_COLUMNS);
    left(p,at(4.,91.,52.,8.5),d.bold,info,1.12,PAPER);
    if d.maps {
        d.tab(p,poster::secondary_slot(), UiAction::ToggleMapPicker, d.lang("选择战区地图","Airfields"),"",false);
    }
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
            ..at(4., 14., 67.5, 72.)
        },
        BackgroundColor(INK),
    ))
    .with_children(|plot| {
        chart::build(plot, d.font, cjk);
        if run.jammed_escort {
            plot.spawn(Node {
                padding: UiRect::axes(px(10), px(4)),
                ..default()
            })
            .with_children(|p| {
                text(
                    p,
                    d.font,
                    lang("★ 已阻断下一场王牌护航增援", "* Next ace escort blocked"),
                    14.,
                    ACCENT_GOLD,
                );
            });
        }
    });
    block(root, at(73., 14., 23., 72.), PANEL_BG);
    left(
        root,
        at(74.6, 15.7, 20., 5.),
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
            at(73.2, 21.7 + i as f32 * 6.15, 22.6, 6.1),
            UiAction::MapSelectNode(other),
            id == other,
            format!("{}    {}", badge(run, n, cjk), region(n, cjk)),
            if cjk { 1.26 } else { 1.02 },
        );
    }
    let list_top = 23.6 + reach.len() as f32 * 6.15;
    root.spawn(Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Start,
        justify_content: JustifyContent::Start,
        row_gap: vh(0.87),
        ..at(74.6, list_top, 19.8, 77. - list_top)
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
            line(p, title.into(), 1.5, PAPER);
            line(p, goal.orders(cjk).into(), 1.08, PAPER);
            line(p, foes(&enc, goal, cjk), 1.08, TEXT_SECONDARY);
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
                RoomTier::BigBoss => {
                    let lead = enc.enemies[0].plane_name;
                    let nation = crate::roguelike::plane_nation(lead);
                    let br = crate::roguelike::plane_br(lead);
                    if cjk {
                        format!("{}喷气编队   /   旗舰 BR {br:.1}", planes::nation_short_zh(nation))
                    } else {
                        format!("{nation}   /   Lead BR {br:.1}")
                    }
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
        at(75., 78.45, 19., 5.9),
        UiAction::MapReturnHangar,
        lang("放弃战役", "Abandon"),
        "Esc",
        false,
    );
    d.base(
        root,
        format!(
            "{}   {}%      {}",
            d.plane(&run.player_plane),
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
    d.scene(root, 3, 0.76);
    d.header(root, run, "出击简报", "BRIEFING");
    poster::inset(root, 0.92, |root| {
        block(root, at(0., 13.2, 100., 74.9), Color::srgb_u8(227, 195, 139));
        block(root, at(0.65, 14., 98.7, 73.3), INK);
        block(root, at(0.77, 14.2, 98.46, 72.9), PAPER);
        let options = APPROACHES.map(|(alt_frac, azimuth_deg)| {
            evaluate(crate::roguelike::BriefingPlan { alt_frac, azimuth_deg, ..plan })
        });
        let selected = APPROACHES.iter().position(|&a| a == (plan.alt_frac, plan.azimuth_deg));
        briefing_chart::build(root, d, &env, &options, selected);
        block(root, at(1.13, 14.85, 22.55, 71.6), INK);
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
        let plane = run.active_aircraft();
        let name = d.plane(&plane.plane_name);
        if let Some(spec) = planes::find(&plane.plane_name) {
            root.spawn((at(2.15, 32.1, 20.5, 17.4), air_art::painting(spec.id)));
        }
        centered(root, at(2., 49.4, 20.8, 5.5), d.plane_font(), name,
            poster::name_size(name, 20., 1.62), PAPER);
        centered(root, at(2., 54.9, 20.8, 4.3), d.font,
            format!("BR {:.1}    /    T{}    /    {} {}%", plane.br(), plane.mod_tier,
                l("机体", "Hull"), plane.hull_percent(&run.buffs)), 1.16, TEXT_SECONDARY);
        d.tab(root, at(2.45, 60.6, 19.9, 7.), UiAction::Panel(Panel::hangar(run)),
            l("更换战机", "Change aircraft"), "H", false);
        block(root, at(2., 69.8, 20.8, 0.17), BORDER_SUBTLE);
        left(
            root,
            at(2.3, 70.5, 20.8, 4.1),
            d.bold,
            if enc.tier == RoomTier::BigBoss {
                l("敌方喷气编队", "Hostile jets")
            } else {
                l("敌方编队", "Hostiles")
            },
            1.34,
            ACCENT_GOLD,
        );
        left(
            root,
            at(2.3, 74.5, 20.8, 6.2),
            d.font,
            foes(enc, run.objective, cjk),
            if enc.enemies.len() <= 2 { 1.08 } else { 0.93 },
            PAPER,
        );
        if enc.tier == RoomTier::MiniBoss
            && let Some(g) = run.ace_reward()
        {
            let bonus = if g.salvage_gold > 0 {
                format!("+{} G", g.salvage_gold)
            } else if let Some(t) = g.fallback_upgraded_tier {
                format!("{} T{t}", l("免费改装", "Tier"))
            } else {
                d.plane(g.granted_plane).to_owned()
            };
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
    });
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
            poster::secondary_slot(),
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

fn damaged_sortie_dialog(
    p: &mut ChildSpawnerCommands,
    run: &RoguelikeRun,
    d: &Desk,
    instruments: &crate::hud::instruments::Instruments,
) {
    use crate::damage::AircraftPart;
    let plane = run.active_aircraft();
    let integrity = plane
        .part_integrity
        .unwrap_or([1.; AircraftPart::ALL.len()]);
    let name = d.plane(&plane.plane_name);

    block(p, at(27., 22., 46., 56.), INK);
    p.spawn((at(25., 21.3, 34., 1.4), sprite(&d.art.brush, RED)));
    centered(
        p,
        at(28., 23.6, 44., 8.),
        d.bold,
        d.lang("确认带伤出击？", "Fly with existing damage?"),
        2.32,
        PAPER,
    );
    crate::hud::damage_diagram(p, at(31.3, 33.5, 15.6, 25.5), instruments, Some(&integrity));
    centered(
        p,
        at(29., 59.7, 20.2, 5.),
        d.plane_font(),
        name,
        poster::name_size(name, 19.6, 1.5),
        PAPER,
    );
    block(p, at(49.9, 33.5, 0.13, 30.2), BORDER_SUBTLE);
    for (i, part) in AircraftPart::ALL.into_iter().enumerate() {
        let hp = integrity[part.index()];
        let percent = if hp < 1. {
            (hp * 100.).round().min(99.)
        } else {
            100.
        };
        let color = integrity_color(hp);
        let y = 33.2 + i as f32 * 5.15;
        left(p, at(53., y, 8.8, 5.), d.bold, d.part(part), 1.34, PAPER);
        centered(
            p,
            at(62.4, y, 6.9, 5.),
            d.bold,
            format!("{percent:.0}%"),
            1.46,
            color,
        );
        if i + 1 < AircraftPart::ALL.len() {
            block(p, at(52.8, y + 5.05, 16.7, 0.12), SHADE);
        }
    }
    d.tab(
        p,
        at(29., 66.8, 20., 8.),
        UiAction::Cancel,
        d.lang("取消", "Cancel"),
        "Esc",
        false,
    );
    d.tab(
        p,
        at(51., 66.8, 20., 8.),
        UiAction::Confirm,
        d.lang("确认出击", "Launch"),
        "Enter",
        true,
    );
}

pub(super) fn confirm_dialog(
    commands: &mut Commands,
    run: &RoguelikeRun,
    action: ConfirmAction,
    d: &Desk,
    instruments: &crate::hud::instruments::Instruments,
) {
    let mut dialog = commands.spawn((
        at(0., 0., 100., 100.),
        GlobalZIndex(100),
        page_turn::Dialog::default(),
        BackgroundColor(BG_OVERLAY_LIGHT),
        bevy::ui::FocusPolicy::Block,
        RoguelikeUiRoot,
    ));
    let lang = |a, b| d.lang(a, b);
    let (title, details) = match action {
        ConfirmAction::LaunchDamaged(_) => {
            dialog.with_children(|p| {
                poster::inset(p, 0.87, |p| damaged_sortie_dialog(p, run, d, instruments));
            });
            return;
        }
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
                .enumerate()
                .find(|(_, a)| a.uid == uid)
                .map(|(i, a)| {
                    format!(
                        "{:02}    /    {}    T{}",
                        i + 1,
                        d.plane(&a.plane_name),
                        a.mod_tier
                    )
                })
                .unwrap_or_default();
            (
                lang("确认删除这架飞机？", "Remove aircraft?"),
                format!(
                    "{plane}     /     {} {} G",
                    lang("支付", "Pay"),
                    run.shop_remove_cost()
                ),
            )
        }
    };

    dialog.with_children(|p| {
        poster::inset(p, 0.88, |p| {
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
            if matches!(action, ConfirmAction::Scrap(_)) {
                centered(
                    p,
                    at(28., 50., 44., 4.),
                    d.bold,
                    lang(
                        "永久删除战机和机体改装，挂载退回库存。",
                        "Aircraft and mods are lost. Pods return to storage.",
                    ),
                    1.12,
                    ACCENT_GOLD,
                );
            }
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
    });
}
