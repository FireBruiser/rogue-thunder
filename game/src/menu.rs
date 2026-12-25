//! Styled military-aviation pause menu, opened with `Escape`.
//!
//! Supports both mouse clicking and keyboard navigation (`Up`/`Down`/`Enter`),
//! and pauses `Time<Virtual>` cleanly whenever any full-screen overlay is active.

use bevy::prelude::*;
use bevy::time::Virtual;
use bevy::window::{PrimaryWindow, Window};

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
struct MenuSubtitle;

#[derive(Component)]
struct MenuItemButton(usize);

#[derive(Component)]
struct MenuItemLabel(usize);

#[derive(Component)]
struct MenuAssistButton;

#[derive(Component)]
struct MenuAssistLabel;

pub struct GameMenuPlugin;

impl Plugin for GameMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameMenu>()
            .add_systems(Startup, spawn_menu)
            .add_systems(
                Update,
                (toggle_menu, menu_input, menu_mouse_click, update_menu_ui).chain(),
            )
            .add_systems(
                Update,
                sync_menu_pause
                    .after(toggle_menu)
                    .after(menu_input)
                    .after(menu_mouse_click),
            );
    }
}

fn spawn_menu(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(BG_OVERLAY_DARK),
            GlobalZIndex(26),
            MenuRoot,
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Node {
                        width: px(420.0),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        padding: UiRect::all(px(26)),
                        row_gap: px(12),
                        border: UiRect::all(px(2)),
                        ..default()
                    },
                    BackgroundColor(PANEL_BG),
                    BorderColor::all(ACCENT_GOLD),
                ))
                .with_children(|panel| {
                    panel.spawn((
                        Text::new("战斗暂停"),
                        TextFont {
                            font_size: FontSize::Px(26.0),
                            ..default()
                        },
                        TextColor(ACCENT_GOLD),
                        MenuTitle,
                    ));
                    panel.spawn((
                        Text::new("虚拟飞行物理已冻结，随时可继续接战。"),
                        TextFont {
                            font_size: FontSize::Px(13.0),
                            ..default()
                        },
                        TextColor(TEXT_SECONDARY),
                        MenuSubtitle,
                    ));
                    for (index, label) in ITEMS.iter().enumerate() {
                        panel
                            .spawn((
                                Button,
                                Node {
                                    width: percent(100),
                                    justify_content: JustifyContent::Center,
                                    padding: UiRect::axes(px(16), px(11)),
                                    border: UiRect::all(px(1.5)),
                                    ..default()
                                },
                                BackgroundColor(CARD_BG),
                                BorderColor::all(BORDER_SUBTLE),
                                MenuItemButton(index),
                            ))
                            .with_children(|btn| {
                                btn.spawn((
                                    Text::new(*label),
                                    TextFont {
                                        font_size: FontSize::Px(18.0),
                                        ..default()
                                    },
                                    TextColor(TEXT_PRIMARY),
                                    MenuItemLabel(index),
                                ));
                            });
                    }
                    // Quick clickable 3-tier AI assist toggle right inside Pause Menu!
                    panel
                        .spawn((
                            Button,
                            Node {
                                width: percent(100),
                                justify_content: JustifyContent::Center,
                                padding: UiRect::axes(px(14), px(9)),
                                margin: UiRect::top(px(6)),
                                border: UiRect::all(px(1.5)),
                                ..default()
                            },
                            BackgroundColor(BTN_SECONDARY_BG),
                            BorderColor::all(ACCENT_CYAN),
                            MenuAssistButton,
                        ))
                        .with_children(|btn| {
                            btn.spawn((
                                Text::new("AI 辅助档位 [Tab / 点击切换]"),
                                TextFont {
                                    font_size: FontSize::Px(15.0),
                                    ..default()
                                },
                                TextColor(ACCENT_CYAN),
                                MenuAssistLabel,
                            ));
                        });
                });
        });
}

/// `Escape` opens or closes the pause menu (disabled on full-screen Roguelike UIs
/// where `Escape` has dedicated screen navigation).
pub(crate) fn toggle_menu(
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    mut menu: ResMut<GameMenu>,
) {
    if let Ok(window) = windows.single() {
        if !window.focused {
            return;
        }
    }
    if run.as_deref().is_some_and(|r| r.is_ui_open()) && !menu.open {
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
                let plane = crate::roguelike::STARTER_PLANES.iter()
                    .find(|p| crate::roguelike::plane_nation(p) == r.nation)
                    .unwrap_or(&crate::roguelike::STARTER_PLANES[0]).to_string();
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
    mut exit: MessageWriter<AppExit>,
    buttons: Query<(&Interaction, &MenuItemButton), (Changed<Interaction>, Without<MenuAssistButton>)>,
    assist_btn: Query<&Interaction, (With<MenuAssistButton>, Changed<Interaction>)>,
) {
    if !menu.open {
        return;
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
    font: Option<Res<crate::ai::NameplateFont>>,
    mut root: Query<&mut Node, With<MenuRoot>>,
    mut title: Query<(&mut Text, &mut TextFont), (With<MenuTitle>, Without<MenuSubtitle>, Without<MenuItemLabel>, Without<MenuAssistLabel>)>,
    mut sub: Query<(&mut Text, &mut TextFont), (With<MenuSubtitle>, Without<MenuTitle>, Without<MenuItemLabel>, Without<MenuAssistLabel>)>,
    mut btns: Query<(&MenuItemButton, &mut BackgroundColor, &mut BorderColor)>,
    mut labels: Query<(&MenuItemLabel, &mut Text, &mut TextColor, &mut TextFont), (Without<MenuTitle>, Without<MenuSubtitle>, Without<MenuAssistLabel>)>,
    mut assist_lbl: Query<(&mut Text, &mut TextColor, &mut TextFont), (With<MenuAssistLabel>, Without<MenuTitle>, Without<MenuSubtitle>, Without<MenuItemLabel>)>,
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
    let set_font = |tf: &mut TextFont| {
        if let Some(ref f) = font {
            if tf.font != f.source {
                tf.font = f.source.clone();
            }
        }
    };

    if let Ok((mut t, mut tf)) = title.single_mut() {
        set_font(&mut tf);
        **t = if cjk { "战术暂停".into() } else { "PAUSED".into() };
    }
    if let Ok((mut t, mut tf)) = sub.single_mut() {
        set_font(&mut tf);
        **t = if menu.confirm_exit.is_some() {
            if cjk { "本局进度将丢失。再次确认放弃，Esc 取消".into() } else { "Run will be lost. Confirm again or Esc to cancel".into() }
        } else if cjk {
            "飞行与空战模拟已冻结  |  点击按钮或按 ↑/↓ + Enter 选择".into()
        } else {
            "Flight simulation paused | Click or press Enter".into()
        };
    }

    for (btn, mut bg, mut border) in &mut btns {
        let sel = btn.0 == menu.selected;
        *bg = BackgroundColor(if sel { CARD_SELECTED } else { CARD_BG });
        *border = BorderColor::all(if sel { ACCENT_GOLD } else { BORDER_SUBTLE });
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
        *color = if item.0 == menu.selected {
            TextColor(ACCENT_GOLD)
        } else {
            TextColor(TEXT_PRIMARY)
        };
    }

    if let Ok((mut t, mut col, mut tf)) = assist_lbl.single_mut() {
        set_font(&mut tf);
        let mode = assist
            .as_deref()
            .map(|a| a.mode)
            .unwrap_or(crate::pilot_assist::PilotAssistMode::Advisor);
        **t = if cjk {
            format!("AI 辅助档位: {}  (点击或按 Tab 切换)", mode.label(true))
        } else {
            format!("AI Assist: {} (Click or Tab)", mode.label(false))
        };
        *col = TextColor(match mode {
            crate::pilot_assist::PilotAssistMode::Autopilot => ACCENT_GOLD,
            crate::pilot_assist::PilotAssistMode::Advisor => ACCENT_CYAN,
            crate::pilot_assist::PilotAssistMode::Off => TEXT_SECONDARY,
        });
    }
}

/// Pause virtual flight physics while ESC pause menu, SpawnMenu, or any
/// full-screen Roguelike UI overlay is open.
fn sync_menu_pause(
    menu: Res<GameMenu>,
    spawn: Option<Res<crate::spawn_menu::SpawnState>>,
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    mut time: ResMut<Time<Virtual>>,
) {
    let rl_ui = run
        .as_ref()
        .is_some_and(|r| r.is_ui_open() && !r.is_death_replay());
    let should_pause = menu.open || spawn.is_some_and(|s| s.choosing) || rl_ui;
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
        app.insert_resource(RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 3, RunPhase::InCombat));
        step(&mut app, &[KeyCode::Escape]);
        step(&mut app, &[KeyCode::ArrowDown]);
        step(&mut app, &[KeyCode::Enter]);
        assert_eq!(app.world().resource::<GameMenu>().confirm_exit, Some(1));
        assert_eq!(app.world().resource::<RoguelikeRun>().phase, RunPhase::InCombat);
        step(&mut app, &[KeyCode::Escape]);
        assert!(app.world().resource::<GameMenu>().open);
        assert_eq!(app.world().resource::<GameMenu>().confirm_exit, None);
        step(&mut app, &[KeyCode::ArrowDown]);
        step(&mut app, &[KeyCode::Enter]);
        step(&mut app, &[KeyCode::Enter]);
        assert_eq!(app.world().resource::<RoguelikeRun>().phase, RunPhase::Hangar);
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
        assert!(app.world().resource::<crate::spawn_menu::SpawnState>().choosing);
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
