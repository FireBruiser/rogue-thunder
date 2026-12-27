//! Reward previews and the single confirmation path for card, mouse, and keyboard choices.
use super::*;
use crate::rewards::{BOOK, Perk};
use crate::roguelike::{EventEffect, OwnedAircraft};
use poster::{Desk, at, block, centered, left, name_size, sprite};

fn available(run: &RoguelikeRun, choice: RewardChoice) -> bool {
    use RewardChoice::*;
    match (run.phase, choice) {
        (RunPhase::OpeningEvent | RunPhase::RandomEvent, Event(i)) => run
            .active_event
            .as_ref()
            .is_some_and(|e| i < e.choices.len() && run.can_choose_event_option(i)),
        (RunPhase::PostCombatReward, _) if run.pending_miniboss_grant.is_some() => false,
        (RunPhase::PostCombatReward, Aircraft(i)) => {
            !run.hangar_full() && i < run.reward_choices.len()
        }
        (RunPhase::PostCombatReward, Salvage) => true,
        (RunPhase::BlackMarket, ShopAircraft(i)) => {
            !run.hangar_full()
                && run
                    .shop
                    .plane_offers
                    .get(i)
                    .is_some_and(|o| !o.purchased && o.price <= run.gold)
        }
        (RunPhase::BlackMarket, ShopPilot(i)) => run.shop.reward_offers.get(i).is_some_and(|o| {
            !o.purchased
                && o.price <= run.gold
                && o.perk.entry().kind == crate::rewards::Kind::Pilot
                && run.can_take(o.perk)
        }),
        _ => false,
    }
}

pub(super) fn select(run: &mut RoguelikeRun, choice: RewardChoice) {
    if available(run, choice) {
        run.pending_reward = Some(choice);
    }
}

pub(super) fn confirm(run: &mut RoguelikeRun) {
    use RewardChoice::*;
    let Some(choice) = run.pending_reward.take() else {
        return;
    };
    if !available(run, choice) {
        return;
    }
    match choice {
        Event(i) => run.apply_event_choice(i),
        Aircraft(i) => run.claim_post_combat_plane(i),
        Salvage => run.skip_post_combat_plane(),
        ShopAircraft(i) => {
            run.shop_buy_plane(i);
        }
        ShopPilot(i) => {
            run.shop_buy_reward(i);
        }
    }
}

pub(super) fn navigate(run: &mut RoguelikeRun, keys: &ButtonInput<KeyCode>) {
    use KeyCode::*;
    use RewardChoice::*;
    let post = run.phase == RunPhase::PostCombatReward;
    if let Some(i) = [Digit1, Digit2, Digit3, Digit4]
        .iter()
        .position(|&k| keys.just_pressed(k))
    {
        select(
            run,
            if !post {
                Event(i)
            } else if i == 3 {
                Salvage
            } else {
                Aircraft(i)
            },
        );
    } else if keys.just_pressed(Escape) {
        run.pending_reward = None;
    } else if keys.just_pressed(Enter) {
        confirm(run);
    } else {
        let forward = keys.any_just_pressed([ArrowRight, KeyD, ArrowDown, KeyS]);
        if !forward && !keys.any_just_pressed([ArrowLeft, KeyA, ArrowUp, KeyW]) {
            return;
        }
        let choices = if post {
            (0..run.reward_choices.len())
                .map(Aircraft)
                .chain([Salvage])
                .filter(|&c| available(run, c))
                .collect::<Vec<_>>()
        } else {
            (0..run.active_event.as_ref().map_or(0, |e| e.choices.len()))
                .map(Event)
                .filter(|&c| available(run, c))
                .collect()
        };
        let last = choices.len().saturating_sub(1);
        let next = match choices.iter().position(|&c| Some(c) == run.pending_reward) {
            Some(i) if forward => (i + 1).min(last),
            Some(i) => i.saturating_sub(1),
            None if forward => 0,
            None => last,
        };
        run.pending_reward = choices.get(next).copied();
    }
}

pub(super) fn badge(b: &mut ChildSpawnerCommands, d: &Desk) {
    b.spawn((at(71., 3., 27., 10.), sprite(&d.art.brush, RED)));
    centered(
        b,
        at(71., 3., 27., 10.),
        d.bold,
        d.lang("已选", "Selected"),
        1.2,
        PAPER,
    );
}

pub(super) fn footer(
    p: &mut ChildSpawnerCommands,
    d: &Desk,
    selection: Option<(&str, &str)>,
    hint: &str,
) {
    d.base(p, "");
    if let Some((name, action)) = selection {
        let selected = format!("{}    /    {name}", d.lang("已选", "Selected"));
        left(
            p,
            at(4., 91., 55., 4.2),
            d.bold,
            &selected,
            name_size(&selected, 54., 1.29),
            ACCENT_GOLD,
        );
        left(
            p,
            at(4., 95.1, 55., 3.9),
            d.font,
            hint,
            name_size(hint, 50., 1.06),
            PAPER,
        );
        d.tab(
            p,
            poster::secondary_slot(),
            UiAction::ClearReward,
            d.lang("取消选择", "Clear"),
            "Esc",
            false,
        );
        d.primary(p, UiAction::ConfirmReward, action, "Enter");
    } else {
        left(
            p,
            at(4., 91., 70., 8.5),
            d.font,
            hint,
            name_size(hint, 68., 1.11),
            PAPER,
        );
        p.spawn((poster::primary_slot(), sprite(&d.art.tab, SHADE)));
        centered(
            p,
            poster::primary_slot(),
            d.bold,
            d.lang("请先选择", "Select an option"),
            1.3,
            TEXT_MUTED,
        );
    }
}

pub(super) fn event_footer(p: &mut ChildSpawnerCommands, r: &RoguelikeRun, d: &Desk) {
    let Some(event) = &r.active_event else {
        return;
    };
    let choice = match r.pending_reward {
        Some(RewardChoice::Event(i)) => event.choices.get(i),
        _ => None,
    };
    let hint = if let Some(c) = choice {
        d.lang(
            &c.flavor_zh,
            "Choose another card to change your selection.",
        )
    } else {
        d.lang(
            "点击卡片或按数字键选择，再在右下角确认",
            "Select a card by click or number, then confirm.",
        )
    };
    let confirm = if r.phase == RunPhase::OpeningEvent {
        d.lang("确认领取", "Claim reward")
    } else {
        d.lang("确认选择", "Confirm")
    };
    footer(
        p,
        d,
        choice.map(|c| (d.lang(&c.title_zh, &c.title_ascii), confirm)),
        hint,
    );
}

pub(super) fn selected(run: &RoguelikeRun) -> &OwnedAircraft {
    if run.phase == RunPhase::RepairHangar
        && let Some(ac) = run
            .squadron
            .iter()
            .find(|a| Some(a.uid) == run.hangar_selected_uid)
    {
        return ac;
    }
    run.active_aircraft()
}

fn kind_en(kind: crate::rewards::Kind) -> &'static str {
    match kind {
        crate::rewards::Kind::Airframe => "AIRFRAME",
        crate::rewards::Kind::Pod => "STORE",
        crate::rewards::Kind::Pilot => "PILOT",
    }
}

pub(super) fn book(root: &mut ChildSpawnerCommands, d: &Desk, index: usize) {
    let l = |a, b| d.lang(a, b);
    let index = index.min(BOOK.len() - 1);
    let page = index / 12;
    let start = page * 12;
    d.scene(root, 1, 0.71);
    let guide_sub = format!("FIELD GUIDE   /   {:02}  (P{}/2)", BOOK.len(), page + 1);
    d.heading(root, l("奖励图鉴", "FIELD GUIDE"), &guide_sub);
    let item = &BOOK[index];
    d.tab(
        root,
        at(46., 2., 17.6, 6.),
        UiAction::InspectReward(0),
        l("第 1 页  (01–12)", "Page 1  (01-12)"),
        "Q",
        page == 0,
    );
    d.tab(
        root,
        at(64.4, 2., 17.6, 6.),
        UiAction::InspectReward(12),
        l("第 2 页  (13–24)", "Page 2  (13-24)"),
        "E",
        page == 1,
    );
    d.tab(
        root,
        poster::back_slot(),
        UiAction::Book,
        l("返回", "Back"),
        "Esc",
        true,
    );
    poster::inset(root, 0.89, |root| {
        for (local, e) in BOOK[start..(start + 12).min(BOOK.len())].iter().enumerate() {
            let i = start + local;
            let x = 2.4 + 15.55 * (local % 4) as f32;
            let y = 15.6 + 23.9 * (local / 4) as f32;
            let active = index == i;
            let fg = if active { PAPER } else { INK };
            let bg = if active { RED } else { PAPER };
            root.spawn((
                Button,
                at(x, y, 14.7, 22.6),
                BackgroundColor(bg),
                poster::Tint(bg),
                UiAction::InspectReward(i),
            ))
            .with_children(|b| {
                b.spawn((at(1.8, 2., 96.4, 76.), d.art.perk(e.perk, 1.47)));
                block(b, at(1.8, 2., 21., 19.), if active { RED } else { INK });
                centered(
                    b,
                    at(1.8, 2., 21., 19.),
                    d.model,
                    format!("{:02}", i + 1),
                    1.15,
                    PAPER,
                );
                let name = l(e.name, e.en);
                centered(
                    b,
                    at(2., 78., 96., 22.),
                    d.bold,
                    name,
                    name_size(name, 13., 1.32),
                    fg,
                );
            });
        }
        block(root, at(65.4, 15.6, 32.2, 70.4), PANEL_BG);
        root.spawn((at(65.4, 15.6, 32.2, 39.4), d.art.perk(item.perk, 1.45)));
        block(root, at(65.4, 54.4, 32.2, 0.65), RED);
        root.spawn((at(65.4, 49., 18., 6.), sprite(&d.art.tab, RED)));
        centered(
            root,
            at(65.4, 49., 18., 6.),
            d.bold,
            l(item.kind.name(), kind_en(item.kind)),
            1.32,
            PAPER,
        );
        let name = l(item.name, item.en);
        left(
            root,
            at(67., 56., 29., 7.),
            d.bold,
            name,
            name_size(name, 28., 2.22),
            PAPER,
        );
        left(
            root,
            at(67., 63., 29., 5.),
            d.bold,
            l(item.kind.binding(), "FIELD NOTES"),
            1.12,
            ACCENT_GOLD,
        );
        left(
            root,
            at(67., 68., 29., 15.8),
            d.font,
            l(item.details, item.english),
            1.17,
            PAPER,
        );
    });
    d.base(
        root,
        l(
            "W A S D   浏览        Q / E   翻页        B / Esc   返回",
            "W A S D   Browse      Q / E   Page      B / Esc   Back",
        ),
    );
    left(
        root,
        at(60., 91., 36., 8.5),
        d.bold,
        l(
            "进入战役后，按 B 查看本局已获得的奖励",
            "In a campaign, B shows your collected rewards",
        ),
        1.08,
        ACCENT_GOLD,
    );
}

pub(super) fn opening(root: &mut ChildSpawnerCommands, r: &RoguelikeRun, d: &Desk) {
    let Some(event) = &r.active_event else { return };
    d.scene(root, 1, 0.64);
    d.header(root, r, "开局奖励", "SUPPLIES");
    left(
        root,
        at(10.6, 16.5, 76., 6.),
        d.bold,
        format!(
            "{}    /    {}",
            d.plane(&r.player_plane),
            d.lang("任选一项带入战役", "Choose one for this campaign")
        ),
        1.4,
        PAPER,
    );
    for (i, c) in event.choices.iter().enumerate() {
        let EventEffect::AcquirePerk { perk, .. } = c.effect else {
            continue;
        };
        let e = perk.entry();
        let selected = r.pending_reward == Some(RewardChoice::Event(i));
        let (bg, fg) = if selected { (RED, PAPER) } else { (PAPER, INK) };
        root.spawn((
            Button,
            at(
                10.6 + 27.1 * i as f32,
                if selected { 24.4 } else { 25.8 },
                24.6,
                53.,
            ),
            BackgroundColor(bg),
            poster::Tint(bg),
            UiAction::SelectReward(RewardChoice::Event(i)),
        ))
        .with_children(|b| {
            b.spawn((at(1.4, 1.2, 97.2, 57.), d.art.perk(perk, 1.41)));
            if selected {
                badge(b, d);
            }
            b.spawn((at(0., 49.5, 56., 8.8), sprite(&d.art.tab, INK)));
            centered(
                b,
                at(0., 49.5, 56., 8.8),
                d.bold,
                format!("0{}    {}", i + 1, d.lang(e.kind.name(), kind_en(e.kind))),
                1.07,
                PAPER,
            );
            left(
                b,
                at(5., 59., 90., 12.),
                d.bold,
                d.lang(e.name, e.en),
                name_size(d.lang(e.name, e.en), 21.7, 1.76),
                fg,
            );
            // Keep the paragraph readable even while the title is being painted.
            block(b, at(1.4, 71., 97.2, 27.8), PAPER);
            block(b, at(5., 71., 90., 0.36), INK.with_alpha(0.5));
            b.spawn((
                Node {
                    height: Val::Auto,
                    ..at(5., 74., 90., 0.)
                },
                Text::new(d.lang(e.details, e.english)),
                TextFont {
                    font: d.font.clone(),
                    font_size: FontSize::Vw(1.07),
                    ..default()
                },
                TextColor(INK),
                paint::FixedInk,
            ));
        });
    }
    event_footer(root, r, d);
}

pub(super) fn event_print(root: &mut ChildSpawnerCommands, d: &Desk, perk: Perk) {
    let e = perk.entry();
    root.spawn((at(57., 16., 39., 69.), BackgroundColor(PANEL_BG), reward_tear::Print::Event(perk)));
    root.spawn((at(57., 16., 39., 44.), d.art.perk(perk, 1.57)));
    root.spawn((at(57., 54., 18., 6.), sprite(&d.art.tab, RED)));
    centered(
        root,
        at(57., 54., 18., 6.),
        d.bold,
        d.lang(e.kind.name(), "REWARD"),
        1.34,
        PAPER,
    );
    left(
        root,
        at(59., 61., 35., 7.),
        d.bold,
        d.lang(e.name, e.en),
        2.17,
        PAPER,
    );
    left(
        root,
        at(59., 69., 35., 14.),
        d.font,
        d.lang(e.details, e.english),
        1.23,
        PAPER,
    );
}
