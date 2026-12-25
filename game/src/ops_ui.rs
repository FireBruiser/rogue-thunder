//! Campaign decisions share one visual hierarchy. Keep the middle of 3D views clear.
use super::*;
use crate::roguelike::{ActiveEncounter, MapNode, Objective};

fn copy(cjk: bool, zh: &'static str, en: &'static str) -> &'static str {
    if cjk { zh } else { en }
}
fn text(
    parent: &mut ChildSpawnerCommands,
    font: &FontSource,
    label: impl Into<String>,
    size: f32,
    color: Color,
) {
    parent.spawn((
        Text::new(label),
        TextFont {
            font: font.clone(),
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    ));
}
fn desk(bg: Color) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::SpaceBetween,
            padding: UiRect::all(px(18)),
            row_gap: px(12),
            ..default()
        },
        BackgroundColor(bg),
        GlobalZIndex(18),
        RoguelikeUiRoot,
    )
}
fn row() -> Node {
    Node {
        width: percent(100),
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        column_gap: px(12),
        ..default()
    }
}
fn sheet(width: Val) -> impl Bundle {
    (
        Node {
            width,
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(px(16)),
            row_gap: px(10),
            border: UiRect::top(px(2)),
            ..default()
        },
        BackgroundColor(PANEL_BG),
        BorderColor::all(ACCENT_GOLD),
    )
}
pub(super) fn button(
    p: &mut ChildSpawnerCommands,
    f: &FontSource,
    action: UiAction,
    style: BtnStyle,
    label: impl Into<String>,
) {
    let (bg, fg, line) = match style {
        BtnStyle::Primary => (BTN_PRIMARY_BG, BTN_PRIMARY_TEXT, ACCENT_GOLD),
        BtnStyle::Danger => (Color::srgb(0.42, 0.10, 0.12), TEXT_PRIMARY, ACCENT_RED),
        BtnStyle::Card { selected: true } => (CARD_SELECTED, ACCENT_GOLD, ACCENT_GOLD),
        _ => (BTN_SECONDARY_BG, TEXT_PRIMARY, BORDER_SUBTLE),
    };
    p.spawn((
        Button,
        Node {
            padding: UiRect::axes(px(14), px(9)),
            border: UiRect::all(px(1)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(bg),
        BorderColor::all(line),
        action,
        style,
    ))
    .with_children(|b| text(b, f, label, 16., fg));
}
fn group() -> Node {
    Node {
        column_gap: px(8),
        align_items: AlignItems::Center,
        ..default()
    }
}
fn line(p: &mut ChildSpawnerCommands) {
    p.spawn((
        Node {
            height: px(1),
            width: percent(100),
            ..default()
        },
        BackgroundColor(BORDER_SUBTLE),
    ));
}

pub(super) fn build_hangar_screen(
    commands: &mut Commands,
    run: &RoguelikeRun,
    assist: PilotAssistMode,
    registry: &AircraftRegistry,
    f: &FontSource,
    cjk: bool,
) {
    let lang = |z, e| copy(cjk, z, e);
    let plane = &run.player_plane;
    let idx = STARTER_PLANES.iter().position(|&n| n == plane).unwrap_or(0);
    let preview = RoguelikeRun::new_campaign(true, plane.clone(), run.seed, RunPhase::OpeningEvent);
    let roles = [
        lang("均衡型", "All-rounder"),
        lang("机炮型", "Cannons"),
        lang("轻型格斗", "Agility"),
        lang("密集火力", "Gun battery"),
        lang("低空缠斗", "Biplane"),
    ];
    let tips = [
        lang(
            "先爬高，再俯冲。遇到双翼机时保住速度，别跟着绕圈。",
            "Climb early. Keep your speed against biplanes.",
        ),
        lang(
            "俯冲接近到 400 米内，用双机炮短点射。",
            "Dive in and fire short bursts inside 400 m.",
        ),
        lang(
            "诱敌水平盘旋，贴近后持续咬住机尾。",
            "Draw them into a flat turn. Stay on their tail.",
        ),
        lang(
            "让目标穿过机翼机枪的火力交汇点，再集中开火。",
            "Fire at convergence to focus the wing guns.",
        ),
        lang(
            "利用小转弯半径逼敌冲过头，再反转咬尾。",
            "Force an overshoot in a tight turn, then reverse.",
        ),
    ];
    commands
        .spawn(desk(Color::srgba(0.02, 0.055, 0.09, 0.18)))
        .with_children(|root| {
            root.spawn((
                Node {
                    padding: UiRect::axes(px(18), px(12)),
                    ..row()
                },
                BackgroundColor(PANEL_BG),
            ))
            .with_children(|hdr| {
                hdr.spawn(group()).with_children(|g| {
                    text(g, f, "OPEN THUNDER", 24., ACCENT_GOLD);
                    text(
                        g,
                        f,
                        lang("  /  欧洲战役", "  /  EUROPE"),
                        18.,
                        TEXT_PRIMARY,
                    );
                });
                text(
                    hdr,
                    f,
                    lang(
                        "穿越三条战线，在柏林击败敌军王牌",
                        "Cross Europe and defeat the aces over Berlin",
                    ),
                    16.,
                    TEXT_SECONDARY,
                );
                spawn_tech_tree_button(hdr, run, f, cjk);
            });
            root.spawn(row()).with_children(|mid| {
                mid.spawn(sheet(px(262))).with_children(|p| {
                    text(
                        p,
                        f,
                        lang("选择首发机     W / S", "STARTER    W / S"),
                        15.,
                        TEXT_SECONDARY,
                    );
                    for (i, &name) in STARTER_PLANES.iter().enumerate() {
                        let selected = i == idx;
                        let nation = if cjk {
                            tactical_brief(name).nation_zh
                        } else {
                            crate::roguelike::plane_nation(name)
                        };
                        p.spawn((
                            Button,
                            Node {
                                width: percent(100),
                                padding: UiRect::axes(px(11), px(10)),
                                border: UiRect::left(px(3)),
                                ..default()
                            },
                            BackgroundColor(CARD_BG),
                            BorderColor::all(BORDER_SUBTLE),
                            UiAction::HangarSelectPlane(i),
                            BtnStyle::Card { selected },
                        ))
                        .with_children(|b| {
                            text(
                                b,
                                f,
                                format!("{nation}   {name}"),
                                16.,
                                if selected { ACCENT_GOLD } else { TEXT_PRIMARY },
                            );
                        });
                    }
                });
                mid.spawn(sheet(px(262))).with_children(|p| {
                    text(
                        p,
                        f,
                        format!("{}    /    BR {:.1}", roles[idx], plane_br(plane)),
                        16.,
                        ACCENT_CYAN,
                    );
                    text(p, f, plane, 23., TEXT_PRIMARY);
                    text(p, f, tips[idx], 16., TEXT_SECONDARY);
                    if let Some(spec) = registry.get(plane) {
                        let (climb, _, _) = crate::roguelike::aircraft_climb_and_dash(spec);
                        text(
                            p,
                            f,
                            format!("{}  {:.1} m/s", lang("预计爬升", "Climb"), climb),
                            15.,
                            TEXT_PRIMARY,
                        );
                    }
                    line(p);
                    text(
                        p,
                        f,
                        lang("快速出击   /   爱尔兰", "QUICK START   /   IRELAND"),
                        15.,
                        ACCENT_GOLD,
                    );
                    text(p, f, Objective::Intercept.orders(cjk), 16., TEXT_PRIMARY);
                    if let Some(perk) = preview
                        .active_event
                        .as_ref()
                        .and_then(|e| e.choices.first())
                    {
                        let name = if cjk {
                            &perk.title_zh
                        } else {
                            &perk.title_ascii
                        };
                        text(
                            p,
                            f,
                            format!("{}  {name}", lang("携带", "With")),
                            14.,
                            TEXT_SECONDARY,
                        );
                    }
                });
            });
            root.spawn((
                Node {
                    padding: UiRect::axes(px(16), px(13)),
                    ..row()
                },
                BackgroundColor(PANEL_BG),
            ))
            .with_children(|bar| {
                bar.spawn(group()).with_children(|g| {
                    text(
                        g,
                        f,
                        lang("辅助  Tab  ", "Assist  Tab  "),
                        15.,
                        TEXT_SECONDARY,
                    );
                    for (mode, name) in [
                        (PilotAssistMode::Off, lang("手动", "Manual")),
                        (PilotAssistMode::Advisor, lang("教练", "Coach")),
                        (PilotAssistMode::Autopilot, lang("代飞", "Auto")),
                    ] {
                        button(
                            g,
                            f,
                            UiAction::HangarSetAssist(mode),
                            BtnStyle::Card {
                                selected: assist == mode,
                            },
                            name,
                        );
                    }
                });
                bar.spawn(group()).with_children(|g| {
                    button(
                        g,
                        f,
                        UiAction::HangarStartCampaign,
                        BtnStyle::Secondary,
                        lang("自选补给与航线   Space", "Plan campaign   Space"),
                    );
                    button(
                        g,
                        f,
                        UiAction::QuickStart,
                        BtnStyle::Primary,
                        lang("快速出击   Enter", "Quick start   Enter"),
                    );
                });
            });
        });
}

const STOP_WIDTH_PERCENT: f32 = 7.5;
const STOP_HEIGHT: f32 = 40.;

fn map_pos(n: &MapNode) -> (f32, f32) {
    let lane = if n.col == MAP_COLUMNS - 1 {
        1
    } else {
        n.id % 3
    };
    (
        5. + 90. * n.col as f32 / (MAP_COLUMNS - 1) as f32,
        20. + 30. * lane as f32,
    )
}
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

pub(super) fn build_route_map_screen(
    commands: &mut Commands,
    run: &RoguelikeRun,
    texture: Option<&EuropeMapTexture>,
    f: &FontSource,
    cjk: bool,
) {
    let lang = |z, e| copy(cjk, z, e);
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
    let title = format!(
        "{}    /    {:02}   -   {:02}",
        lang("欧洲航线", "EUROPE"),
        chosen.col + 1,
        MAP_COLUMNS
    );
    commands.spawn(desk(BG_OVERLAY)).with_children(|root| {
        spawn_campaign_top_bar(root, run, &title, ACCENT_GOLD, f, cjk);
        root.spawn(Node {
            flex_grow: 1.,
            min_height: px(0),
            align_items: AlignItems::Stretch,
            ..row()
        })
        .with_children(|main| {
            main.spawn((
                Node {
                    flex_grow: 1.,
                    flex_basis: px(0),
                    min_width: px(0),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SpaceBetween,
                    padding: UiRect::all(px(15)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
            ))
            .with_children(|plot| {
                if let Some(tex) = texture {
                    let fill = Node {
                        position_type: PositionType::Absolute,
                        left: px(0),
                        top: px(0),
                        width: percent(100),
                        height: percent(100),
                        ..default()
                    };
                    plot.spawn((fill.clone(), ImageNode::new(tex.handle.clone())));
                    plot.spawn((
                        fill,
                        BackgroundColor(Color::srgba(0.025, 0.065, 0.105, 0.71)),
                    ));
                }
                plot.spawn(row()).with_children(|head| {
                    text(head, f, lang("出发地", "DEPARTURE"), 15., TEXT_SECONDARY);
                    text(
                        head,
                        f,
                        lang(
                            "金色虚线为所选地点的后续航线",
                            "Gold lines show the next destinations",
                        ),
                        15.,
                        ACCENT_GOLD,
                    );
                    text(head, f, lang("柏林", "BERLIN"), 15., TEXT_SECONDARY);
                });
                for n in &run.map.nodes {
                    let (x, y) = map_pos(n);
                    for &to in &n.next {
                        let (tx, ty) = map_pos(&run.map.nodes[to]);
                        let color = if n.id == id {
                            ACCENT_GOLD
                        } else if run.current_node == Some(n.id) {
                            ACCENT_CYAN
                        } else if n.cleared && run.map.nodes[to].cleared {
                            ACCENT_GREEN
                        } else {
                            Color::srgba(0.72, 0.83, 0.94, 0.36)
                        };
                        let count = if ty == y { 12 } else { 24 };
                        for step in 1..count {
                            let t = step as f32 / count as f32;
                            plot.spawn((
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: percent(x + (tx - x) * t),
                                    top: percent(y + (ty - y) * t),
                                    width: px(3),
                                    height: px(3),
                                    ..default()
                                },
                                BackgroundColor(color),
                            ));
                        }
                    }
                }
                for n in &run.map.nodes {
                    let (x, y) = map_pos(n);
                    let selected = n.id == id;
                    let reachable = reach.contains(&n.id);
                    let (bg, stroke) = node_colors(n.tier, reachable, selected, n.cleared);
                    let mut card = plot.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: percent(x - STOP_WIDTH_PERCENT / 2.),
                            top: percent(y),
                            margin: UiRect::top(px(-STOP_HEIGHT / 2.)),
                            width: percent(STOP_WIDTH_PERCENT),
                            height: px(STOP_HEIGHT),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            border: UiRect::all(px(if reachable { 2 } else { 1 })),
                            ..default()
                        },
                        BackgroundColor(bg),
                        BorderColor::all(stroke),
                    ));
                    if reachable {
                        card.insert((
                            Button,
                            UiAction::MapSelectNode(n.id),
                            BtnStyle::Node {
                                tier: n.tier,
                                reachable,
                                selected,
                                cleared: n.cleared,
                            },
                        ));
                    }
                    card.with_children(|p| {
                        let ink = if selected {
                            ACCENT_GOLD
                        } else if reachable {
                            TEXT_PRIMARY
                        } else if n.cleared {
                            ACCENT_GREEN
                        } else {
                            stroke.with_alpha(0.85)
                        };
                        text(
                            p,
                            f,
                            if n.cleared {
                                lang("完成", "OK")
                            } else {
                                badge(run, n, cjk)
                            },
                            if cjk { 16. } else { 12. },
                            ink,
                        );
                    });
                }
                let mut kits = run
                    .field_kits
                    .iter()
                    .map(|k| k.card(cjk).0)
                    .collect::<Vec<_>>()
                    .join("  /  ");
                if run.jammed_escort {
                    kits.push_str(lang("   /   已阻断王牌增援", "   /   Ace escort blocked"));
                }
                text(
                    plot,
                    f,
                    if kits.is_empty() {
                        lang(
                            "点选高亮地点查看任务，再确认前往",
                            "Select a lit node to preview, then confirm",
                        )
                        .into()
                    } else {
                        kits
                    },
                    15.,
                    TEXT_PRIMARY,
                );
            });
            main.spawn(sheet(px(316))).with_children(|p| {
                let pos = reach.iter().position(|&i| i == id).unwrap_or(0) + 1;
                text(
                    p,
                    f,
                    format!(
                        "{}    {pos} / {}      W / S",
                        lang("可选航线", "ROUTES"),
                        reach.len()
                    ),
                    15.,
                    ACCENT_GOLD,
                );
                p.spawn(row()).with_children(|heading| {
                    text(heading, f, region(chosen, cjk), 22., TEXT_PRIMARY);
                    // Keep the geographic location in the detail view. Route nodes
                    // themselves are ordered by time to keep all edges readable.
                    if let Some(tex) = texture {
                        heading
                            .spawn((
                                Node {
                                    width: px(88),
                                    height: px(52),
                                    flex_shrink: 0.,
                                    ..default()
                                },
                                ImageNode::new(tex.handle.clone()),
                            ))
                            .with_children(|map| {
                                map.spawn((
                                    Node {
                                        position_type: PositionType::Absolute,
                                        left: percent(chosen.map_x * 100. - 3.),
                                        top: percent(chosen.map_y * 100. - 5.),
                                        width: px(6),
                                        height: px(6),
                                        ..default()
                                    },
                                    BackgroundColor(ACCENT_GOLD),
                                ));
                            });
                    }
                });
                line(p);
                if let Some((goal, enc)) = run.preview_sortie(id) {
                    let title = if chosen.tier == RoomTier::Skirmish {
                        goal.label(cjk)
                    } else {
                        chosen.tier.label(cjk)
                    };
                    text(p, f, title, 19., ACCENT_CYAN);
                    text(p, f, goal.orders(cjk), 16., TEXT_PRIMARY);
                    text(p, f, foes(&enc, goal), 15., TEXT_SECONDARY);
                    let reward = match chosen.tier {
                        RoomTier::Skirmish => format!(
                            "{}   {} - {} G",
                            lang("预计收益", "Earnings"),
                            42 + enc.bonus_gold_on_win,
                            67 + enc.bonus_gold_on_win
                        ),
                        RoomTier::MiniBoss => {
                            lang("击败王牌可晋升科技等级", "Defeat the ace to advance rank").into()
                        }
                        _ => lang("最后一战", "Final battle").into(),
                    };
                    text(p, f, reward, 16., ACCENT_GOLD);
                    if chosen.tier == RoomTier::MiniBoss && run.jammed_escort {
                        text(
                            p,
                            f,
                            if cjk {
                                &enc.subtitle_zh
                            } else {
                                &enc.subtitle_ascii
                            },
                            14.,
                            ACCENT_GREEN,
                        );
                    }
                } else if run.radio_stop(chosen) {
                    text(p, f, lang("敌方电台", "Radio decoy"), 19., ACCENT_CYAN);
                    text(
                        p,
                        f,
                        lang(
                            "强攻或侦察可阻断增援，下一次王牌战少一架护航机。",
                            "Raid or scout the radio to deny the next ace one escort.",
                        ),
                        16.,
                        TEXT_PRIMARY,
                    );
                    let ready = run.gold >= 30 && run.squadron.len() > 1;
                    text(
                        p,
                        f,
                        lang("侦察需要备用机和 30 G", "Scouting needs a reserve and 30 G"),
                        15.,
                        if ready { ACCENT_GREEN } else { ACCENT_ORANGE },
                    );
                } else {
                    text(p, f, chosen.tier.label(cjk), 19., ACCENT_CYAN);
                    text(p, f, chosen.tier.briefing_intel(cjk), 15., TEXT_PRIMARY);
                }
                if !chosen.next.is_empty() {
                    line(p);
                    text(p, f, lang("后续可达", "NEXT STOPS"), 14., TEXT_SECONDARY);
                    for &j in &chosen.next {
                        let n = &run.map.nodes[j];
                        text(
                            p,
                            f,
                            format!("{}    {}", badge(run, n, cjk), region(n, cjk)),
                            15.,
                            TEXT_PRIMARY,
                        );
                    }
                }
                p.spawn(Node {
                    flex_grow: 1.,
                    ..default()
                });
                button(
                    p,
                    f,
                    UiAction::MapLaunchSelected,
                    BtnStyle::Primary,
                    if run.preview_sortie(id).is_some() {
                        lang("查看出击简报   Enter", "Briefing   Enter")
                    } else {
                        lang("前往   Enter", "Enter")
                    },
                );
            });
        });
        root.spawn((
            Node {
                padding: UiRect::axes(px(12), px(7)),
                ..row()
            },
            BackgroundColor(PANEL_BG),
        ))
        .with_children(|bar| {
            let info = if cjk { run.status_banner.as_str() } else { "" };
            text(
                bar,
                f,
                format!(
                    "{}   {}%       {info}",
                    run.player_plane,
                    run.hull_percent()
                ),
                15.,
                TEXT_SECONDARY,
            );
            button(
                bar,
                f,
                UiAction::MapReturnHangar,
                BtnStyle::Secondary,
                lang("放弃战役   Esc", "Abandon   Esc"),
            );
        });
    });
}

const APPROACHES: [(f32, f32); 3] = [(0.25, 0.), (0.75, 0.), (0.50, -45.)];
pub(super) fn choose_approach(run: &mut RoguelikeRun, i: usize) {
    if let Some(&(climb, angle)) = APPROACHES.get(i) {
        run.briefing.alt_frac = climb;
        run.briefing.azimuth_deg = angle;
    }
}
pub(super) fn build_briefing_screen(
    commands: &mut Commands,
    run: &RoguelikeRun,
    registry: &AircraftRegistry,
    f: &FontSource,
    cjk: bool,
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
    let lang = |z, e| copy(cjk, z, e);
    commands.spawn(desk(Color::NONE)).with_children(|root| {
        root.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                width: percent(100),
                padding: UiRect::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL_BG),
        ))
        .with_children(|head| {
            head.spawn(row()).with_children(|r| {
                text(r, f, run.objective.label(cjk), 22., ACCENT_GOLD);
                text(r, f, run.objective.orders(cjk), 17., TEXT_PRIMARY);
                r.spawn(group()).with_children(|g| {
                    if can_back {
                        button(
                            g,
                            f,
                            UiAction::BriefingBack,
                            BtnStyle::Secondary,
                            lang("重选航线   Esc", "Routes   Esc"),
                        );
                    }
                    spawn_tech_tree_button(g, run, f, cjk);
                });
            });
            line(head);
            head.spawn(Node {
                width: percent(100),
                flex_wrap: FlexWrap::Wrap,
                column_gap: px(6),
                row_gap: px(6),
                ..default()
            })
            .with_children(|list| {
                for (i, plane) in run.squadron.iter().enumerate() {
                    let hotkey = if i < 9 {
                        format!("[{}]  ", i + 1)
                    } else {
                        String::new()
                    };
                    let name = format!(
                        "{hotkey}{}   {}%",
                        plane.plane_name,
                        plane.hull_percent(&run.buffs)
                    );
                    button(
                        list,
                        f,
                        UiAction::BriefingSelectSquadron(i),
                        BtnStyle::Card {
                            selected: i == run.active_aircraft_idx,
                        },
                        name,
                    );
                }
            });
            head.spawn(row()).with_children(|r| {
                text(
                    r,
                    f,
                    format!(
                        "{}    {}",
                        lang("敌机", "Hostiles"),
                        foes(enc, run.objective)
                    ),
                    15.,
                    ACCENT_ORANGE,
                );
                if enc.tier == RoomTier::MiniBoss
                    && let Some(grant) = run.ace_reward()
                {
                    let bonus = if let Some(t) = grant.fallback_upgraded_tier {
                        format!("{} +1   (T{t})", lang("整备", "Tier"))
                    } else {
                        grant.granted_plane.to_owned()
                    };
                    text(
                        r,
                        f,
                        format!("{}    {bonus}", lang("胜利获得", "Reward")),
                        15.,
                        ACCENT_GREEN,
                    );
                } else if let Some(lead) = env.enemies.first() {
                    let intent = if cjk {
                        lead.ai_intent_zh
                    } else {
                        lead.ai_intent_ascii
                    };
                    text(
                        r,
                        f,
                        format!(
                            "{}  {intent}     {}  {:.0} / {:.0} m/s",
                            lang("预计", "Forecast"),
                            lang("爬升  我 / 敌", "Climb  Us / Lead"),
                            env.player_vy_max_mps,
                            lead.vy_max_mps
                        ),
                        15.,
                        TEXT_SECONDARY,
                    );
                }
            });
        });
        root.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(10),
                width: percent(100),
                padding: UiRect::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL_BG),
        ))
        .with_children(|base| {
            base.spawn(row()).with_children(|r| {
                text(
                    r,
                    f,
                    format!(
                        "{}   {:.0} m     {:.0} km/h     {}  {:.1} km",
                        lang("入场", "Entry"),
                        env.player_pos.y,
                        env.entry_speed_mps * 3.6,
                        lang("间距", "Range"),
                        env.standoff_dist_m / 1000.
                    ),
                    17.,
                    TEXT_PRIMARY,
                );
                text(
                    r,
                    f,
                    format!(
                        "{}  {:+.0} m    /    {:+.0} km/h    /    {} {:+.0} m",
                        lang("相对敌方长机", "vs lead"),
                        env.alt_advantage_m,
                        env.speed_advantage_mps * 3.6,
                        lang("能量差", "Energy"),
                        env.energy_advantage_m
                    ),
                    16.,
                    ACCENT_CYAN,
                );
            });
            base.spawn(row()).with_children(|r| {
                let labels = [
                    lang("Z   高速切入", "Z   Dash"),
                    lang("X   抢占高度", "X   Climb"),
                    lang("C   侧翼接近", "C   Flank"),
                ];
                for (i, &(alt_frac, azimuth_deg)) in APPROACHES.iter().enumerate() {
                    let selected = (plan.alt_frac, plan.azimuth_deg) == (alt_frac, azimuth_deg);
                    let e = evaluate(crate::roguelike::BriefingPlan {
                        alt_frac,
                        azimuth_deg,
                        ..plan
                    });
                    r.spawn((
                        Button,
                        Node {
                            flex_grow: 1.,
                            flex_basis: px(0),
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::axes(px(14), px(9)),
                            row_gap: px(3),
                            border: UiRect::all(px(1)),
                            ..default()
                        },
                        BackgroundColor(CARD_BG),
                        BorderColor::all(BORDER_SUBTLE),
                        UiAction::Approach(i),
                        BtnStyle::Card { selected },
                    ))
                    .with_children(|b| {
                        text(
                            b,
                            f,
                            labels[i],
                            16.,
                            if selected { ACCENT_GOLD } else { TEXT_PRIMARY },
                        );
                        text(
                            b,
                            f,
                            format!(
                                "{:.0} m    /    {:.0} km/h    /    {:.1} km",
                                e.player_pos.y,
                                e.entry_speed_mps * 3.6,
                                e.standoff_dist_m / 1000.
                            ),
                            14.,
                            TEXT_SECONDARY,
                        );
                    });
                }
                button(
                    r,
                    f,
                    UiAction::BriefingLaunch,
                    BtnStyle::Primary,
                    lang("确认出击    Enter", "Launch    Enter"),
                );
            });
            text(
                base,
                f,
                format!(
                    "W / S   {} {:.0}%       A / D   {} {:+.0}°       Q / E   {}",
                    lang("爬升", "Climb"),
                    plan.alt_frac * 100.,
                    lang("航向", "Heading"),
                    plan.azimuth_deg,
                    lang("旋转视角", "Orbit view")
                ),
                14.,
                TEXT_SECONDARY,
            );
        });
    });
}

pub(super) fn build_spoils(
    root: &mut ChildSpawnerCommands,
    run: &RoguelikeRun,
    registry: &AircraftRegistry,
    f: &FontSource,
    cjk: bool,
) {
    let lang = |z, e| copy(cjk, z, e);
    spawn_campaign_top_bar(
        root,
        run,
        lang("选择一项补给", "CHOOSE ONE REWARD"),
        ACCENT_GOLD,
        f,
        cjk,
    );
    root.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            width: percent(100),
            padding: UiRect::all(px(20)),
            row_gap: px(16),
            ..default()
        },
        BackgroundColor(PANEL_BG),
    ))
    .with_children(|panel| {
        panel.spawn(row()).with_children(|r| {
            let caption = if run.field_offer.is_some() {
                format!(
                    "{}   +{} G",
                    lang("任务完成", "Mission complete"),
                    run.last_gold_earned
                )
            } else {
                lang("可用战机", "Aircraft available").into()
            };
            text(r, f, caption, 21., ACCENT_GREEN);
            text(
                r,
                f,
                format!(
                    "{}     {}    {}%",
                    run.player_plane,
                    lang("当前耐久", "Integrity"),
                    run.hull_percent()
                ),
                16.,
                TEXT_PRIMARY,
            );
        });
        if !run.reward_choices.is_empty() {
            panel
                .spawn(Node {
                    align_items: AlignItems::Stretch,
                    ..row()
                })
                .with_children(|r| {
                    for (i, offer) in run.reward_choices.iter().enumerate() {
                        let selected = i == run.selected_reward_idx;
                        r.spawn((
                            Button,
                            Node {
                                flex_direction: FlexDirection::Column,
                                flex_grow: 1.,
                                flex_basis: px(0),
                                padding: UiRect::all(px(14)),
                                row_gap: px(8),
                                border: UiRect::all(px(1)),
                                ..default()
                            },
                            BackgroundColor(CARD_BG),
                            BorderColor::all(BORDER_SUBTLE),
                            UiAction::ClaimDropPlane(i),
                            BtnStyle::Card { selected },
                        ))
                        .with_children(|b| {
                            let kind = match offer.origin {
                                DropOrigin::SameLineNext => lang("同线晋升", "Successor"),
                                DropOrigin::ParallelLine => lang("平行机型", "Alternate"),
                            };
                            text(
                                b,
                                f,
                                format!(
                                    "[{}]   {kind} {:02}   /   {}   /   BR {:.1}",
                                    i + 1,
                                    offer.line_idx + 1,
                                    planes::rank_label(offer.tech_rank, cjk),
                                    offer.br
                                ),
                                15.,
                                ACCENT_CYAN,
                            );
                            text(
                                b,
                                f,
                                offer.plane_name,
                                22.,
                                rarity_color(plane_rarity(offer.plane_name)),
                            );
                            if let Some(spec) = registry.get(offer.plane_name) {
                                let (climb, dash, _) =
                                    crate::roguelike::aircraft_climb_and_dash(spec);
                                text(
                                    b,
                                    f,
                                    format!(
                                        "{}   {:.1} m/s     {}   {:.0} km/h",
                                        lang("爬升", "Climb"),
                                        climb,
                                        lang("冲刺", "Dash"),
                                        dash * 3.6
                                    ),
                                    15.,
                                    TEXT_PRIMARY,
                                );
                            }
                            let brief = tactical_brief(offer.plane_name);
                            text(
                                b,
                                f,
                                if cjk {
                                    brief.tactics_zh.trim_start_matches("推荐打法: ")
                                } else {
                                    brief.tactics_ascii
                                },
                                15.,
                                TEXT_SECONDARY,
                            );
                        });
                    }
                });
        }
        if let Some(kit) = run.field_offer {
            let (name, detail) = kit.card(cjk);
            panel
                .spawn((
                    Button,
                    Node {
                        padding: UiRect::all(px(15)),
                        border: UiRect::left(px(3)),
                        ..row()
                    },
                    BackgroundColor(CARD_BG),
                    BorderColor::all(BORDER_SUBTLE),
                    UiAction::ClaimKit,
                    BtnStyle::Secondary,
                ))
                .with_children(|r| {
                    text(r, f, format!("[K]    {name}"), 19., ACCENT_GOLD);
                    text(r, f, detail, 16., TEXT_PRIMARY);
                    text(
                        r,
                        f,
                        lang("全中队  /  本局有效", "Squadron  /  This run"),
                        15.,
                        ACCENT_CYAN,
                    );
                });
        }
    });
    root.spawn((
        Node {
            padding: UiRect::axes(px(14), px(10)),
            ..row()
        },
        BackgroundColor(PANEL_BG),
    ))
    .with_children(|bar| {
        text(
            bar,
            f,
            lang(
                "战损保留，到维修机库可修复一架战机。",
                "Damage persists. Repair at a hangar.",
            ),
            16.,
            TEXT_SECONDARY,
        );
        button(
            bar,
            f,
            UiAction::SkipDropPlane,
            BtnStyle::Secondary,
            lang("[4]   回收备件    +20 G", "[4]    Salvage    +20 G"),
        );
    });
}

pub(super) fn confirm_dialog(
    commands: &mut Commands,
    run: &RoguelikeRun,
    action: ConfirmAction,
    f: &FontSource,
    cjk: bool,
) {
    let lang = |z, e| copy(cjk, z, e);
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
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(100),
            BackgroundColor(BG_OVERLAY_LIGHT),
            RoguelikeUiRoot,
        ))
        .with_children(|root| {
            root.spawn(sheet(px(440))).with_children(|p| {
                text(p, f, title, 22., ACCENT_GOLD);
                text(p, f, details, 17., TEXT_PRIMARY);
                p.spawn(row()).with_children(|r| {
                    button(
                        r,
                        f,
                        UiAction::Cancel,
                        BtnStyle::Secondary,
                        lang("取消    Esc", "Cancel   Esc"),
                    );
                    button(
                        r,
                        f,
                        UiAction::Confirm,
                        BtnStyle::Danger,
                        lang("确认    Enter", "Confirm   Enter"),
                    );
                });
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roguelike::SectorMap;

    #[test]
    fn route_buttons_stay_in_bounds_and_do_not_intersect() {
        // Check the minimum usable plot. Larger canvas heights only increase
        // vertical clearance, and horizontal geometry is purely proportional.
        let plot = Vec2::new(800., 400.);
        let area = Rect::from_corners(Vec2::ZERO, plot);
        let size = Vec2::new(plot.x * STOP_WIDTH_PERCENT / 100., STOP_HEIGHT);
        for seed in (1..20_000u64).step_by(2) {
            let map = SectorMap::generate(seed);
            let mut bounds = Vec::<Rect>::with_capacity(map.nodes.len());
            for stop in &map.nodes {
                let (x, y) = map_pos(stop);
                let rect = Rect::from_center_size(Vec2::new(x, y) * plot / 100., size);
                assert!(area.contains(rect.min) && area.contains(rect.max));
                assert!(
                    bounds.iter().all(|b| b.intersect(rect).is_empty()),
                    "overlap in seed {seed}"
                );
                bounds.push(rect);
            }
        }
    }
}
