//! Styled military-aviation pause menu, opened with `Escape`.
//!
//! Supports both mouse clicking and keyboard navigation (`Up`/`Down`/`Enter`),
//! and pauses `Time<Virtual>` cleanly whenever any full-screen overlay is active.

use bevy::prelude::*;
use bevy::time::Virtual;
use bevy::window::{PrimaryWindow, Window};

use crate::roguelike_ui::{
    air_art::{Print, Stationery, painting},
    paint::KeyFocus,
    poster::{Tint, at, block, inset, sprite},
};
use crate::ui_theme::*;

/// Open/closed state and current selection for the in-game menu.
#[derive(Resource, Default)]
pub struct GameMenu {
    pub open: bool,
    pub selected: usize,
    pub confirm_exit: Option<usize>,
}

/// The menu actions, in order (preserved for unit tests).
const ITEMS: [&str; 3] = ["Resume", "Change plane", "Quit to Desktop"];

#[derive(Component)]
struct MenuRoot;

#[derive(Component)]
struct MenuTitle;
#[derive(Component)]
struct MenuArt;

#[derive(Component)]
struct MenuSubtitle;

#[derive(Component)]
struct MenuItemButton(usize);

#[derive(Component)]
struct MenuItemLabel(usize);

#[derive(Component)]
struct MenuAssistButton;

#[derive(Component)]
struct MenuAssistLabel;

#[derive(Component)]
struct MenuMapButton;

#[derive(Component)]
struct MenuMapLabel;

#[derive(Component)]
struct MenuResourceButton;

#[derive(Component)]
struct MenuResourceLabel;

pub struct GameMenuPlugin;

impl Plugin for GameMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameMenu>()
            .add_systems(PostStartup, spawn_menu)
            .add_systems(
                Update,
                (
                    toggle_menu,
                    menu_input,
                    menu_mouse_click.before(crate::roguelike_ui::PreparePage),
                    update_menu_ui.after(crate::roguelike_ui::PreparePage)
                        .run_if(crate::roguelike_ui::page_ready),
                ).chain(),
            )
            .add_systems(
                Update,
                sync_menu_pause
                    .after(crate::roguelike_ui::PreparePage)
                    .after(toggle_menu)
                    .after(menu_input)
                    .after(menu_mouse_click),
            );
    }
}

fn spawn_menu(mut commands: Commands, art: Res<Stationery>) {
    commands
        .spawn((
            Node {
                display: Display::None,
                ..at(0., 0., 100., 100.)
            },
            BackgroundColor(INK),
            GlobalZIndex(26),
            MenuRoot,
        ))
        .with_children(|p| {
            p.spawn((
                at(0., 0., 100., 100.),
                painting(crate::roguelike::STARTER_PLANES[0]),
                MenuArt,
            ));
            block(p, at(0., 0., 100., 100.), INK.with_alpha(0.28));
            p.spawn((at(0., 0., 61., 100.), sprite(&art.veil, INK)));
            p.spawn((at(6.2, 7., 18.5, 12.7), sprite(&art.title, Color::WHITE)));
            p.spawn((
                at(6.9, 21., 22., 7.2),
                Text::new("PAUSED"),
                TextFont {
                    font_size: FontSize::Vw(2.48),
                    ..default()
                },
                TextColor(PAPER),
                MenuTitle,
            ));
            p.spawn((
                at(6.9, 29., 34., 6.),
                Text::new(""),
                TextFont {
                    font_size: FontSize::Vw(1.08),
                    ..default()
                },
                TextColor(TEXT_SECONDARY),
                MenuSubtitle,
            ));
            for (i, label) in ITEMS.iter().enumerate() {
                p.spawn((
                    Button,
                    at(4.3, 37. + i as f32 * 7.6, 31.5, 7.5),
                    sprite(&art.brush, Color::NONE),
                    Tint(Color::NONE),
                    KeyFocus::default(),
                    MenuItemButton(i),
                ))
                .with_children(|b| {
                    block(b, at(9., 98., 80., 1.4), BORDER_SUBTLE);
                    b.spawn((
                        Text::new(*label),
                        TextFont {
                            font_size: FontSize::Vw(1.42),
                            ..default()
                        },
                        TextColor(PAPER),
                        MenuItemLabel(i),
                    ));
                });
            }
            p.spawn((
                Button,
                at(5.7, 64., 30., 6.2),
                sprite(&art.tab, INK),
                Tint(INK),
                MenuAssistButton,
            ))
            .with_children(|b| {
                b.spawn((at(0., 0., 100., 100.), sprite(&art.outline, PAPER)));
                b.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Vw(1.08),
                        ..default()
                    },
                    TextColor(PAPER),
                    MenuAssistLabel,
                ));
            });
            p.spawn((
                Button,
                at(5.7, 71.55, 30., 6.2),
                sprite(&art.tab, INK),
                Tint(INK),
                MenuMapButton,
            ))
            .with_children(|b| {
                b.spawn((at(0., 0., 100., 100.), sprite(&art.outline, PAPER)));
                b.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Vw(1.06),
                        ..default()
                    },
                    TextColor(PAPER),
                    MenuMapLabel,
                ));
            });
            p.spawn((
                Button,
                at(5.7, 79.1, 30., 6.2),
                sprite(&art.tab, INK),
                Tint(INK),
                MenuResourceButton,
            ))
            .with_children(|b| {
                b.spawn((at(0., 0., 100., 100.), sprite(&art.outline, PAPER)));
                b.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Vw(1.01),
                        ..default()
                    },
                    TextColor(ACCENT_CYAN),
                    MenuResourceLabel,
                ));
            });
            inset(p, 0.86, |p| crate::audio::bgm::controls(p, &art, 58., 86.));
        });
}

/// `Escape` opens or closes the pause menu (disabled on full-screen Roguelike UIs
/// where `Escape` has dedicated screen navigation).
pub(crate) fn toggle_menu(
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    mut menu: ResMut<GameMenu>,
    maps: Option<Res<crate::wt_maps::WtMapManager>>,
) {
    if maps.is_some_and(|m| m.picker_open) {
        return;
    }
    if let Ok(window) = windows.single() {
        if !window.focused {
            return;
        }
    }
    if run.as_deref().is_some_and(|r| r.is_ui_open() && r.phase != crate::roguelike::RunPhase::BossIntro) && !menu.open {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        if menu.confirm_exit.take().is_some() {
            menu.selected = 0;
            return;
        }
        menu.open = !menu.open;
        menu.selected = 0;
    }
}

fn activate_menu_item(
    idx: usize,
    menu: &mut GameMenu,
    spawn: &mut crate::spawn_menu::SpawnState,
    run: Option<&mut crate::roguelike::RoguelikeRun>,
    exit: &mut MessageWriter<AppExit>,
) {
    if idx != 0 && run.as_ref().is_some_and(|r| r.active) && menu.confirm_exit != Some(idx) {
        menu.selected = idx;
        menu.confirm_exit = Some(idx);
        return;
    }
    menu.confirm_exit = None;
    match idx {
        0 => menu.open = false, // Resume
        1 => {
            // In Roguelike mode return cleanly to the Hangar Ready Room (with 3D showcase + AI dossier);
            // otherwise open the classic SpawnMenu (preserving unit tests!).
            if let Some(r) = run.filter(|r| r.active) {
                let plane = crate::roguelike::STARTER_PLANES
                    .iter()
                    .find(|p| crate::roguelike::plane_nation(p) == r.nation)
                    .unwrap_or(&crate::roguelike::STARTER_PLANES[0])
                    .to_string();
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0x2026_1224)
                    | 1;
                r.start_fresh_run(plane, seed, crate::roguelike::RunPhase::Hangar);
            } else {
                spawn.choosing = true;
            }
            menu.open = false;
        }
        2 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

/// Keyboard navigation inside the pause menu.
fn menu_input(
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut menu: ResMut<GameMenu>,
    mut spawn: ResMut<crate::spawn_menu::SpawnState>,
    mut run: Option<ResMut<crate::roguelike::RoguelikeRun>>,
    mut assist: Option<ResMut<crate::pilot_assist::PilotAssistState>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !menu.open {
        return;
    }
    if let Ok(window) = windows.single() {
        if !window.focused {
            return;
        }
    }
    if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::ArrowDown) {
        menu.confirm_exit = None;
    }
    if keys.just_pressed(KeyCode::Tab) {
        if let Some(ref mut a) = assist {
            a.cycle_mode();
        }
    }
    if keys.just_pressed(KeyCode::ArrowUp) {
        menu.selected = menu.selected.saturating_sub(1);
    }
    if keys.just_pressed(KeyCode::ArrowDown) {
        menu.selected = (menu.selected + 1).min(ITEMS.len() - 1);
    }
    if keys.just_pressed(KeyCode::Enter) {
        let idx = menu.selected;
        activate_menu_item(idx, &mut menu, &mut spawn, run.as_deref_mut(), &mut exit);
    }
}

/// Mouse click & hover selection inside the pause menu.
#[allow(clippy::type_complexity)]
fn menu_mouse_click(
    mut menu: ResMut<GameMenu>,
    mut spawn: ResMut<crate::spawn_menu::SpawnState>,
    mut run: Option<ResMut<crate::roguelike::RoguelikeRun>>,
    mut assist: Option<ResMut<crate::pilot_assist::PilotAssistState>>,
    mut wt_maps: Option<ResMut<crate::wt_maps::WtMapManager>>,
    mut exit: MessageWriter<AppExit>,
    buttons: Query<
        (&Interaction, &MenuItemButton),
        (
            Changed<Interaction>,
            Without<MenuAssistButton>,
            Without<MenuMapButton>,
            Without<MenuResourceButton>,
        ),
    >,
    assist_btn: Query<
        &Interaction,
        (
            With<MenuAssistButton>,
            Changed<Interaction>,
            Without<MenuMapButton>,
            Without<MenuResourceButton>,
        ),
    >,
    map_btn: Query<
        &Interaction,
        (
            With<MenuMapButton>,
            Changed<Interaction>,
            Without<MenuAssistButton>,
            Without<MenuResourceButton>,
        ),
    >,
    res_btn: Query<
        &Interaction,
        (
            With<MenuResourceButton>,
            Changed<Interaction>,
            Without<MenuAssistButton>,
            Without<MenuMapButton>,
        ),
    >,
) {
    if !menu.open {
        return;
    }
    for interaction in &res_btn {
        if *interaction == Interaction::Pressed {
            if crate::wt_resource_selector::open_in_game_resource_switcher() {
                exit.write(AppExit::Success);
            }
            return;
        }
    }
    for interaction in &map_btn {
        if *interaction == Interaction::Pressed {
            if let Some(ref mut mgr) = wt_maps {
                mgr.picker_open = true;
                menu.open = false;
            }
            return;
        }
    }
    for interaction in &assist_btn {
        if *interaction == Interaction::Pressed {
            if let Some(ref mut a) = assist {
                a.cycle_mode();
            }
            return;
        }
    }
    for (interaction, btn) in &buttons {
        match *interaction {
            Interaction::Hovered => menu.selected = btn.0,
            Interaction::Pressed => {
                activate_menu_item(btn.0, &mut menu, &mut spawn, run.as_deref_mut(), &mut exit);
                break;
            }
            Interaction::None => {}
        }
    }
}

/// Show/hide the menu, localize labels when CJK font is available, and style selection.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_menu_ui(
    menu: Res<GameMenu>,
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    assist: Option<Res<crate::pilot_assist::PilotAssistState>>,
    wt_maps: Option<Res<crate::wt_maps::WtMapManager>>,
    font: Option<Res<crate::ai::NameplateFont>>,
    mut root: Query<&mut Node, With<MenuRoot>>,
    mut title: Query<
        (&mut Text, &mut TextFont),
        (
            With<MenuTitle>,
            Without<MenuSubtitle>,
            Without<MenuItemLabel>,
            Without<MenuAssistLabel>,
            Without<MenuMapLabel>,
            Without<MenuResourceLabel>,
        ),
    >,
    mut sub: Query<
        (&mut Text, &mut TextFont),
        (
            With<MenuSubtitle>,
            Without<MenuTitle>,
            Without<MenuItemLabel>,
            Without<MenuAssistLabel>,
            Without<MenuMapLabel>,
            Without<MenuResourceLabel>,
        ),
    >,
    mut btns: Query<(&MenuItemButton, &mut KeyFocus)>,
    mut picture: Query<&mut Print, With<MenuArt>>,
    art: Res<Stationery>,
    mut labels: Query<
        (&MenuItemLabel, &mut Text, &mut TextColor, &mut TextFont),
        (
            Without<MenuTitle>,
            Without<MenuSubtitle>,
            Without<MenuAssistLabel>,
            Without<MenuMapLabel>,
            Without<MenuResourceLabel>,
        ),
    >,
    mut assist_lbl: Query<
        (&mut Text, &mut TextColor, &mut TextFont),
        (
            With<MenuAssistLabel>,
            Without<MenuTitle>,
            Without<MenuSubtitle>,
            Without<MenuItemLabel>,
            Without<MenuMapLabel>,
            Without<MenuResourceLabel>,
        ),
    >,
    mut map_lbl: Query<
        (&mut Text, &mut TextFont),
        (
            With<MenuMapLabel>,
            Without<MenuTitle>,
            Without<MenuSubtitle>,
            Without<MenuItemLabel>,
            Without<MenuAssistLabel>,
            Without<MenuResourceLabel>,
        ),
    >,
    mut res_lbl: Query<
        (&mut Text, &mut TextColor, &mut TextFont),
        (
            With<MenuResourceLabel>,
            Without<MenuTitle>,
            Without<MenuSubtitle>,
            Without<MenuItemLabel>,
            Without<MenuAssistLabel>,
            Without<MenuMapLabel>,
        ),
    >,
    mut map_btn_node: Query<&mut Node, (With<MenuMapButton>, Without<MenuRoot>)>,
) {
    if let Ok(mut node) = root.single_mut() {
        node.display = if menu.open {
            Display::Flex
        } else {
            Display::None
        };
    }
    if !menu.open {
        return;
    }
    let cjk = font.as_ref().is_some_and(|f| f.supports_cjk);
    let in_rl = run.as_deref().is_some_and(|r| r.active);
    if let Some(m) = run
        .as_deref()
        .and_then(|r| openthunder::planes::find(&r.player_plane))
        && let Ok(mut print) = picture.single_mut()
        && print.0 != m.id
    {
        print.0 = m.id;
    }
    let set_font = |tf: &mut TextFont| {
        if let Some(ref f) = font {
            let family = art.bold.as_ref().unwrap_or(&f.source);
            if tf.font != *family {
                tf.font = family.clone();
            }
        }
    };

    if let Ok((mut t, mut tf)) = title.single_mut() {
        set_font(&mut tf);
        **t = if cjk {
            "战术暂停".into()
        } else {
            "PAUSED".into()
        };
    }
    if let Ok((mut t, mut tf)) = sub.single_mut() {
        set_font(&mut tf);
        **t = if menu.confirm_exit.is_some() {
            if cjk {
                "本局进度将丢失。再次确认放弃，Esc 取消".into()
            } else {
                "Run will be lost. Confirm again or Esc to cancel".into()
            }
        } else if cjk {
            "↑ / ↓   选择       Enter   确认       Esc   继续".into()
        } else {
            "Flight simulation paused | Click or press Enter".into()
        };
    }

    for (btn, mut focus) in &mut btns {
        focus.0 = btn.0 == menu.selected;
    }

    let items_zh = [
        "继续空战",
        if in_rl {
            "放弃本局并返回机库"
        } else {
            "更换机型 / 查看AI试飞档案"
        },
        "退出到桌面",
    ];
    for (item, mut text, mut color, mut tf) in &mut labels {
        set_font(&mut tf);
        **text = if menu.confirm_exit == Some(item.0) {
            match (cjk, item.0) {
                (true, 1) => "确认放弃本局并返回机库".into(),
                (true, _) => "确认放弃本局并退出游戏".into(),
                (false, 1) => "Confirm abandon run".into(),
                _ => "Confirm quit".into(),
            }
        } else if cjk {
            items_zh[item.0].to_string()
        } else {
            ITEMS[item.0].to_string()
        };
        *color = TextColor(PAPER);
    }

    if let Ok((mut t, mut col, mut tf)) = assist_lbl.single_mut() {
        set_font(&mut tf);
        let mode = assist
            .as_deref()
            .map(|a| a.mode)
            .unwrap_or(crate::pilot_assist::PilotAssistMode::Advisor);
        **t = if cjk {
            format!("飞行辅助      /      {}       Tab", mode.label(true))
        } else {
            format!("AI Assist: {} (Click or Tab)", mode.label(false))
        };
        *col = TextColor(match mode {
            crate::pilot_assist::PilotAssistMode::Autopilot => ACCENT_GOLD,
            crate::pilot_assist::PilotAssistMode::Advisor => ACCENT_CYAN,
            crate::pilot_assist::PilotAssistMode::Off => TEXT_SECONDARY,
        });
    }

    if let Ok(mut node) = map_btn_node.single_mut() {
        node.display = if wt_maps.is_some() {
            Display::Flex
        } else {
            Display::None
        };
    }
    if let (Some(mgr), Ok((mut t, mut tf))) = (wt_maps.as_deref(), map_lbl.single_mut()) {
        set_font(&mut tf);
        let label = mgr.display_label(cjk);
        **t = if cjk {
            format!("战区地图     /     {label}      L")
        } else {
            format!("WT Map: {label} (Click or L)")
        };
    }
    if let Ok((mut t, mut col, mut tf)) = res_lbl.single_mut() {
        set_font(&mut tf);
        let (label, color) = crate::wt_resource_selector::pause_menu_resource_label(cjk);
        **t = label;
        *col = TextColor(color);
    }
}

/// Pause virtual flight physics while ESC pause menu, SpawnMenu, or any
/// full-screen Roguelike UI overlay is open.
fn sync_menu_pause(
    menu: Res<GameMenu>,
    spawn: Option<Res<crate::spawn_menu::SpawnState>>,
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    wt_maps: Option<Res<crate::wt_maps::WtMapManager>>,
    mut time: ResMut<Time<Virtual>>,
    cut: Option<Res<crate::roguelike_ui::BattleCut>>,
) {
    let rl_ui = run
        .as_ref()
        .is_some_and(|r| r.is_ui_open() && !r.is_death_replay());
    let map_open = wt_maps.as_deref().is_some_and(|m| m.picker_open);
    let should_pause = cut.is_some_and(|c| c.launching) || menu.open || map_open || spawn.is_some_and(|s| s.choosing) || rl_ui;
    if should_pause {
        if !time.is_paused() {
            time.pause();
        }
    } else if time.is_paused() {
        time.unpause();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::message::Messages;

    fn menu_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<GameMenu>()
            .init_resource::<crate::spawn_menu::SpawnState>()
            .add_message::<AppExit>()
            .add_systems(Update, (toggle_menu, menu_input));
        app
    }

    #[test]
    fn menu_pauses_and_resumes_virtual_time() {
        let mut app = App::new();
        app.insert_resource(Time::<Virtual>::default())
            .init_resource::<GameMenu>()
            .add_systems(Update, sync_menu_pause);
        app.update();
        assert!(!app.world().resource::<Time<Virtual>>().is_paused());
        app.world_mut().resource_mut::<GameMenu>().open = true;
        app.update();
        assert!(app.world().resource::<Time<Virtual>>().is_paused());
        app.world_mut().resource_mut::<GameMenu>().open = false;
        app.update();
        assert!(!app.world().resource::<Time<Virtual>>().is_paused());
    }

    fn step(app: &mut App, keys: &[KeyCode]) {
        {
            let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            input.reset_all();
            for key in keys {
                input.press(*key);
            }
        }
        app.update();
    }

    #[test]
    fn escape_opens_and_closes_the_menu() {
        let mut app = menu_app();
        step(&mut app, &[KeyCode::Escape]);
        assert!(app.world().resource::<GameMenu>().open);
        step(&mut app, &[]);
        step(&mut app, &[KeyCode::Escape]);
        assert!(!app.world().resource::<GameMenu>().open);
    }

    #[test]
    fn navigation_moves_and_clamps_the_selection() {
        let mut app = menu_app();
        app.world_mut().resource_mut::<GameMenu>().open = true;
        step(&mut app, &[KeyCode::ArrowDown]);
        assert_eq!(app.world().resource::<GameMenu>().selected, 1);
        step(&mut app, &[KeyCode::ArrowDown]);
        assert_eq!(app.world().resource::<GameMenu>().selected, 2);
        step(&mut app, &[KeyCode::ArrowDown]);
        assert_eq!(app.world().resource::<GameMenu>().selected, 2);
        step(&mut app, &[KeyCode::ArrowUp]);
        assert_eq!(app.world().resource::<GameMenu>().selected, 1);
    }

    #[test]
    fn campaign_exit_needs_confirmation_and_escape_cancels_it() {
        use crate::roguelike::{RoguelikeRun, RunPhase, STARTER_PLANES};
        let mut app = menu_app();
        app.insert_resource(RoguelikeRun::new_campaign(
            true,
            STARTER_PLANES[0].into(),
            3,
            RunPhase::InCombat,
        ));
        step(&mut app, &[KeyCode::Escape]);
        step(&mut app, &[KeyCode::ArrowDown]);
        step(&mut app, &[KeyCode::Enter]);
        assert_eq!(app.world().resource::<GameMenu>().confirm_exit, Some(1));
        assert_eq!(
            app.world().resource::<RoguelikeRun>().phase,
            RunPhase::InCombat
        );
        step(&mut app, &[KeyCode::Escape]);
        assert!(app.world().resource::<GameMenu>().open);
        assert_eq!(app.world().resource::<GameMenu>().confirm_exit, None);
        step(&mut app, &[KeyCode::ArrowDown]);
        step(&mut app, &[KeyCode::Enter]);
        step(&mut app, &[KeyCode::Enter]);
        assert_eq!(
            app.world().resource::<RoguelikeRun>().phase,
            RunPhase::Hangar
        );
    }

    #[test]
    fn selecting_quit_requests_exit() {
        let mut app = menu_app();
        {
            let mut menu = app.world_mut().resource_mut::<GameMenu>();
            menu.open = true;
            menu.selected = 2;
        }
        step(&mut app, &[KeyCode::Enter]);
        assert!(!app.world().resource::<Messages<AppExit>>().is_empty());
    }

    #[test]
    fn selecting_change_plane_opens_the_spawn_menu() {
        let mut app = menu_app();
        {
            let mut menu = app.world_mut().resource_mut::<GameMenu>();
            menu.open = true;
            menu.selected = 1;
        }
        app.world_mut()
            .resource_mut::<crate::spawn_menu::SpawnState>()
            .choosing = false;
        step(&mut app, &[KeyCode::Enter]);
        assert!(
            app.world()
                .resource::<crate::spawn_menu::SpawnState>()
                .choosing
        );
        assert!(!app.world().resource::<GameMenu>().open);
    }

    #[test]
    fn selecting_resume_closes_the_menu() {
        let mut app = menu_app();
        app.world_mut().resource_mut::<GameMenu>().open = true;
        step(&mut app, &[KeyCode::Enter]);
        assert!(!app.world().resource::<GameMenu>().open);
    }
}
