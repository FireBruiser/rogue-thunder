//! The same stationery drives the hangar, campaign and overlay controls.
use super::*;
use air_art::{Stationery, painting};
use bevy::ui::widget::NodeImageMode;

pub(crate) fn at(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: percent(x),
        top: percent(y),
        width: percent(w),
        height: percent(h),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}
// Keep the artwork and navigation edge-to-edge. Center only the content
// that shares a coordinate system (including its pointer targets).
pub(crate) fn inset(
    p: &mut ChildSpawnerCommands,
    scale: f32,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) {
    p.spawn((
        at(0., 0., 100., 100.),
        UiTransform::from_scale(Vec2::splat(scale)),
    ))
    .with_children(content);
}

pub(crate) fn back_slot() -> Node {
    at(83.6, 2., 12.4, 6.)
}
pub(super) fn primary_slot() -> Node {
    at(77., 92., 19., 6.5)
}
pub(super) fn secondary_slot() -> Node {
    at(61., 92., 15., 6.5)
}

pub(crate) fn sprite(handle: &Handle<Image>, color: Color) -> ImageNode {
    ImageNode {
        image: handle.clone(),
        image_mode: NodeImageMode::Stretch,
        color,
        ..default()
    }
}
pub(crate) fn block(p: &mut ChildSpawnerCommands, n: Node, color: Color) {
    p.spawn((n, BackgroundColor(color)));
}
// Mixed Latin variant codes and CJK names need different advances. Leave room
// for the italic overhang at the edge of a card, even for long export variants.
pub(crate) fn name_size(text: &str, width: f32, size: f32) -> f32 {
    let units: f32 = text.chars().map(|c| match c {
        ' ' | '-' | '.' | '/' => 0.34,
        'I' | 'i' | 'l' => 0.32,
        'W' | 'M' => 0.93,
        c if c.is_ascii() => 0.65,
        _ => 1.02,
    }).sum();
    size.min(width / (units + 0.35))
}
fn label(
    p: &mut ChildSpawnerCommands,
    font: &FontSource,
    text: impl Into<String>,
    size: f32,
    color: Color,
) {
    p.spawn((
        Text::new(text),
        TextFont {
            font: font.clone(),
            font_size: FontSize::Vw(size),
            ..default()
        },
        TextColor(color),
        TextLayout::no_wrap(),
    ));
}
pub(crate) fn left(
    p: &mut ChildSpawnerCommands,
    n: Node,
    font: &FontSource,
    text: impl Into<String>,
    size: f32,
    color: Color,
) {
    p.spawn(Node {
        justify_content: JustifyContent::FlexStart,
        ..n
    })
    .with_children(|b| {
        b.spawn((
            Text::new(text),
            TextFont {
                font: font.clone(),
                font_size: FontSize::Vw(size),
                ..default()
            },
            TextColor(color),
        ));
    });
}
pub(crate) fn centered(
    p: &mut ChildSpawnerCommands,
    n: Node,
    font: &FontSource,
    text: impl Into<String>,
    size: f32,
    color: Color,
) {
    p.spawn(n)
        .with_children(|b| label(b, font, text, size, color));
}
pub(super) fn key(p: &mut ChildSpawnerCommands, font: &FontSource, text: &str, color: Color) {
    p.spawn((
        Node {
            padding: UiRect::axes(vw(0.48), vh(0.19)),
            border: UiRect::all(vw(0.1)),
            margin: UiRect::left(vw(0.72)),
            border_radius: BorderRadius::all(vw(0.3)),
            ..default()
        },
        BorderColor::all(color),
    ))
    .with_children(|b| label(b, font, text, 1.02, color));
}
#[derive(Component)]
pub(crate) struct Tint(pub Color);
pub(super) fn focus(
    buttons: Query<(&Tint, &Interaction, &Children), (With<campaign::NavButton>, Changed<Interaction>)>,
    mut icons: Query<&mut Node, With<campaign::NavIcon>>,
) {
    for (base, state, children) in &buttons {
        let highlighted = *state != Interaction::None || base.0 == RED;
        for child in children.iter() {
            if let Ok(mut icon) = icons.get_mut(child) {
                icon.display = if highlighted { Display::Flex } else { Display::None };
            }
        }
    }
}
pub(crate) struct Desk<'a> {
    pub art: &'a Stationery,
    pub font: &'a FontSource,
    pub bold: &'a FontSource,
    pub model: &'a FontSource,
    pub cjk: bool,
    pub maps: bool,
    pub panel: Option<Panel>,
}
impl<'a> Desk<'a> {
    pub fn new(art: &'a Stationery, font: &'a FontSource, cjk: bool) -> Self {
        Self {
            art,
            font,
            cjk,
            maps: true,
            panel: None,
            bold: art.bold.as_ref().unwrap_or(font),
            model: art.model.as_ref().unwrap_or(font),
        }
    }
    pub fn lang<'b>(&self, zh: &'b str, en: &'b str) -> &'b str {
        if self.cjk { zh } else { en }
    }
    pub fn part(&self, part: crate::damage::AircraftPart) -> &'static str {
        self.lang(
            ["机身", "左翼", "右翼", "发动机", "尾翼", "飞行员"][part.index()],
            part.label(),
        )
    }
    pub fn plane<'b>(&self, id: &'b str) -> &'b str {
        planes::display_name(id, self.cjk)
    }
    pub fn plane_font(&self) -> &'a FontSource {
        if self.cjk { self.bold } else { self.model }
    }
    pub fn scene(&self, p: &mut ChildSpawnerCommands, index: usize, dim: f32) {
        p.spawn((at(0., 0., 100., 100.), self.art.scene(index)));
        block(p, at(0., 0., 100., 100.), INK.with_alpha(dim));
    }
    pub fn veil(&self, p: &mut ChildSpawnerCommands, width: f32) {
        p.spawn((at(0., 0., width, 100.), sprite(&self.art.veil, INK)));
    }
    pub fn heading(&self, p: &mut ChildSpawnerCommands, title: &str, subtitle: &str) {
        block(p, at(0., 0., 100., 10.), PANEL_BG);
        p.spawn((
            at(3.6, 1.4, 10.4, 7.2),
            sprite(&self.art.title, Color::WHITE),
        ));
        p.spawn((at(14.8, 1.6, 0.43, 6.8), sprite(&self.art.tab, RED)));
        left(
            p,
            at(16.45, 0.75, 28., 5.7),
            self.bold,
            title,
            if self.cjk { 2.08 } else { 1.8 },
            PAPER,
        );
        left(
            p,
            at(16.55, 6.1, 28., 2.7),
            self.model,
            subtitle,
            1.01,
            ACCENT_GOLD,
        );
    }
    pub fn header(&self, p: &mut ChildSpawnerCommands, run: &RoguelikeRun, title: &str, en: &str) {
        self.heading(p, self.lang(title, en), if self.cjk { en } else { "EUROPEAN CAMPAIGN" });
        campaign::bar(p, run, self);
    }
    pub fn base(&self, p: &mut ChildSpawnerCommands, caption: impl Into<String>) {
        block(p, at(0., 90.6, 100., 9.4), INK);
        p.spawn((at(-2., 90.17, 34., 0.72), sprite(&self.art.brush, RED)));
        left(p, at(4., 91., 70., 8.5), self.font, caption, 1.1, PAPER);
    }
    pub fn tab(
        &self,
        p: &mut ChildSpawnerCommands,
        n: Node,
        action: impl Component,
        caption: impl Into<String>,
        shortcut: &str,
        primary: bool,
    ) {
        let color = if primary { RED } else { INK };
        p.spawn((Button, n, action, sprite(&self.art.tab, color), Tint(color)))
            .with_children(|b| {
                if !primary {
                    b.spawn((at(0., 0., 100., 100.), sprite(&self.art.outline, PAPER)));
                }
                label(
                    b,
                    self.bold,
                    caption,
                    if primary && !shortcut.is_empty() { 1.4 } else { 1.2 },
                    PAPER,
                );
                if !shortcut.is_empty() {
                    key(b, self.bold, shortcut, PAPER);
                }
            });
    }
    pub fn row(
        &self,
        p: &mut ChildSpawnerCommands,
        n: Node,
        action: impl Component,
        selected: bool,
        caption: impl Into<String>,
        size: f32,
    ) {
        let bg = if selected { RED } else { Color::NONE };
        p.spawn((Button, n, action, Tint(bg), sprite(&self.art.brush, bg)))
            .with_children(|b| {
                block(b, at(9., 99., 80., 1.4), BORDER_SUBTLE);
                left(b, at(12., 0., 79., 100.), self.bold, caption, size, PAPER);
            });
    }
    pub(super) fn primary(
        &self,
        p: &mut ChildSpawnerCommands,
        action: UiAction,
        caption: &str,
        shortcut: &str,
    ) {
        self.tab(p, primary_slot(), action, caption, shortcut, true);
    }
}

pub(super) fn ready_room(
    p: &mut ChildSpawnerCommands,
    run: &RoguelikeRun,
    assist: PilotAssistMode,
    d: &Desk,
) {
    let chosen = STARTER_PLANES
        .iter()
        .position(|&n| n == run.player_plane)
        .unwrap_or(0);
    let a = d.art;
    a.hangar(p, chosen);
    p.spawn((at(0., 81., 100., 19.), sprite(&a.wash, Color::WHITE)));
    p.spawn((at(4.25, 3.8, 24., 16.55), sprite(&a.title, Color::WHITE)));
    for x in [4.9, 19.25] {
        block(p, at(x, 22.75, 5.15, 0.28), PAPER);
    }
    centered(
        p,
        at(10.3, 20.7, 8.7, 4.3),
        d.bold,
        d.lang("欧洲战役", "EUROPE"),
        1.68,
        PAPER,
    );
    p.spawn(at(3.8, 29., 6.2, 3.7)).with_children(|group| {
        for k in ["W", "S"] {
            key(group, d.model, k, PAPER);
        }
    });
    for (i, &name) in STARTER_PLANES.iter().enumerate() {
        let y = 35. + i as f32 * 7.25;
        let bg = if i == chosen { RED } else { Color::NONE };
        p.spawn((
            Button,
            at(1.75, y, 25.8, 7.25),
            sprite(&a.brush, bg),
            Tint(bg),
            UiAction::HangarSelectPlane(i),
        ))
        .with_children(|b| {
            block(b, at(10.5, 98.8, 81., 1.65), PAPER.with_alpha(0.6));
            b.spawn((at(10.8, 29., 17.5, 42.), sprite(&a.silhouettes[i], PAPER)));
            let nation = crate::roguelike::plane_nation(name);
            left(
                b,
                at(33., 0., 16., 99.),
                d.bold,
                d.lang(
                    planes::nation_short_zh(nation),
                    ["US", "DE", "JP", "UK", "SU"][i],
                ),
                1.48,
                PAPER,
            );
            left(
                b,
                at(49., 0., 48., 99.),
                d.plane_font(),
                d.plane(name),
                if d.cjk {
                    name_size(d.plane(name), 11.95, 1.5)
                } else if a.model.is_none() {
                    1.28
                } else if name.len() > 13 {
                    1.4
                } else {
                    1.62
                },
                PAPER,
            );
        });
    }
    campaign::bar(p, run, d);
    inset(p, 0.86, |p| crate::audio::bgm::controls(p, a, 29.8, 94.8));
    p.spawn(at(3., 89.45, 4., 5.9))
        .with_children(|b| key(b, d.bold, "Tab", PAPER));
    for (i, (mode, title)) in [
        (PilotAssistMode::Off, d.lang("手动", "Manual")),
        (PilotAssistMode::Advisor, d.lang("教练", "Coach")),
        (PilotAssistMode::Autopilot, d.lang("代飞", "Auto")),
    ]
    .into_iter()
    .enumerate()
    {
        let bg = if mode == assist { RED } else { INK };
        p.spawn((
            Button,
            at(7.7 + i as f32 * 5.7, 89.45, 6.25, 5.9),
            UiAction::HangarSetAssist(mode),
            sprite(&a.tab, bg),
            Tint(bg),
        ))
        .with_children(|b| {
            if bg == INK {
                b.spawn((at(0., 0., 100., 100.), sprite(&a.outline, PAPER)));
            }
            label(b, d.bold, title, if d.cjk { 1.42 } else { 1.1 }, PAPER);
        });
    }
    p.spawn((
        Button,
        at(78.6, 88.4, 17.4, 8.),
        sprite(&a.tab, RED),
        Tint(RED),
        UiAction::HangarStartCampaign,
    ))
    .with_children(|b| {
        b.spawn((
            Node {
                width: vw(2.4),
                height: vh(2.9),
                margin: UiRect::right(vw(0.85)),
                ..default()
            },
            sprite(&a.bolt, PAPER),
        ));
        label(
            b,
            d.bold,
            d.lang("出击", "SORTIE"),
            if d.cjk { 2.25 } else { 1.75 },
            PAPER,
        );
        key(b, d.bold, "Enter", PAPER);
    });
}

pub(super) fn event(p: &mut ChildSpawnerCommands, run: &RoguelikeRun, d: &Desk) {
    let Some(evt) = &run.active_event else { return };
    if run.phase == RunPhase::OpeningEvent {
        reward_ui::opening(p,run,d);
        return;
    }
    d.scene(p, 0, 0.06);
    d.veil(p, 66.);
    d.header(p, run, "前线事件", "ENCOUNTER");
    inset(p, 0.86, |p| {
        left(
            p,
            at(3., 16., 46., 5.),
            d.bold,
            evt.tone.badge(d.cjk),
            1.23,
            ACCENT_GOLD,
        );
        left(
            p,
            at(3., 21., 50., 7.),
            d.bold,
            d.lang(&evt.title_zh, &evt.title_ascii),
            if d.cjk { 2.25 } else { 1.8 },
            PAPER,
        );
        left(
            p,
            at(3., 28., 45., 12.),
            d.font,
            d.lang(&evt.narrative_zh, &evt.narrative_ascii),
            1.21,
            PAPER,
        );
        let selected_perk = match run.pending_reward {
            Some(RewardChoice::Event(i)) => evt.choices.get(i).and_then(|c| c.preview_perk()),
            _ => None,
        };
        if let Some(perk) = selected_perk.or_else(|| evt.choices.iter().find_map(|c| c.preview_perk()))
        {
            reward_ui::event_print(p, d, perk);
        }
        for (i, c) in evt.choices.iter().enumerate() {
            let blocked = run.event_choice_blocked_reason(i, d.cjk);
            let chosen = blocked.is_none() && run.pending_reward == Some(RewardChoice::Event(i));
            let (bg, fg) = if blocked.is_some() {
                (SHADE, TEXT_MUTED)
            } else if chosen {
                (RED, PAPER)
            } else if c.is_blue {
                (Color::srgb_u8(24, 62, 74), PAPER)
            } else {
                (PAPER, INK)
            };
            let step = 45.3 / evt.choices.len().max(3) as f32;
            let pos = at(1.7, 42. + i as f32 * step, 49.7, step - 0.8);
            let mut row = p.spawn((Button, pos, sprite(&d.art.tab, bg)));
            if blocked.is_none() {
                row.insert((UiAction::SelectReward(RewardChoice::Event(i)), Tint(bg)));
            }
            row.with_children(|b| {
                let title = d.lang(&c.title_zh, &c.title_ascii);
                let details = d.lang(&c.effect_zh, &c.effect_ascii);
                left(
                    b,
                    at(9., 0., 9., 100.),
                    if chosen || blocked.is_some() { d.bold } else { d.model },
                    if let Some(reason) = blocked {
                        reason.into()
                    } else if chosen {
                        d.lang("已选", "Pick").into()
                    } else {
                        format!("0{}", i + 1)
                    },
                    if chosen || blocked.is_some() { 1.15 } else { 2.3 },
                    if c.is_blue && !chosen && blocked.is_none() { ACCENT_GOLD } else { fg },
                );
                let prefix = if c.is_blue {
                    d.lang("★联动  /  ", "* LINK  /  ")
                } else if c.is_risky {
                    d.lang("风险  /  ", "RISK  /  ")
                } else {
                    ""
                };
                let title_text = format!("{prefix}{title}");
                left(
                    b,
                    at(18., 6., 74., 40.),
                    d.bold,
                    &title_text,
                    name_size(&title_text, 35., 1.25),
                    if c.is_blue && !chosen && blocked.is_none() { ACCENT_GOLD } else { fg },
                );
                left(b, at(18., 44., 74., 48.), d.font, details, name_size(details, 38., 1.05), fg);
            });
        }
    });
    reward_ui::event_footer(p, run, d);
}
#[derive(Component)]
pub(super) struct Inspect(&'static str);
#[derive(Component)]
pub(super) struct Caption;
#[derive(Component)]
pub(super) struct PreviewMeta;
#[derive(Component)]
pub(super) struct Preview;

fn preview_meta_text(pid: &'static str, cjk: bool) -> String {
    let br = plane_br(pid);
    let wr = planes::wt_rank(pid);
    let rlbl = planes::rank_label(wr, cjk);
    let desc = planes::find(pid).map_or("", |p| if cjk { p.description_zh } else { p.description });
    if cjk {
        let nation = planes::nation_short_zh(crate::roguelike::plane_nation(pid));
        let kind = if planes::is_jet(pid) { "喷气 / 火箭" } else { "螺旋桨" };
        format!("{nation}  /  {rlbl}  /  BR {br:.1}  /  {kind}\n{desc}")
    } else {
        format!("{pid}  |  {rlbl}  BR {br:.1}\n{desc}")
    }
}

/// Inspecting a technology never modifies the roster or combat state; clicking "Fly Now" launches it!
pub(super) fn inspect(
    buttons: Query<(&Interaction, &Inspect), Changed<Interaction>>,
    font: Option<Res<NameplateFont>>,
    mut overlay: ResMut<OverlayState>,
    mut preview: Query<&mut air_art::Print, With<Preview>>,
    mut caption: Query<(&mut Text, &mut TextFont), (With<Caption>, Without<PreviewMeta>)>,
    mut meta: Query<&mut Text, (With<PreviewMeta>, Without<Caption>)>,
    mut cards: Query<(&Inspect, &mut paint::KeyFocus, &mut BorderColor)>,
) {
    let cjk = font.as_deref().is_some_and(|f| f.supports_cjk);
    for (interaction, item) in &buttons {
        if *interaction == Interaction::None {
            continue;
        }
        overlay.tree_preview = Some(item.0);
        if let Ok(mut pic) = preview.single_mut() {
            if pic.0 == item.0 {
                continue;
            }
            pic.0 = item.0;
            if let Ok((mut text, mut face)) = caption.single_mut() {
                **text = planes::display_name(item.0, cjk).to_owned();
                face.font_size = FontSize::Vw(name_size(&text.0, 24., 1.85));
            }
            if let Ok(mut mtext) = meta.single_mut() {
                **mtext = preview_meta_text(item.0, cjk);
            }
            for (id, mut focus, mut edge) in &mut cards {
                let selected = id.0 == item.0;
                focus.0 = selected;
                *edge = BorderColor::all(if selected { PAPER } else { BORDER_SUBTLE });
            }
        }
    }
}

pub(super) fn tree(
    commands: &mut Commands,
    run: &RoguelikeRun,
    tree_era: usize,
    tree_preview: Option<&'static str>,
    d: &Desk,
) {
    let lines = planes::nation_tech_lines(run.nation);
    let starter = planes::find(&run.player_plane).map_or(STARTER_PLANES[0], |m| m.id);
    let preview_id = tree_preview
        .filter(|pid| planes::find(pid).is_some_and(|p| p.nation == run.nation))
        .unwrap_or(starter);
    let next = run.next_unowned_on_line(starter, 3);
    let lang = |z, e| d.lang(z, e);
    let max_rank = lines
        .iter()
        .flat_map(|l| l.planes.iter().map(|&(_, r)| r))
        .max()
        .unwrap_or(3);
    let multi_era = lines.len() > 3 || max_rank > 3;

    commands
        .spawn((
            at(0., 0., 100., 100.),
            BackgroundColor(INK),
            GlobalZIndex(26),
            RoguelikeUiRoot,
        ))
        .with_children(|root| {
            d.scene(root, 1, 0.72);
            d.heading(root, lang("科技树", "TECH TREE"), "RESEARCH");
            let total_nation = planes::planes_in_nation(run.nation).len();
            left(
                root,
                at(43., 1.75, 38., 6.5),
                d.bold,
                format!(
                    "{} ({total_nation} {})   /   {}",
                    lang(planes::nation_label_zh(run.nation), run.nation),
                    lang("架", "AC"),
                    planes::rank_label(run.unlocked_tech_rank, d.cjk)
                ),
                1.26,
                PAPER,
            );
            d.tab(
                root,
                back_slot(),
                UiAction::ToggleTechTree,
                lang("返回", "Back"),
                "Esc",
                true,
            );

            if multi_era {
                d.base(
                    root,
                    lang(
                        "1-4 或 A/D 切换时代页签    悬停/点击任意战机查看档案    Enter 或点击按钮立即试飞    Esc 返回",
                        "1-4 or A/D: switch era    Hover/click aircraft to inspect    Enter: fly now    Esc: back",
                    ),
                );
            }

            inset(root, 0.935, |root| {
                // Right-hand Preview & One-Click Fly Panel!
                let (pv_x, pv_w, tree_w) = if multi_era {
                    (72.5, 26.0, 68.5)
                } else {
                    (61.0, 36.8, 54.0)
                };
                block(root, at(pv_x, 19.5, pv_w, 67.0), PANEL_BG);
                root.spawn((at(pv_x + 0.6, 20.5, pv_w - 1.2, 29.0), painting(preview_id), Preview));
                block(root, at(pv_x, 50.0, pv_w, 0.55), RED);
                root.spawn(at(pv_x + 0.8, 51.2, pv_w - 1.6, 7.2)).with_children(|p| {
                    p.spawn((
                        Text::new(d.plane(preview_id)),
                        Caption,
                        TextFont {
                            font: d.plane_font().clone(),
                            font_size: FontSize::Vw(name_size(d.plane(preview_id), pv_w - 2., if multi_era { 1.85 } else { 2.4 })),
                            ..default()
                        },
                        TextLayout::no_wrap(),
                        TextColor(PAPER),
                    ));
                });
                root.spawn(Node {
                    justify_content: JustifyContent::FlexStart,
                    align_items: AlignItems::FlexStart,
                    ..at(pv_x + 1.0, 58.6, pv_w - 2.0, 17.5)
                })
                .with_children(|p| {
                    p.spawn((
                        Text::new(preview_meta_text(preview_id, d.cjk)),
                        PreviewMeta,
                        TextFont {
                            font: d.font.clone(),
                            font_size: FontSize::Vw(if multi_era { 0.96 } else { 1.12 }),
                            ..default()
                        },
                        TextColor(TEXT_SECONDARY),
                    ));
                });
                d.tab(
                    root,
                    at(pv_x + 1.2, 77.2, pv_w - 2.4, 7.6),
                    UiAction::TreeFlySelected,
                    lang("立即驾驶试飞", "Fly Now"),
                    "Enter",
                    true,
                );

                if multi_era {
                    // 4 Era/Rank tabs for full 5-line × 9-rank Soviet Tech Tree!
                    let eras: [(&str, &str, std::ops::RangeInclusive<u8>); 4] = [
                        ("1  早期螺旋桨 I-II级", "1  Early Props I-II", 1..=2),
                        ("2  二战主力 III级", "2  Late Props III", 3..=3),
                        ("3  早期喷气 IV-VI级", "3  Early Jets IV-VI", 4..=6),
                        ("4  现代超音速 VII-IX级", "4  Modern Jets VII-IX", 7..=9),
                    ];
                    let cur_era = tree_era.min(eras.len() - 1);
                    for (ei, (zh, en, _)) in eras.iter().enumerate() {
                        let active_tab = ei == cur_era;
                        let tw = tree_w / 4.0 - 0.6;
                        let tx = 2.5 + ei as f32 * (tree_w / 4.0);
                        d.tab(
                            root,
                            at(tx, 14.0, tw, 4.6),
                            UiAction::TreeSetEra(ei),
                            lang(zh, en),
                            "",
                            active_tab,
                        );
                    }

                    let range = eras[cur_era].2.clone();
                    let col_w = tree_w / lines.len() as f32;
                    for (i, line) in lines.iter().enumerate() {
                        let x = 2.5 + col_w * i as f32;
                        centered(
                            root,
                            at(x, 19.2, col_w - 0.6, 3.8),
                            d.bold,
                            lang(line.name_zh, line.name_ascii),
                            0.96,
                            ACCENT_GOLD,
                        );
                        let nodes: Vec<&(&'static str, u8)> = line
                            .planes
                            .iter()
                            .filter(|(_, r)| range.contains(r))
                            .collect();
                        if nodes.is_empty() {
                            centered(
                                root,
                                at(x, 32.0, col_w - 0.6, 5.0),
                                d.font,
                                lang("本时期无机型", "None in era"),
                                0.85,
                                TEXT_MUTED,
                            );
                            continue;
                        }
                        // End above the footer so the final variant stays readable.
                        let area_h = 64.6_f32;
                        let card_h = (area_h / nodes.len() as f32).min(9.5);
                        for (j, &&(pid, tr)) in nodes.iter().enumerate() {
                            let active = preview_id == pid;
                            let owned = run.squadron.iter().any(|a| a.plane_name == pid);
                            let wr = planes::wt_rank(pid);
                            let y = 23.4 + j as f32 * card_h;
                            root.spawn((
                                Button,
                                Node {
                                    border: UiRect::all(px(1.)),
                                    ..at(x, y, col_w - 0.65, (card_h - 0.45).max(2.6))
                                },
                                Inspect(pid),
                                Tint(SHADE),
                                paint::KeyFocus(active),
                                BackgroundColor(if owned { PANEL_BG } else { SHADE }),
                                BorderColor::all(if active {
                                    PAPER
                                } else if tr > 3 {
                                    ACCENT_CYAN.with_alpha(0.55)
                                } else {
                                    BORDER_SUBTLE
                                }),
                            ))
                            .with_children(|card| {
                                let name = d.plane(pid);
                                let title_size = name_size(name, (col_w - 0.8) * 0.63, if card_h >= 6.5 { 0.88 } else { 0.74 });
                                if card_h >= 4.4 && title_size >= 0.65 {
                                    card.spawn((at(1.0, 6.0, 32.0, 88.0), painting(pid)));
                                    left(
                                        card,
                                        at(35.0, 4.0, 63.0, 52.0),
                                        d.bold,
                                        name,
                                        title_size,
                                        PAPER,
                                    );
                                    left(
                                        card,
                                        at(35.0, 54.0, 63.0, 42.0),
                                        d.font,
                                        format!("{} BR {:.1}", planes::rank_label(wr, d.cjk), plane_br(pid)),
                                        if card_h >= 6.5 { 0.76 } else { 0.66 },
                                        ACCENT_GOLD,
                                    );
                                } else {
                                    left(
                                        card,
                                        at(3.0, 4.0, 76.0, 92.0),
                                        d.bold,
                                        name,
                                        name_size(name, (col_w - 0.8) * 0.76, 0.78),
                                        PAPER,
                                    );
                                    left(
                                        card,
                                        at(80.0, 4.0, 19.0, 92.0),
                                        d.font,
                                        format!("{:.1}", plane_br(pid)),
                                        0.64,
                                        ACCENT_GOLD,
                                    );
                                }
                            });
                        }
                    }
                } else {
                    let step = tree_w / lines.len() as f32;
                    for (i, line) in lines.iter().enumerate() {
                        let x = 5. + step * i as f32;
                        block(
                            root,
                            at(x + step / 2. - 0.45, 24., 0.11, 53.),
                            BORDER_SUBTLE,
                        );
                        centered(
                            root,
                            at(x, 14., step - 0.8, 5.),
                            d.bold,
                            lang(line.name_zh, line.name_ascii),
                            1.2,
                            PAPER,
                        );
                        for rank in 1..=3 {
                            let y = 20. + (rank - 1) as f32 * 24.2;
                            if i == 0 {
                                centered(
                                    root,
                                    at(0.5, y, 4., 15.),
                                    d.model,
                                    ["I", "II", "III"][rank as usize - 1],
                                    1.9,
                                    PAPER,
                                );
                            }
                            let available =
                                run.phase == RunPhase::Hangar || rank <= run.unlocked_tech_rank;
                            let nodes = line
                                .planes
                                .iter()
                                .filter(|(_, r)| *r == rank)
                                .collect::<Vec<_>>();
                            let h = 23. / nodes.len().max(1) as f32;
                            for (j, &&(pid, _)) in nodes.iter().enumerate() {
                                let active = preview_id == pid;
                                let owned = run.squadron.iter().find(|a| a.plane_name == pid);
                                let status = if active {
                                    lang("选中", "SEL").to_string()
                                } else if let Some(ac) = owned {
                                    format!("{} T{}", lang("入库", "OWN"), ac.mod_tier)
                                } else if next.is_some_and(|n| n.plane_id == pid) {
                                    lang("下一架", "NEXT").into()
                                } else if !available {
                                    lang("未解锁", "LOCKED").into()
                                } else {
                                    String::new()
                                };
                                let compact = h < 16.;
                                root.spawn((
                                    Button,
                                    Node {
                                        border: UiRect::all(px(1.)),
                                        ..at(x, y + j as f32 * h, step - 0.85, h - 0.8)
                                    },
                                    Inspect(pid),
                                    Tint(SHADE),
                                    paint::KeyFocus(active),
                                    BackgroundColor(SHADE),
                                    BorderColor::all(if active { PAPER } else { BORDER_SUBTLE }),
                                ))
                                .with_children(|card| {
                                    let (photo, name_box, meta_box) = if compact {
                                        (
                                            at(0., 0., 41., 100.),
                                            at(42., 4., 57., 52.),
                                            at(42., 56., 57., 38.),
                                        )
                                    } else {
                                        (
                                            at(0., 0., 100., 61.),
                                            at(0., 61., 100., 21.),
                                            at(0., 81., 100., 16.),
                                        )
                                    };
                                    let fraction = (if compact {
                                        (h - 0.8) / (0.41 * (step - 0.85))
                                    } else {
                                        0.61 * (h - 0.8) / (step - 0.85)
                                    })
                                    .min(1.);
                                    let top = (1. - fraction) * 0.41;
                                    card.spawn((
                                        photo.clone(),
                                        painting(pid),
                                        air_art::PrintSlice(top, top + fraction),
                                    ));
                                    if !available {
                                        block(card, photo, INK.with_alpha(0.48));
                                    }
                                    let size = if compact && lines.len() == 3 {
                                        if pid.len() > 15 { 1.01 } else { 1.13 }
                                    } else {
                                        1.29
                                    };
                                    centered(
                                        card,
                                        name_box,
                                        d.plane_font(),
                                        d.plane(pid),
                                        if d.cjk {
                                            name_size(d.plane(pid), 12., size)
                                        } else if d.art.model.is_some() {
                                            size
                                        } else {
                                            size * 0.78
                                        },
                                        PAPER,
                                    );
                                    centered(
                                        card,
                                        meta_box,
                                        d.font,
                                        format!("BR {:.1}  {status}", plane_br(pid)),
                                        if compact { 0.87 } else { 1.04 },
                                        PAPER,
                                    );
                                });
                            }
                        }
                    }
                }
            });
        });
}
