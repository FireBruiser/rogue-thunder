//! War Thunder Propeller Air Combat Map Selector Overlay UI (`[L]` key or button).
//!
//! Lets the player browse and switch between **all 61 unpacked War Thunder
//! propeller air combat maps** (Western Europe, Mediterranean/North Africa,
//! Eastern Front, Pacific/Far East, and all 16 Air AB prop maps), OR use
//! automatic European theater matching / full 61-map random rotation.

use bevy::prelude::*;
use bevy::window::{PrimaryWindow, Window};

use crate::ai::NameplateFont;
use crate::menu::GameMenu;
use crate::roguelike::{RoguelikeRun, RunPhase};
use crate::roguelike_ui::{
    air_art::Stationery,
    poster::{self, Desk, Tint, at, block, centered, left, sprite},
};
use crate::ui_theme::*;
use crate::wt_maps::{WT_PROP_AIR_MAPS, WtAirMapInfo, WtMapManager, WtMapSelection, WtMapTheater};

const PAGE_SIZE: usize = 21; // 3 columns x 7 rows

#[derive(Component)]
struct MapPickerRoot;

#[derive(Component, Clone)]
enum MapPickerAction {
    Close,
    SetAuto,
    SetRandomAll,
    FilterTheater(Option<WtMapTheater>),
    SelectMap(&'static str),
    PrevPage,
    NextPage,
}

#[derive(Resource, Default, PartialEq, Eq)]
struct MapPickerStamp {
    open: bool,
    theater: Option<WtMapTheater>,
    page: usize,
    active_stem: String,
    loading_stem: Option<String>,
    selection_kind: u8,
    selection_fixed: String,
}

pub struct WtMapUiPlugin;

impl Plugin for WtMapUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapPickerStamp>().add_systems(
            Update,
            (
                toggle_map_picker_hotkey,
                handle_map_picker_buttons.before(crate::roguelike_ui::PreparePage),
                rebuild_map_picker_ui.after(crate::roguelike_ui::PreparePage)
                    .run_if(crate::roguelike_ui::page_ready),
            )
                .chain()
                .after(crate::menu::toggle_menu),
        );
    }
}

fn toggle_map_picker_hotkey(
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut mgr: Option<ResMut<WtMapManager>>,
    mut menu: Option<ResMut<GameMenu>>,
    run: Option<Res<RoguelikeRun>>,
) {
    let Some(mgr) = mgr.as_mut() else {
        return;
    };
    if let Ok(win) = windows.single() {
        if !win.focused {
            return;
        }
    }
    if keys.just_pressed(KeyCode::KeyL) {
        // Allow `[L]` on Hangar, RouteMap, Briefing, Pause Menu, or Free Flight (avoid accidental mid-dogfight popups).
        let allow = menu.as_deref().is_some_and(|m| m.open)
            || run.as_deref().is_none_or(|r| {
                !r.active || r.phase == RunPhase::Hangar
            });
        if allow || mgr.picker_open {
            mgr.picker_open = !mgr.picker_open;
            if mgr.picker_open {
                if let Some(m) = menu.as_mut() {
                    m.open = false;
                }
            }
        }
    } else if mgr.picker_open && keys.just_pressed(KeyCode::Escape) {
        mgr.picker_open = false;
    }
}

fn handle_map_picker_buttons(
    mut mgr: Option<ResMut<WtMapManager>>,
    interactions: Query<(&Interaction, &MapPickerAction), Changed<Interaction>>,
) {
    let Some(mgr) = mgr.as_mut() else {
        return;
    };
    if !mgr.picker_open {
        return;
    }
    for (interaction, action) in &interactions {
        match *interaction {
            Interaction::Pressed => match action {
                MapPickerAction::Close => mgr.picker_open = false,
                MapPickerAction::SetAuto => {
                    mgr.selection = WtMapSelection::AutoRegion;
                    mgr.picker_open = false;
                }
                MapPickerAction::SetRandomAll => {
                    mgr.selection = WtMapSelection::RandomAllProps;
                    let idx = (mgr.loaded_count + 7) % WT_PROP_AIR_MAPS.len();
                    let stem = WT_PROP_AIR_MAPS[idx].stem;
                    mgr.request_map(stem);
                    mgr.picker_open = false;
                }
                MapPickerAction::FilterTheater(t) => {
                    mgr.picker_theater = *t;
                    mgr.picker_page = 0;
                }
                MapPickerAction::SelectMap(stem) => {
                    mgr.selection = WtMapSelection::Fixed((*stem).to_string());
                    mgr.request_map(stem);
                    mgr.picker_open = false;
                }
                MapPickerAction::PrevPage => {
                    mgr.picker_page = mgr.picker_page.saturating_sub(1);
                }
                MapPickerAction::NextPage => {
                    mgr.picker_page = mgr.picker_page.saturating_add(1);
                }
            },
            Interaction::Hovered | Interaction::None => {}
        }
    }
}

fn filtered_maps(theater: Option<WtMapTheater>) -> Vec<&'static WtAirMapInfo> {
    WT_PROP_AIR_MAPS
        .iter()
        .filter(|m| theater.is_none_or(|t| m.theater == t))
        .collect()
}

fn rebuild_map_picker_ui(
    mut commands: Commands,
    run: Option<Res<RoguelikeRun>>,
    mut mgr: Option<ResMut<WtMapManager>>,
    font_res: Option<Res<NameplateFont>>,
    art: Res<Stationery>,
    mut stamp: ResMut<MapPickerStamp>,
    existing: Query<Entity, With<MapPickerRoot>>,
) {
    let Some(mgr) = mgr.as_mut() else {
        return;
    };
    let maps = filtered_maps(mgr.picker_theater);
    let max_page = maps.len().saturating_sub(1) / PAGE_SIZE;
    if mgr.picker_page > max_page {
        mgr.picker_page = max_page;
    }

    let (sel_kind, sel_fixed) = match &mgr.selection {
        WtMapSelection::AutoRegion => (0, String::new()),
        WtMapSelection::RandomAllProps => (1, String::new()),
        WtMapSelection::Fixed(s) => (2, s.clone()),
    };
    let next_stamp = MapPickerStamp {
        open: mgr.picker_open,
        theater: mgr.picker_theater,
        page: mgr.picker_page,
        active_stem: mgr.active_stem.clone(),
        loading_stem: mgr.loading_stem.clone(),
        selection_kind: sel_kind,
        selection_fixed: sel_fixed,
    };
    if *stamp == next_stamp {
        return;
    }
    *stamp = next_stamp;

    for e in &existing {
        commands.entity(e).despawn();
    }
    if !mgr.picker_open {
        return;
    }

    let (font, cjk) = font_res
        .as_deref()
        .map(|f| (f.source.clone(), f.supports_cjk))
        .unwrap_or_else(|| (FontSource::default(), false));

    let start = mgr.picker_page * PAGE_SIZE;
    let page_slice = &maps[start..(start + PAGE_SIZE).min(maps.len())];
    let cur_label = mgr.display_label(cjk);

    let campaign = run.as_deref().filter(|r| r.active && !matches!(r.phase, RunPhase::Hangar | RunPhase::InCombat));
    let mut d = Desk::new(&art, &font, cjk);
    d.panel = campaign.map(|_| crate::roguelike_ui::campaign::Panel::Map);
    let l = |z, e| d.lang(z, e);
    commands
        .spawn((
            at(0., 0., 100., 100.),
            BackgroundColor(INK),
            GlobalZIndex(110),
            MapPickerRoot,
        ))
        .with_children(|p| {
            d.scene(p, 2, 0.74);
            if let Some(r) = campaign {
                d.header(p,r,"战区地图","AIRFIELDS");
            } else {
                d.heading(p,l("战区地图","AIRFIELDS"),"AIRFIELDS");
                left(p,at(44.,2.,38.,6.),d.bold,format!("{}    /    {cur_label}",l("当前","Active")),1.21,PAPER);
                d.tab(p,poster::back_slot(),MapPickerAction::Close,l("返回","Back"),"Esc",true);
            }
            poster::inset(p, 0.9, |p| {
                block(p, at(1.7, 16., 22., 69.), PANEL_BG);
                left(
                    p,
                    at(4., 18., 18., 7.),
                    d.bold,
                    if campaign.is_some() { cur_label.as_str() } else { l("战区筛选", "Theaters") },
                    if campaign.is_some() { 1.12 } else { 1.77 },
                    ACCENT_GOLD,
                );
                for (i, theater) in std::iter::once(None)
                    .chain(WtMapTheater::ALL.into_iter().map(Some))
                    .enumerate()
                {
                    let title = theater.map_or(l("全部地图", "All maps"), |t| t.label(cjk));
                    let count = filtered_maps(theater).len();
                    d.row(
                        p,
                        at(1.9, 26. + i as f32 * 9.1, 21.7, 8.8),
                        MapPickerAction::FilterTheater(theater),
                        mgr.picker_theater == theater,
                        format!("{title}    {count:02}"),
                        if cjk { 1.43 } else { 1.16 },
                    );
                }
                for (i, info) in page_slice.iter().enumerate() {
                    let current =
                        mgr.active_stem == info.stem || mgr.loading_stem.as_deref() == Some(info.stem);
                    let bg = if current { RED } else { INK };
                    let x = 25.3 + (i % 3) as f32 * 24.45;
                    let y = 16. + (i / 3) as f32 * 10.;
                    p.spawn((
                        Button,
                        at(x, y, 24.1, 8.9),
                        Tint(bg),
                        sprite(&art.tab, bg),
                        MapPickerAction::SelectMap(info.stem),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            at(0., 0., 100., 100.),
                            sprite(
                                &art.outline,
                                PAPER.with_alpha(if current { 1. } else { 0.68 }),
                            ),
                        ));
                        left(
                            b,
                            at(10., 9., 82., 45.),
                            d.bold,
                            l(info.name_zh, info.name_en),
                            1.23,
                            PAPER,
                        );
                        left(
                            b,
                            at(10., 52., 82., 37.),
                            d.font,
                            format!("{}    /    {}", info.theater.label(cjk), info.stem),
                            0.9,
                            TEXT_SECONDARY,
                        );
                    });
                }
            });
            d.base(p, "");
            if campaign.is_some() {
                d.tab(p,at(81.,92.,15.,6.5),MapPickerAction::Close,l("返回","Back"),"Esc",true);
            }
            for (x, a, caption, selected) in [
                (
                    4.,
                    MapPickerAction::SetAuto,
                    l("按航线自动匹配", "Auto region"),
                    mgr.selection == WtMapSelection::AutoRegion,
                ),
                (
                    22.5,
                    MapPickerAction::SetRandomAll,
                    l("全部地图随机轮换", "Random rotation"),
                    mgr.selection == WtMapSelection::RandomAllProps,
                ),
            ] {
                d.tab(p, at(x, 92., 17.5, 6.5), a, caption, "", selected);
            }
            if max_page > 0 {
                if mgr.picker_page > 0 {
                    d.tab(
                        p,
                        at(44., 92., 12., 6.5),
                        MapPickerAction::PrevPage,
                        l("上一页", "Previous"),
                        "",
                        false,
                    );
                }
                centered(
                    p,
                    at(56., 92., 9., 6.5),
                    d.model,
                    format!("{:02}  /  {:02}", mgr.picker_page + 1, max_page + 1),
                    1.32,
                    PAPER,
                );
                if mgr.picker_page < max_page {
                    d.tab(
                        p,
                        at(65., 92., 12., 6.5),
                        MapPickerAction::NextPage,
                        l("下一页", "Next"),
                        "",
                        false,
                    );
                }
            }
        });
}
