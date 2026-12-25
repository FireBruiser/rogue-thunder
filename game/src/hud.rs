//! Refactored Modern Tactical Aviation HUD:
//!
//! * **Top-Left Telemetry Cluster**: Styled gunmetal flight instrumentation
//!   (`IAS`, `ALT`, `G`, `AoA`, visual Throttle/WEP bar, Gun Heat gauge & Ammo).
//! * **Top-Center Compass & Objective Banner**: Live heading readout + current
//!   Roguelike encounter tier & title.
//! * **Top-Right Tactical Mini-Radar Scope**: Real-time nose-up rotating bandit
//!   blips color-coded by rank (Regular / Mini-Boss / Big Boss).
//! * **Bottom-Left Visual Aircraft Damage Silhouette**: Top-down fighter
//!   paperdoll (`Engine`, `LeftWing`, `Fuselage`, `RightWing`, `Tail`) dynamically
//!   colored by structural integrity + active WT Mod tier badge.
//! * **Center Hit-Marker Toast**: Crisp hit / critical / kill & hit-taken callouts.
//!
//! Automatically hides cleanly whenever any Roguelike full-screen UI is open.

use bevy::prelude::*;

use crate::ai::{FighterAi, NameplateFont};
use crate::aircraft::{Aircraft, PlayerControlled};
use crate::combat::CombatFeedback;
use crate::damage::{AircraftPart, DamageModel};
use crate::net::{ConnectionStatus, NetClient};
use crate::p0_probe::AiControlled;
use crate::pilot::CrewSkills;
use crate::roguelike::{Objective, RoguelikeRun, RoomTier};
use crate::ui_theme::*;

const MAX_RADAR_BLIPS: usize = 6;
const RADAR_SIZE: f32 = 136.0;
const RADAR_RANGE_M: f32 = 3400.0;

#[derive(Component)]
struct HudRoot;

#[derive(Component)]
struct TelemetryHeader;
#[derive(Component)]
struct TelemetryMetrics;
#[derive(Component)]
struct ThrottleBarFill;
#[derive(Component)]
struct ThrottleLabel;
#[derive(Component)]
struct GunHeatBarFill;
#[derive(Component)]
struct AmmoLabel;
#[derive(Component)]
struct StatusFlagsLabel;

#[derive(Component)]
struct CompassText;
#[derive(Component)]
struct ObjectiveText;

#[derive(Component)]
struct HitCalloutText;

#[derive(Component)]
struct RadarBlip(usize);
#[derive(Component)]
struct RadarTargetInfo;

#[derive(Component)]
struct DamagePartBox(AircraftPart);
#[derive(Component)]
struct DamageSummaryText;

#[derive(Component)]
struct MatchText;
#[derive(Component)]
struct KillFeedText;
#[derive(Component)]
struct ControlsText;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_hud).add_systems(
            Update,
            (
                update_hud_visibility,
                update_match_overlay,
                update_telemetry_hud,
                update_radar_and_compass,
                update_damage_paperdoll,
                update_controls,
            ),
        );
    }
}

fn spawn_hud(mut commands: Commands, run: Option<Res<RoguelikeRun>>) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            GlobalZIndex(5),
            HudRoot,
        ))
        .with_children(|root| {
            // === 1. TOP-LEFT AVIATION TELEMETRY CARD ===
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: px(14.0),
                    left: px(14.0),
                    width: px(292.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6),
                    padding: UiRect::all(px(12)),
                    border: UiRect::left(px(3)),
                    ..default()
                },
                BackgroundColor(HUD_PANEL_BG),
                BorderColor::all(ACCENT_GOLD),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("FLIGHT TELEMETRY"),
                    TextFont {
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(ACCENT_GOLD),
                    TelemetryHeader,
                ));
                card.spawn((
                    Text::new("IAS --- km/h   ALT ---- m"),
                    TextFont {
                        font_size: FontSize::Px(17.0),
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                    TelemetryMetrics,
                ));

                // Throttle / WEP visual bar
                card.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(2),
                    width: percent(100),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        Text::new("THR 90%"),
                        TextFont {
                            font_size: FontSize::Px(13.0),
                            ..default()
                        },
                        TextColor(TEXT_SECONDARY),
                        ThrottleLabel,
                    ));
                    row.spawn((
                        Node {
                            width: percent(100),
                            height: px(6),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.03, 0.05, 0.08, 0.92)),
                    ))
                    .with_children(|track| {
                        track.spawn((
                            Node {
                                width: percent(90.0),
                                height: percent(100),
                                ..default()
                            },
                            BackgroundColor(ACCENT_CYAN),
                            ThrottleBarFill,
                        ));
                    });
                });

                // Gun ammo & barrel heat bar
                card.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(2),
                    width: percent(100),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        Text::new("AMMO ----"),
                        TextFont {
                            font_size: FontSize::Px(13.0),
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                        AmmoLabel,
                    ));
                    row.spawn((
                        Node {
                            width: percent(100),
                            height: px(5),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.03, 0.05, 0.08, 0.92)),
                    ))
                    .with_children(|track| {
                        track.spawn((
                            Node {
                                width: percent(0.0),
                                height: percent(100),
                                ..default()
                            },
                            BackgroundColor(ACCENT_ORANGE),
                            GunHeatBarFill,
                        ));
                    });
                });

                card.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(12.5),
                        ..default()
                    },
                    TextColor(TEXT_SECONDARY),
                    StatusFlagsLabel,
                ));
            });

            // === 2. TOP-CENTER COMPASS & ENCOUNTER OBJECTIVE STRIP ===
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: px(12.0),
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(4),
                    ..default()
                },
            ))
            .with_children(|center| {
                center
                    .spawn((
                        Node {
                            padding: UiRect::axes(px(16), px(4)),
                            border: UiRect::bottom(px(2)),
                            ..default()
                        },
                        BackgroundColor(HUD_PANEL_BG),
                        BorderColor::all(BORDER_SUBTLE),
                    ))
                    .with_children(|cmp| {
                        cmp.spawn((
                            Text::new("HDG 000 N"),
                            TextFont {
                                font_size: FontSize::Px(15.0),
                                ..default()
                            },
                            TextColor(ACCENT_CYAN),
                            CompassText,
                        ));
                    });

                center.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextLayout::justify(Justify::Center),
                    TextColor(ACCENT_GOLD),
                    Node { padding: UiRect::axes(px(10), px(4)), ..default() },
                    BackgroundColor(HUD_PANEL_BG),
                    ObjectiveText,
                ));
            });

            // === 3. TOP-RIGHT TACTICAL MINI-RADAR SCOPE ===
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: px(14.0),
                    right: px(14.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    row_gap: px(6),
                    ..default()
                },
            ))
            .with_children(|tr| {
                tr.spawn((
                    Node {
                        width: px(RADAR_SIZE),
                        height: px(RADAR_SIZE),
                        border: UiRect::all(px(1.5)),
                        position_type: PositionType::Relative,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.03, 0.08, 0.07, 0.78)),
                    BorderColor::all(Color::srgba(0.32, 0.78, 0.56, 0.72)),
                ))
                .with_children(|scope| {
                    // Crosshairs inside radar scope
                    scope.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(RADAR_SIZE * 0.5 - 0.5),
                            top: px(4.0),
                            width: px(1.0),
                            height: px(RADAR_SIZE - 8.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.28, 0.68, 0.48, 0.30)),
                    ));
                    scope.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(4.0),
                            top: px(RADAR_SIZE * 0.5 - 0.5),
                            width: px(RADAR_SIZE - 8.0),
                            height: px(1.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.28, 0.68, 0.48, 0.30)),
                    ));
                    // Inner range box (1.7 km)
                    let inner = RADAR_SIZE * 0.5;
                    scope.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px((RADAR_SIZE - inner) * 0.5),
                            top: px((RADAR_SIZE - inner) * 0.5),
                            width: px(inner),
                            height: px(inner),
                            border: UiRect::all(px(1)),
                            ..default()
                        },
                        BorderColor::all(Color::srgba(0.28, 0.68, 0.48, 0.28)),
                    ));
                    // Player center marker
                    scope.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(RADAR_SIZE * 0.5 - 4.0),
                            top: px(RADAR_SIZE * 0.5 - 4.0),
                            width: px(8.0),
                            height: px(8.0),
                            ..default()
                        },
                        BackgroundColor(ACCENT_GREEN),
                    ));
                    // Dynamic Enemy Blips
                    for i in 0..MAX_RADAR_BLIPS {
                        scope.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(0.0),
                                top: px(0.0),
                                width: px(8.0),
                                height: px(8.0),
                                display: Display::None,
                                ..default()
                            },
                            BackgroundColor(ACCENT_RED),
                            RadarBlip(i),
                        ));
                    }
                });

                tr.spawn((
                    Node {
                        width: px(215.0),
                        padding: UiRect::axes(px(10), px(6)),
                        border: UiRect::right(px(2)),
                        ..default()
                    },
                    BackgroundColor(HUD_PANEL_BG),
                    BorderColor::all(ACCENT_RED),
                ))
                .with_children(|info| {
                    info.spawn((
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(13.0),
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                        RadarTargetInfo,
                    ));
                });

                tr.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextLayout::justify(Justify::Right),
                    TextColor(ACCENT_GOLD),
                    KillFeedText,
                ));
            });

            // === 4. BOTTOM-LEFT VISUAL AIRCRAFT DAMAGE SILHOUETTE ===
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: px(46.0),
                    left: px(14.0),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(12),
                    padding: UiRect::all(px(10)),
                    border: UiRect::left(px(3)),
                    ..default()
                },
                BackgroundColor(HUD_PANEL_BG),
                BorderColor::all(BORDER_SUBTLE),
            ))
            .with_children(|panel| {
                // Top-down WWII Fighter Paperdoll (76 x 78 px)
                panel
                    .spawn(Node {
                        width: px(76.0),
                        height: px(78.0),
                        position_type: PositionType::Relative,
                        ..default()
                    })
                    .with_children(|doll| {
                        // Engine / Nose
                        doll.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(31.0),
                                top: px(3.0),
                                width: px(14.0),
                                height: px(18.0),
                                ..default()
                            },
                            BackgroundColor(ACCENT_GREEN),
                            DamagePartBox(AircraftPart::Engine),
                        ));
                        // Fuselage
                        doll.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(32.0),
                                top: px(23.0),
                                width: px(12.0),
                                height: px(36.0),
                                ..default()
                            },
                            BackgroundColor(ACCENT_GREEN),
                            DamagePartBox(AircraftPart::Fuselage),
                        ));
                        // Left Wing
                        doll.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(2.0),
                                top: px(25.0),
                                width: px(28.0),
                                height: px(15.0),
                                ..default()
                            },
                            BackgroundColor(ACCENT_GREEN),
                            DamagePartBox(AircraftPart::LeftWing),
                        ));
                        // Right Wing
                        doll.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(46.0),
                                top: px(25.0),
                                width: px(28.0),
                                height: px(15.0),
                                ..default()
                            },
                            BackgroundColor(ACCENT_GREEN),
                            DamagePartBox(AircraftPart::RightWing),
                        ));
                        // Tailplane
                        doll.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(21.0),
                                top: px(62.0),
                                width: px(34.0),
                                height: px(11.0),
                                ..default()
                            },
                            BackgroundColor(ACCENT_GREEN),
                            DamagePartBox(AircraftPart::Tail),
                        ));
                        // Cockpit Pilot Vitality dot right inside forward fuselage!
                        doll.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(34.0),
                                top: px(28.0),
                                width: px(8.0),
                                height: px(8.0),
                                border: UiRect::all(px(1)),
                                ..default()
                            },
                            BackgroundColor(ACCENT_CYAN),
                            BorderColor::all(Color::WHITE),
                            DamagePartBox(AircraftPart::Pilot),
                        ));
                    });

                panel.spawn((
                    Text::new("结构完整 100%"),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                    DamageSummaryText,
                ));
            });

            // === 5. CENTER HIT-MARKER & CRITICAL HIT CALLOUT ===
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: percent(56.0),
                    width: percent(100),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
            ))
            .with_children(|c| {
                c.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(18.0),
                        ..default()
                    },
                    TextLayout::justify(Justify::Center),
                    TextColor(ACCENT_GOLD),
                    HitCalloutText,
                ));
            });

            // === 6. BOTTOM-CENTER TEAM SCOREBOARD (Multiplayer compatibility) ===
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: px(16.0),
                    width: percent(100),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(20.0),
                    ..default()
                },
                TextLayout::justify(Justify::Center),
                TextColor(TEXT_PRIMARY),
                MatchText,
            ));

            // Surface input telemetry is only useful for the flight sandbox.
            if run.as_deref().is_some_and(|r| r.active) { return; }
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: px(14.0),
                    right: px(14.0),
                    padding: UiRect::axes(px(10), px(6)),
                    ..default()
                },
                BackgroundColor(HUD_PANEL_BG),
            ))
            .with_children(|ctrl| {
                ctrl.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextLayout::justify(Justify::Right),
                    TextColor(TEXT_SECONDARY),
                    ControlsText,
                ));
            });
        });
}

fn update_hud_visibility(
    run: Option<Res<RoguelikeRun>>,
    spawn_state: Option<Res<crate::spawn_menu::SpawnState>>,
    mut root: Query<&mut Node, With<HudRoot>>,
) {
    let Ok(mut node) = root.single_mut() else {
        return;
    };
    let hidden = run.as_deref().is_some_and(|r| r.is_ui_open())
        || spawn_state.as_deref().is_some_and(|s| s.choosing);
    node.display = if hidden { Display::None } else { Display::Flex };
}

fn part_label_zh(part: AircraftPart) -> &'static str {
    match part {
        AircraftPart::Fuselage => "机身",
        AircraftPart::LeftWing => "左翼",
        AircraftPart::RightWing => "右翼",
        AircraftPart::Engine => "发动机",
        AircraftPart::Tail => "尾翼",
        AircraftPart::Pilot => "座舱飞行员",
    }
}

fn update_match_overlay(
    match_state: Res<crate::match_client::MatchClient>,
    mut match_text: Query<&mut Text, (With<MatchText>, Without<KillFeedText>)>,
    mut feed_text: Query<&mut Text, (With<KillFeedText>, Without<MatchText>)>,
) {
    if let Ok(mut text) = match_text.single_mut() {
        if match_state.is_team_mode() {
            let scores = match_state
                .scores
                .iter()
                .enumerate()
                .map(|(i, s)| format!("{} {s}", crate::match_client::MatchClient::team_name(i as u8)))
                .collect::<Vec<_>>()
                .join(" - ");
            let down = if match_state.respawn_in() > 0.0 {
                format!("  DOWN ({:.1}s)", match_state.respawn_in())
            } else {
                String::new()
            };
            **text = format!("TDM  {scores}{down}");
        } else {
            **text = String::new();
        }
    }
    if let Ok(mut text) = feed_text.single_mut() {
        **text = match_state
            .kill_feed
            .iter()
            .rev()
            .map(|e| e.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_telemetry_hud(
    font: Option<Res<NameplateFont>>,
    client: Res<NetClient>,
    crew: Res<CrewSkills>,
    feedback: Res<CombatFeedback>,
    run: Option<Res<RoguelikeRun>>,
    aircraft: Query<(&Aircraft, &Transform), With<PlayerControlled>>,
    mut header: Query<
        (&mut Text, &mut TextFont),
        (
            With<TelemetryHeader>,
            Without<TelemetryMetrics>,
            Without<ThrottleLabel>,
            Without<AmmoLabel>,
            Without<StatusFlagsLabel>,
            Without<HitCalloutText>,
        ),
    >,
    mut metrics: Query<
        (&mut Text, &mut TextFont),
        (
            With<TelemetryMetrics>,
            Without<TelemetryHeader>,
            Without<ThrottleLabel>,
            Without<AmmoLabel>,
            Without<StatusFlagsLabel>,
            Without<HitCalloutText>,
        ),
    >,
    mut thr_lbl: Query<
        (&mut Text, &mut TextFont, &mut TextColor),
        (
            With<ThrottleLabel>,
            Without<TelemetryHeader>,
            Without<TelemetryMetrics>,
            Without<AmmoLabel>,
            Without<StatusFlagsLabel>,
            Without<HitCalloutText>,
        ),
    >,
    mut thr_bar: Query<
        (&mut Node, &mut BackgroundColor),
        (With<ThrottleBarFill>, Without<GunHeatBarFill>),
    >,
    mut ammo_lbl: Query<
        (&mut Text, &mut TextFont, &mut TextColor),
        (
            With<AmmoLabel>,
            Without<TelemetryHeader>,
            Without<TelemetryMetrics>,
            Without<ThrottleLabel>,
            Without<StatusFlagsLabel>,
            Without<HitCalloutText>,
        ),
    >,
    mut heat_bar: Query<
        (&mut Node, &mut BackgroundColor),
        (With<GunHeatBarFill>, Without<ThrottleBarFill>),
    >,
    mut flags_lbl: Query<
        (&mut Text, &mut TextFont),
        (
            With<StatusFlagsLabel>,
            Without<TelemetryHeader>,
            Without<TelemetryMetrics>,
            Without<ThrottleLabel>,
            Without<AmmoLabel>,
            Without<HitCalloutText>,
        ),
    >,
    mut hit_txt: Query<
        (&mut Text, &mut TextFont, &mut TextColor),
        (
            With<HitCalloutText>,
            Without<TelemetryHeader>,
            Without<TelemetryMetrics>,
            Without<ThrottleLabel>,
            Without<AmmoLabel>,
            Without<StatusFlagsLabel>,
        ),
    >,
) {
    let Ok((ac, tf)) = aircraft.single() else {
        return;
    };
    let cjk = font.as_ref().is_some_and(|f| f.supports_cjk);
    let set_font = |tf_node: &mut TextFont| {
        if let Some(ref f) = font {
            if tf_node.font != f.source {
                tf_node.font = f.source.clone();
            }
        }
    };

    // Header: Plane + WT Mod completion badge (+ multiplayer status when connected)
    if let Ok((mut t, mut tf_node)) = header.single_mut() {
        set_font(&mut tf_node);
        let mod_badge = run
            .as_deref()
            .filter(|r| r.active)
            .map(|r| format!("  [{}]", r.completion_label(cjk)))
            .unwrap_or_default();
        let net_tag = {
            let st = client.status.lock().unwrap();
            if matches!(*st, ConnectionStatus::Singleplayer) {
                String::new()
            } else {
                format!("  ({})", st.label())
            }
        };
        **t = format!("{}{mod_badge}{net_tag}", ac.spec.name);
    }

    // Core IAS / ALT / G / AoA
    if let Ok((mut t, mut tf_node)) = metrics.single_mut() {
        set_font(&mut tf_node);
        let ias = ac.ias * 3.6;
        let alt = tf.translation.y;
        **t = if cjk {
            format!(
                "表速 {:4.0} km/h   高度 {:5.0} m\n过载 {:+4.1} G   迎角 {:+4.1}度",
                ias,
                alt,
                ac.g_load,
                ac.alpha.to_degrees()
            )
        } else {
            format!(
                "IAS {:4.0} km/h   ALT {:5.0} m\nG {:+4.1}   AoA {:+4.1} deg",
                ias,
                alt,
                ac.g_load,
                ac.alpha.to_degrees()
            )
        };
    }

    // Throttle / WEP bar
    if let Ok((mut t, mut tf_node, mut col)) = thr_lbl.single_mut() {
        set_font(&mut tf_node);
        if ac.wep {
            **t = if cjk {
                format!("油门 WEP 加力!  引擎热度 {:.0}%", ac.wep_heat * 100.0)
            } else {
                format!("THR WEP!  Heat {:.0}%", ac.wep_heat * 100.0)
            };
            *col = TextColor(if ac.wep_heat > 0.72 { ACCENT_RED } else { ACCENT_ORANGE });
        } else {
            **t = if cjk {
                format!("油门 {:3.0}%", ac.throttle * 100.0)
            } else {
                format!("THR {:3.0}%", ac.throttle * 100.0)
            };
            *col = TextColor(TEXT_SECONDARY);
        }
    }
    if let Ok((mut node, mut bg)) = thr_bar.single_mut() {
        let pct = if ac.wep {
            100.0
        } else {
            (ac.throttle * 100.0).clamp(0.0, 100.0)
        };
        node.width = percent(pct);
        *bg = BackgroundColor(if ac.wep {
            if ac.wep_heat > 0.72 { ACCENT_RED } else { ACCENT_ORANGE }
        } else {
            ACCENT_CYAN
        });
    }

    // Ammo & Gun Barrel Heat bar
    let ammo: u32 = ac.ammo.iter().sum();
    if let Ok((mut t, mut tf_node, mut col)) = ammo_lbl.single_mut() {
        set_font(&mut tf_node);
        if ac.gun_overheated {
            **t = if cjk {
                format!("余弹 {ammo}   【枪管过热卡壳!】")
            } else {
                format!("AMMO {ammo}   [GUN JAMMED!]")
            };
            *col = TextColor(ACCENT_RED);
        } else {
            **t = if cjk {
                format!("余弹 {ammo}   枪管热度 {:.0}%", ac.gun_heat * 100.0)
            } else {
                format!("AMMO {ammo}   Heat {:.0}%", ac.gun_heat * 100.0)
            };
            *col = TextColor(if ac.gun_heat > 0.65 { ACCENT_ORANGE } else { TEXT_PRIMARY });
        }
    }
    if let Ok((mut node, mut bg)) = heat_bar.single_mut() {
        node.width = percent((ac.gun_heat * 100.0).clamp(0.0, 100.0));
        *bg = BackgroundColor(if ac.gun_overheated || ac.gun_heat > 0.75 {
            ACCENT_RED
        } else if ac.gun_heat > 0.45 {
            ACCENT_ORANGE
        } else {
            ACCENT_GOLD
        });
    }

    // Flaps / Gear / Pilot G-tolerance line
    if let Ok((mut t, mut tf_node)) = flags_lbl.single_mut() {
        set_font(&mut tf_node);
        let pilot = if ac.blackout > 0.05 {
            if cjk {
                format!("黑视 {:.0}%", ac.blackout * 100.0)
            } else {
                format!("GLOC {:.0}%", ac.blackout * 100.0)
            }
        } else if ac.redout > 0.05 {
            if cjk {
                format!("红视 {:.0}%", ac.redout * 100.0)
            } else {
                format!("REDOUT {:.0}%", ac.redout * 100.0)
            }
        } else if cjk {
            format!("抗荷 {:.1}G", crew.g_tolerance)
        } else {
            format!("G-Tol {:.1}G", crew.g_tolerance)
        };
        let gear = if ac.gear_position > 0.5 {
            if cjk { "起落架:放" } else { "Gear:DN" }
        } else if cjk {
            "起落架:收"
        } else {
            "Gear:UP"
        };
        **t = if cjk {
            use crate::aircraft::FlapSetting;
            let flap = match ac.flaps {
                FlapSetting::Up => "收", FlapSetting::Combat => "战斗",
                FlapSetting::Takeoff => "起飞", FlapSetting::Landing => "着陆",
            };
            format!("襟翼 {flap}  |  {gear}  |  {pilot}")
        } else {
            format!("Flaps {} | {gear} | {pilot}", ac.flaps.label())
        };
    }

    // Center Hit-Marker, Pilot Snipe & Parachute Bailout Callout
    if let Ok((mut t, mut tf_node, mut col)) = hit_txt.single_mut() {
        set_font(&mut tf_node);
        let part_str = feedback
            .last_hit_part
            .map(|p| if cjk { part_label_zh(p) } else { p.label() })
            .unwrap_or("");
        if feedback.bailout_toast_timer > 0.0 {
            let reason_str = if cjk {
                feedback.bailout_reason.label_zh()
            } else {
                feedback.bailout_reason.label_ascii()
            };
            **t = if cjk {
                format!("★ 敌机 {reason_str}！确认击落！ ★")
            } else {
                format!("* ENEMY {reason_str}! KILL CONFIRMED! *")
            };
            *col = TextColor(ACCENT_GOLD);
        } else if feedback.player_hit > 0.0 && feedback.last_hit_was_player {
            **t = if cjk {
                if feedback.last_hit_part == Some(AircraftPart::Pilot) {
                    "<< 极危 · 飞行员负伤！保护座舱！ >>".to_string()
                } else {
                    format!("<< 警告 · 本机受击: {part_str} >>")
                }
            } else {
                format!("<< HIT TAKEN: {part_str} >>")
            };
            *col = TextColor(ACCENT_RED);
        } else if feedback.enemy_hit > 0.0 {
            if feedback.last_hit_kill {
                **t = if feedback.last_kill_reason == crate::damage::BailoutReason::PilotDead {
                    if cjk {
                        "★ 狙杀飞行员！敌机失控坠毁！ ★".to_string()
                    } else {
                        "* PILOT KNOCKED OUT! *".to_string()
                    }
                } else if cjk {
                    "★ 敌机凌空解体！确认击落！ ★".to_string()
                } else {
                    "* AIRCRAFT DESTROYED! *".to_string()
                };
                *col = TextColor(ACCENT_CRIMSON);
            } else if feedback.last_hit_critical {
                **t = if cjk {
                    format!("★ 重创敌机 {part_str}！ ★")
                } else {
                    format!("* CRITICAL HIT: {part_str}! *")
                };
                *col = TextColor(ACCENT_GOLD);
            } else {
                **t = if cjk {
                    format!("× 命中 {part_str} ×")
                } else {
                    format!("x HIT {part_str} x")
                };
                *col = TextColor(TEXT_PRIMARY);
            }
        } else {
            **t = String::new();
        }
    }
}

#[allow(clippy::type_complexity)]
fn update_radar_and_compass(
    state: Option<Res<crate::p0_probe::P0State>>,
    assist: Option<Res<crate::pilot_assist::PilotAssistState>>,
    font: Option<Res<NameplateFont>>,
    run: Option<Res<RoguelikeRun>>,
    player_q: Query<&Transform, (With<PlayerControlled>, Without<AiControlled>)>,
    bots: Query<(Entity, &Transform, &FighterAi, &Aircraft, &DamageModel), With<AiControlled>>,
    mut compass: Query<
        (&mut Text, &mut TextFont),
        (With<CompassText>, Without<ObjectiveText>, Without<RadarTargetInfo>),
    >,
    mut objective: Query<
        (&mut Text, &mut TextFont, &mut TextColor),
        (With<ObjectiveText>, Without<CompassText>, Without<RadarTargetInfo>),
    >,
    mut target_info: Query<
        (&mut Text, &mut TextFont),
        (With<RadarTargetInfo>, Without<CompassText>, Without<ObjectiveText>),
    >,
    mut blips: Query<(&RadarBlip, &mut Node, &mut BackgroundColor)>,
) {
    let Ok(p_tf) = player_q.single() else {
        return;
    };
    let cjk = font.as_ref().is_some_and(|f| f.supports_cjk);
    let set_font = |tf_node: &mut TextFont| {
        if let Some(ref f) = font {
            if tf_node.font != f.source {
                tf_node.font = f.source.clone();
            }
        }
    };

    // Compass heading (0 deg = North / -Z, 90 deg = East / +X)
    let fwd = p_tf.rotation * Vec3::NEG_Z;
    let hdg_rad = fwd.x.atan2(-fwd.z);
    let hdg_deg = (hdg_rad.to_degrees().rem_euclid(360.0)).round() as i32 % 360;
    let cardinal = match ((hdg_deg + 22) / 45) % 8 {
        0 => "N",
        1 => "NE",
        2 => "E",
        3 => "SE",
        4 => "S",
        5 => "SW",
        6 => "W",
        _ => "NW",
    };
    if let Ok((mut t, mut tf_node)) = compass.single_mut() {
        set_font(&mut tf_node);
        **t = format!("HDG {hdg_deg:03}  {cardinal}");
    }

    // Active Encounter Objective Header
    let total_bots = bots.iter().count();
    let live_bots = bots.iter().filter(|(_, _, ai, _, _)| !ai.downed).count();
    if let Ok((mut t, mut tf_node, mut col)) = objective.single_mut() {
        set_font(&mut tf_node);
        if let Some(r) = run.as_deref().filter(|r| r.active) {
            if let Some(enc) = r.active_encounter.as_ref() {
                let hold = state.as_ref().map_or(0.0, |s| s.bailout_hold);
                let goal = r.objective;
                **t = if hold > 0.0 {
                    let pct = (hold * 100.).min(100.);
                    if cjk { format!("跳伞  {pct:.0}%    松开 J 取消") }
                    else { format!("BAILING OUT  {pct:.0}%   Release J to cancel") }
                } else if goal == Objective::Breakaway && live_bots > 0 && live_bots < total_bots {
                    let nearest = bots.iter().filter(|(_, _, ai, _, _)| !ai.downed)
                        .map(|(_, tf, _, _, _)| tf.translation.distance(p_tf.translation))
                        .fold(f32::INFINITY, f32::min);
                    let tip = if cjk { "脱离敌机或全歼" } else { "Break away or clear the sky" };
                    format!("{tip}    {nearest:.0} / {:.0} m", Objective::EXIT_DISTANCE)
                } else {
                    let left = if cjk { "剩余" } else { "Left" };
                    let keys = if cjk { "H 操作" } else { "H Controls" };
                    format!("{}    /    {left} {live_bots}    /    {keys}", goal.orders(cjk))
                };
                *col = TextColor(match enc.tier {
                    RoomTier::Skirmish => ACCENT_CYAN,
                    RoomTier::Event => ACCENT_ORANGE,
                    RoomTier::MiniBoss => ACCENT_GOLD,
                    RoomTier::BigBoss => ACCENT_CRIMSON,
                    RoomTier::RepairHangar => ACCENT_GREEN,
                    RoomTier::BlackMarket => ACCENT_GOLD,
                });
            }
        } else if total_bots > 0 {
            **t = if cjk {
                format!("1v1 空战演习   |   剩余敌机 {live_bots}/{total_bots}")
            } else {
                format!("1v1 Air Combat   |   Bandits {live_bots}/{total_bots}")
            };
            *col = TextColor(ACCENT_GOLD);
        } else {
            **t = String::new();
        }
    }

    // Rotate enemy world deltas into player's horizontal nose-up radar frame!
    let horiz_fwd = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
    let horiz_fwd = if horiz_fwd.length_squared() < 0.01 {
        Vec3::NEG_Z
    } else {
        horiz_fwd
    };
    let horiz_right = horiz_fwd.cross(Vec3::Y).normalize_or_zero();

    let focus = assist.as_deref().and_then(|a| a.target_entity)
        .or_else(|| run.as_ref().filter(|r| r.active && r.objective == Objective::Intercept)
            .and_then(|_| state.as_ref()?.bot_entity));
    let mut live_list: Vec<_> = bots
        .iter()
        .filter(|(_, _, ai, _, _)| !ai.downed)
        .map(|(id, btf, ai, ac, dmg)| {
            let delta = btf.translation - p_tf.translation;
            let dist = delta.length();
            let rx = delta.dot(horiz_right);
            let rz = delta.dot(horiz_fwd); // +rz = ahead = radar UP (-Y)
            (dist, Vec2::new(rx, -rz), ai, ac, dmg, Some(id) == focus)
        })
        .collect();
    live_list.sort_by(|a, b| b.5.cmp(&a.5).then_with(|| a.0.total_cmp(&b.0)));

    let half = RADAR_SIZE * 0.5;
    let max_px = half - 8.0;
    for (blip, mut node, mut bg) in &mut blips {
        if let Some((_, rel, ai, _, _, focused)) = live_list.get(blip.0) {
            let mut offset = (*rel / RADAR_RANGE_M) * max_px;
            if offset.length() > max_px {
                offset = offset.normalize_or_zero() * max_px;
            }
            node.left = px(half + offset.x - 4.0);
            node.top = px(half + offset.y - 4.0);
            node.display = Display::Flex;
            let is_big = ai.callsign.contains("旗舰") || ai.callsign.contains("BOSS");
            let is_mini = ai.callsign.contains('★') || ai.callsign.contains("ACE");
            *bg = BackgroundColor(if *focused { ACCENT_GOLD } else if is_big {
                ACCENT_CRIMSON
            } else if is_mini {
                ACCENT_GOLD
            } else {
                ACCENT_RED
            });
        } else {
            node.display = Display::None;
        }
    }

    // Compact Priority Target Intent Card right beneath the Radar
    if let Ok((mut t, mut tf_node)) = target_info.single_mut() {
        set_font(&mut tf_node);
        if let Some((dist, _, ai, ac, dmg, _)) = live_list.first() {
            let hp_pct = (dmg.overall_integrity() * 100.0).round() as i32;
            let cur = if cjk { ai.current.label_zh() } else { ai.current.label_ascii() };
            let next = match ai.planned {
                Some(p) => {
                    let lbl = if cjk { p.action.label_zh() } else { p.action.label_ascii() };
                    format!("{lbl} ({:.1}s)", p.execute_in.max(0.0))
                }
                None => if cjk { "保持".into() } else { "Hold".into() },
            };
            **t = if cjk {
                format!(
                    "目标  {}\n距 {:.0}m | HP {hp_pct}% | {:.0}km/h\n机动: {cur}\n下步: {next}",
                    ai.callsign,
                    dist,
                    ac.ias * 3.6
                )
            } else {
                format!(
                    "TGT: {}\n{:.0}m | HP {hp_pct}% | {:.0}km/h\nNow: {cur}\nNext: {next}",
                    ai.callsign,
                    dist,
                    ac.ias * 3.6
                )
            };
        } else {
            **t = if cjk { "空域清空！".into() } else { "Airspace Clear!".into() };
        }
    }
}

fn update_damage_paperdoll(
    font: Option<Res<NameplateFont>>,
    ground: Option<Res<crate::world::Ground>>,
    player: Query<(&DamageModel, &Aircraft, &Transform), With<PlayerControlled>>,
    mut boxes: Query<(&DamagePartBox, &mut BackgroundColor)>,
    mut summary: Query<(&mut Text, &mut TextFont), With<DamageSummaryText>>,
) {
    let Ok((dmg, ac, tf)) = player.single() else {
        return;
    };
    for (part_box, mut bg) in &mut boxes {
        *bg = BackgroundColor(integrity_color(dmg.integrity(part_box.0)));
    }
    if let Ok((mut t, mut tf_node)) = summary.single_mut() {
        if let Some(ref f) = font {
            if tf_node.font != f.source {
                tf_node.font = f.source.clone();
            }
        }
        let cjk = font.as_ref().is_some_and(|f| f.supports_cjk);
        let pct = (dmg.overall_integrity() * 100.0).round() as i32;
        let terrain_y = ground
            .as_deref()
            .map_or(0.0, |g| g.height_at(tf.translation.x, tf.translation.z));
        let bail_warn = dmg.evaluate_unrecoverable(tf, ac, terrain_y).is_some();
        let fire_tag = if dmg.on_fire {
            if cjk { " [起火!]" } else { " [FIRE!]" }
        } else {
            ""
        };
        let bail_line = if bail_warn {
            if cjk { "\n!! 无法拉起 · 长按 J 跳伞 !!" } else { "\n!! UNRECOVERABLE - HOLD J !!" }
        } else {
            ""
        };
        **t = if cjk {
            format!(
                "机体 {pct}%{fire_tag} | 飞行员 {:.0}%\n引擎 {:.0}%  机身 {:.0}%\n左翼 {:.0}%  右翼 {:.0}%  尾 {:.0}%{bail_line}",
                dmg.integrity(AircraftPart::Pilot) * 100.0,
                dmg.integrity(AircraftPart::Engine) * 100.0,
                dmg.integrity(AircraftPart::Fuselage) * 100.0,
                dmg.integrity(AircraftPart::LeftWing) * 100.0,
                dmg.integrity(AircraftPart::RightWing) * 100.0,
                dmg.integrity(AircraftPart::Tail) * 100.0,
            )
        } else {
            format!(
                "Hull {pct}%{fire_tag} | Pilot {:.0}%\nEng {:.0}%  Fus {:.0}%\nLW {:.0}%  RW {:.0}%  Tail {:.0}%{bail_line}",
                dmg.integrity(AircraftPart::Pilot) * 100.0,
                dmg.integrity(AircraftPart::Engine) * 100.0,
                dmg.integrity(AircraftPart::Fuselage) * 100.0,
                dmg.integrity(AircraftPart::LeftWing) * 100.0,
                dmg.integrity(AircraftPart::RightWing) * 100.0,
                dmg.integrity(AircraftPart::Tail) * 100.0,
            )
        };
    }
}

/// Show compact pitch / roll / yaw surface deflection bars, bottom right.
fn update_controls(
    aircraft: Query<&Aircraft, With<PlayerControlled>>,
    mut text: Query<&mut Text, With<ControlsText>>,
) {
    let Ok(mut text) = text.single_mut() else {
        return;
    };
    let Ok(aircraft) = aircraft.single() else {
        **text = String::new();
        return;
    };
    let controls = aircraft.controls;
    **text = format!(
        "Pitch {:+4.0}%  {}\nRoll  {:+4.0}%  {}\nYaw   {:+4.0}%  {}",
        controls.pitch * 100.0,
        control_bar(controls.pitch),
        controls.roll * 100.0,
        control_bar(controls.roll),
        controls.yaw * 100.0,
        control_bar(controls.yaw),
    );
}

/// A centred bar for a control input: `-1.0` fills to the left, `+1.0` to the
/// right, `0.0` is empty.
fn control_bar(value: f32) -> String {
    const HALF: usize = 4;
    let value = value.clamp(-1.0, 1.0);
    let filled = (value.abs() * HALF as f32).round() as usize;
    let mut bar = String::with_capacity(2 * HALF + 2);
    bar.push('[');
    for cell in 0..(2 * HALF) {
        let on = if value >= 0.0 {
            cell >= HALF && cell < HALF + filled
        } else {
            cell >= HALF - filled && cell < HALF
        };
        bar.push(if on { '#' } else { '-' });
    }
    bar.push(']');
    bar
}

#[cfg(test)]
mod tests {
    use super::control_bar;

    #[test]
    fn control_bar_is_centred_and_signed() {
        assert_eq!(control_bar(0.0), "[--------]");
        assert_eq!(control_bar(1.0), "[----####]");
        assert_eq!(control_bar(-1.0), "[####----]");
        assert_eq!(control_bar(0.5), "[----##--]");
        assert_eq!(control_bar(-0.5), "[--##----]");
        // Out-of-range values clamp rather than panic.
        assert_eq!(control_bar(5.0), "[----####]");
    }
}
