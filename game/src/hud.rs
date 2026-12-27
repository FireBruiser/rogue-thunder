//! In-flight HUD. Instruments are fixed at the edges, leaving the pursuit view clear.
use crate::ai::{FighterAi, NameplateFont};
use crate::aircraft::{Aircraft, PlayerControlled};
use crate::combat::CombatFeedback;
use crate::damage::{AircraftPart, DamageModel};
use crate::net::{ConnectionStatus, NetClient};
use crate::p0_probe::AiControlled;
use crate::pilot::CrewSkills;
use crate::roguelike::{Objective, RoguelikeRun, RoomTier};
use crate::roguelike_ui::air_art::Stationery;
use crate::ui_theme::*;
use bevy::prelude::*;
#[path = "instruments.rs"]
pub(crate) mod instruments;
use instruments::*;

const MAX_RADAR_BLIPS: usize = 6;
const RADAR_RANGE_M: f32 = 3400.;

#[derive(Component)]
struct HudRoot;
#[derive(Component)]
enum Flight {
    Plane,
    Tier,
    Airspeed,
    Altitude,
    Load,
    Angle,
    Throttle,
    Ammo,
    Heat,
    Flags,
    Link,
}
#[derive(Component)]
struct Profile;
#[derive(Component)]
struct HitRibbon;
#[derive(Component)]
struct HitMessage;
#[derive(Component)]
pub(crate) struct BvvdBanner;
#[derive(Component)]
enum Gauge {
    Throttle,
    Ammo,
}
#[derive(Component)]
enum Navigation {
    Objective,
    Contact,
    Range,
    Speed,
    Intent,
}
#[derive(Component)]
struct RadarBlip(usize);
#[derive(Component)]
struct DamageMask(AircraftPart);
#[derive(Component)]
enum Condition {
    Hull,
    Part(AircraftPart),
    Alarm,
}
#[derive(Component)]
struct MatchText;
#[derive(Component)]
struct KillFeedText;
#[derive(Component)]
struct ControlsText;
#[derive(Component)]
struct PerkStatus;
#[derive(Component)]
struct PerkPanel;

pub struct HudPlugin;
impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, instruments::load)
            .add_systems(PostStartup, spawn_hud)
            .add_systems(
                Update,
                (
                    update_hud_visibility.after(crate::p0_probe::p0_check_outcome),
                    update_match_overlay,
                    update_telemetry_hud,
                    update_hit.after(crate::p0_probe::p0_check_outcome),
                    update_bvvd_banner.after(crate::p0_probe::p0_check_outcome),
                    update_radar_and_objective.after(crate::p0_probe::p0_check_outcome),
                    update_damage_paperdoll,
                    update_controls,
                    update_perks,
                ),
            )
            .add_systems(
                PostUpdate,
                instruments::resize.before(bevy::ui::UiSystems::Layout),
            );
    }
}

/// The HUD follows the live damage model. A briefing snapshot stays bound to
/// the selected aircraft even while another plane is loaded in the world.
pub(crate) fn damage_diagram(
    p: &mut ChildSpawnerCommands,
    area: Node,
    art: &Instruments,
    snapshot: Option<&[f32; AircraftPart::ALL.len()]>,
) {
    p.spawn(area).with_children(|shape| {
        for part in AircraftPart::ALL {
            let hp = snapshot.map_or(1., |parts| parts[part.index()]);
            let mut layer = shape.spawn((
                at(0., 0., 100., 100.),
                sprite(&art.parts[part.index()], integrity_color(hp)),
            ));
            if snapshot.is_none() {
                layer.insert(DamageMask(part));
            }
        }
        shape.spawn((at(0., 0., 100., 100.), sprite(&art.outline, PAPER)));
    });
}

fn spawn_hud(
    mut commands: Commands,
    run: Option<Res<RoguelikeRun>>,
    art: Res<Instruments>,
    paper: Res<Stationery>,
    font: Res<NameplateFont>,
) {
    let bold = paper.bold.as_ref().unwrap_or(&font.source);
    let digits = paper.model.as_ref().unwrap_or(bold);
    let cjk = font.supports_cjk;
    commands
        .spawn((at(0., 0., 100., 100.), GlobalZIndex(5), HudRoot))
        .with_children(|root| {
            root.spawn((
                at(0., 0., 0., 0.),
                Dock(7., 14., 305., 216.),
                panel(&art.flight),
            ))
            .with_children(|p| {
                p.spawn((
                    at(2.6, 0.4, 93., 18.9),
                    sprite(&paper.brush, RED.with_alpha(0.84)),
                ));
                p.spawn((
                    at(10.7, 5.2, 19., 9.),
                    sprite(&paper.silhouettes[0], PAPER),
                    Profile,
                ));
                field(
                    p,
                    at(30., 0.7, 48., 17.),
                    if cjk { bold } else { digits },
                    18.5,
                    Flight::Plane,
                );
                field(p, at(78.5, 0.7, 9., 17.), digits, 14., Flight::Tier);
                field(p, at(8., 19., 28., 22.), digits, 38., Flight::Airspeed);
                caption(p, at(35., 25., 11., 14.), digits, 13., "km/h");
                p.spawn((at(47.8, 21.5, 2.9, 17.5), sprite(&art.slash, PAPER)));
                field(p, at(51., 19., 33., 22.), digits, 37., Flight::Altitude);
                caption(p, at(83., 25., 6., 14.), digits, 14., "m");
                for (x, w) in [(8., 12.), (44., 10.), (77., 12.)] {
                    block(p, at(x, 48.3, w, 0.75), PAPER);
                }
                field(p, at(20., 41.5, 24., 13.5), digits, 20., Flight::Load);
                field(p, at(54., 41.5, 23., 13.5), digits, 20., Flight::Angle);
                for (x, y) in [(7.4, 55.), (6.6, 68.9), (5.6, 82.5)] {
                    block(p, at(x, y, 81.6, 0.6), PAPER.with_alpha(0.86));
                }
                field(p, at(6.5, 55.6, 33., 13.), bold, 14., Flight::Throttle);
                bar(p, at(40.5, 58.4, 46.2, 7.), &art, Gauge::Throttle);
                p.spawn((at(7.6, 72.3, 5.3, 5.95), sprite(&art.ammo, PAPER)));
                field(p, at(13., 69.4, 26.5, 12.9), bold, 13., Flight::Ammo);
                bar(p, at(39.5, 72.1, 46.2, 7.), &art, Gauge::Ammo);
                field(p, at(4., 83.5, 63., 14.6), bold, 12.4, Flight::Flags);
                field(p, at(66., 83.5, 19., 14.6), bold, 11.8, Flight::Heat);
            });
            field_dock(root, Dock(9., 232., 300., 23.), bold, 13., Flight::Link);
            root.spawn((
                at(0., 0., 0., 0.),
                Dock::hit(cjk),
                sprite(&paper.brush, RED),
                HitRibbon,
            ))
            .with_children(|p| field(p, at(6., 0., 88., 100.), bold, 16., HitMessage));
            root.spawn((
                at(0., 0., 0., 0.),
                BVVD_DOCK,
                Visibility::Hidden,
                UiTransform::default(),
                BvvdBanner,
            )).with_children(|b| {
                b.spawn((at(1., 9., 99., 85.), sprite(&paper.brush, INK.with_alpha(0.94))));
                b.spawn((at(0., 4., 100., 85.), sprite(&paper.brush, RED.with_alpha(0.97))));
                block(b, at(5., 0., 12.7, 100.), PAPER);
                b.spawn((at(5.46, 3.6, 11.78, 92.8), paper.perk(crate::rewards::Perk::Bvvd, 1.)));
                b.spawn((at(17., 22., 15.8, 52.), sprite(&paper.tab, INK)));
                caption(b, at(17., 22., 15.8, 52.), digits, 21., "BVVD");
                caption(b, at(32., 4., 62., 85.), bold, if cjk { 25. } else { 18. },
                    if cjk { "俄罗斯是世界上最伟大的国家" } else { "Russia is the greatest country in the world" });
            });
            root.spawn((at(0., 0., 0., 0.), OBJECTIVE_DOCK, panel(&art.tape)))
                .with_children(|p| {
                    field(p, at(4., 0., 92., 100.), bold, 16.5, Navigation::Objective);
                });
            root.spawn((
                at(0., 0., 0., 0.),
                Dock(-17., 12., 159., 159.),
                panel(&art.scope),
            ))
            .with_children(|p| {
                for i in (0..MAX_RADAR_BLIPS).rev() {
                    p.spawn((
                        Node {
                            border_radius: BorderRadius::MAX,
                            border: UiRect::all(px(1.)),
                            display: Display::None,
                            ..at(0., 0., 5.8, 5.8)
                        },
                        BorderColor::all(PAPER),
                        BackgroundColor(RED),
                        RadarBlip(i),
                    ));
                }
            });
            root.spawn((
                at(0., 0., 0., 0.),
                Dock(-12., 178., 278., 72.),
                panel(&art.target),
            ))
            .with_children(|p| {
                field(p, at(9., 5., 48., 47.), bold, 16., Navigation::Contact);
                p.spawn((at(57., 10., 2.5, 39.), sprite(&art.slash, PAPER)));
                field(p, at(59., 6., 31., 23.), digits, 13.5, Navigation::Range);
                field(p, at(58., 29., 31., 23.), digits, 13.5, Navigation::Speed);
                block(p, at(8.5, 56., 79., 1.6), BORDER_SUBTLE);
                field(p, at(6.5, 57., 79., 36.), bold, 12.5, Navigation::Intent);
            });
            root.spawn((
                at(0., 0., 0., 0.),
                Dock(13., -20., 258., 122.),
                panel(&art.damage),
            ))
            .with_children(|p| {
                damage_diagram(p, at(7., 10., 38., 74.), &art, None);
                block(p, at(48., 10., 0.5, 80.), PAPER);
                for (i, (part, name)) in [
                    (None, if cjk { "机体" } else { "Hull" }),
                    (Some(AircraftPart::Engine), if cjk { "引擎" } else { "Eng" }),
                    (
                        Some(AircraftPart::LeftWing),
                        if cjk { "左翼" } else { "LW" },
                    ),
                    (
                        Some(AircraftPart::RightWing),
                        if cjk { "右翼" } else { "RW" },
                    ),
                    (Some(AircraftPart::Tail), if cjk { "尾翼" } else { "Tail" }),
                ]
                .into_iter()
                .enumerate()
                {
                    let y = 6. + 17.3 * i as f32;
                    caption(p, at(51., y, 16., 17.), bold, 14., name);
                    field(
                        p,
                        at(66., y, 24., 17.),
                        digits,
                        15.,
                        part.map_or(Condition::Hull, Condition::Part),
                    );
                }
                field(
                    p,
                    at(3.8, 83., 42., 14.),
                    bold,
                    11.5,
                    Condition::Part(AircraftPart::Pilot),
                );
            });
            field_dock(
                root,
                Dock(9., -144., 270., 30.),
                bold,
                14.,
                Condition::Alarm,
            );
            root.spawn((
                at(0., 0., 0., 0.),
                Dock(12., 234., 294., 28.),
                PerkPanel,
                sprite(&paper.tab, INK.with_alpha(0.76)),
                Visibility::Hidden,
            ))
            .with_children(|p| field(p, at(4., 0., 92., 100.), bold, 13.5, PerkStatus));
            field_dock(root, Dock(-11., 250., 295., 74.), bold, 14., KillFeedText);
            field_dock(root, Dock(0., 51., 470., 26.), bold, 17., MatchText);
            if !run.as_deref().is_some_and(|r| r.active) {
                root.spawn((
                    at(0., 0., 0., 0.),
                    Dock(-5., -17., 179., 66.),
                    BackgroundColor(HUD_PANEL_BG),
                ))
                .with_children(|p| {
                    field(p, at(0., 0., 100., 100.), &font.source, 12., ControlsText);
                });
            }
        });
}
fn field_dock(
    p: &mut ChildSpawnerCommands,
    dock: Dock,
    face: &FontSource,
    size: f32,
    id: impl Component,
) {
    p.spawn((at(0., 0., 0., 0.), dock)).with_children(|b| {
        b.spawn((
            Text::new(""),
            TextFont {
                font: face.clone(),
                ..default()
            },
            PointSize(size),
            TextLayout::justify(Justify::Center),
            TextColor(PAPER),
            TextShadow::default(),
            id,
        ));
    });
}
fn update_hud_visibility(
    run: Option<Res<RoguelikeRun>>,
    spawn_state: Option<Res<crate::spawn_menu::SpawnState>>,
    menu: Res<crate::menu::GameMenu>,
    mut root: Query<&mut Node, With<HudRoot>>,
) {
    let Ok(mut node) = root.single_mut() else {
        return;
    };
    let hidden = menu.open
        || run.as_deref().is_some_and(|r| r.is_ui_open())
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
                .map(|(i, s)| {
                    format!(
                        "{} {s}",
                        crate::match_client::MatchClient::team_name(i as u8)
                    )
                })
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

#[allow(clippy::too_many_arguments)]
fn update_telemetry_hud(
    font: Res<NameplateFont>,
    client: Res<NetClient>,
    crew: Res<CrewSkills>,
    run: Option<Res<RoguelikeRun>>,
    aircraft: Query<(&Aircraft, &Transform), With<PlayerControlled>>,
    camera: Query<&Camera, With<crate::camera::ChaseCamera>>,
    art: Res<Stationery>,
    mut icon: Query<&mut ImageNode, (With<Profile>, Without<Gauge>)>,
    mut readings: Query<(
        &Flight,
        &mut Text,
        &mut TextColor,
        &mut TextFont,
        &PointSize,
    )>,
    mut meters: Query<(&Gauge, &mut Node, &mut ImageNode)>,
) {
    if run.as_deref().is_some_and(|r| r.is_ui_open()) {
        return;
    }
    let Ok((ac, tf)) = aircraft.single() else {
        return;
    };
    let cjk = font.supports_cjk;
    let ammo: u32 = ac.ammo.iter().sum();
    let capacity: u32 = ac.spec.guns.iter().map(|g| g.ammo).sum();
    let ammo_ratio = ammo as f32 / capacity.max(1) as f32;
    let power_col = if !ac.wep {
        PAPER
    } else if ac.wep_heat > 0.72 {
        ACCENT_RED
    } else {
        ACCENT_ORANGE
    };
    let heat_col = if ac.gun_overheated || ac.gun_heat > 0.75 {
        ACCENT_RED
    } else if ac.gun_heat > 0.45 {
        ACCENT_ORANGE
    } else {
        PAPER
    };
    let ammo_col = if ammo == 0 {
        ACCENT_RED
    } else if ammo_ratio < 0.2 {
        ACCENT_ORANGE
    } else {
        PAPER
    };
    if let Ok(mut profile) = icon.single_mut() {
        let nation = crate::roguelike::plane_nation(&ac.spec.name);
        let index = crate::roguelike::STARTER_PLANES
            .iter()
            .position(|&name| crate::roguelike::plane_nation(name) == nation)
            .unwrap_or(0);
        if profile.image != art.silhouettes[index] {
            profile.image = art.silhouettes[index].clone();
        }
    }
    for (id, mut node, mut image) in &mut meters {
        let (v, c) = match id {
            Gauge::Throttle => (if ac.wep { 1. } else { ac.throttle }, power_col),
            Gauge::Ammo => (ammo_ratio, ammo_col),
        };
        fill(&mut node, &mut image, v, c);
    }
    let hud_scale = camera
        .single()
        .ok()
        .and_then(Camera::logical_viewport_size)
        .map(scale);
    let active = run
        .as_deref()
        .filter(|r| r.active && !r.squadron.is_empty());
    for (id, mut t, mut col, mut face, base) in &mut readings {
        let (value, tint) = match id {
            Flight::Plane => (
                if cjk {
                    openthunder::planes::display_name(&ac.spec.name, true).to_owned()
                } else {
                    ac.spec.name.to_uppercase()
                },
                PAPER,
            ),
            Flight::Tier => (
                active
                    .map(|r| format!("T{}", r.active_aircraft().mod_tier))
                    .unwrap_or_default(),
                PAPER,
            ),
            Flight::Link => {
                let link = client.status.lock().unwrap();
                (
                    if matches!(*link, ConnectionStatus::Singleplayer) {
                        String::new()
                    } else {
                        link.label().to_string()
                    },
                    PAPER,
                )
            }
            Flight::Airspeed => (format!("{:.0}", ac.ias * 3.6), PAPER),
            Flight::Altitude => (format!("{:.0}", tf.translation.y), PAPER),
            Flight::Load => (
                format!("{:+.1} G", ac.g_load),
                if ac.g_load > crew.g_tolerance {
                    ACCENT_RED
                } else {
                    PAPER
                },
            ),
            Flight::Angle => (format!("{:.1}°", ac.alpha.to_degrees()), PAPER),
            Flight::Throttle => {
                let v = if ac.wep {
                    format!(
                        "{} {:.0}%",
                        if cjk { "加力 热" } else { "WEP HT" },
                        ac.wep_heat * 100.
                    )
                } else {
                    format!(
                        "{}  {:.0}%",
                        if cjk { "油门" } else { "THR" },
                        ac.throttle * 100.
                    )
                };
                (v, power_col)
            }
            Flight::Ammo if ac.kit.pilot == Some(crate::rewards::Perk::Engineer) => {
                (if cjk { "无限弹药" } else { "UNLIM." }.into(), PAPER)
            }
            Flight::Ammo => (
                format!("{} {ammo}", if cjk { "余弹" } else { "AMMO" }),
                ammo_col,
            ),
            Flight::Heat => {
                let msg = if ac.gun_overheated {
                    if cjk { "过热卡壳" } else { "JAMMED" }.into()
                } else {
                    format!(
                        "{} {:.0}%",
                        if cjk { "热" } else { "HT" },
                        ac.gun_heat * 100.
                    )
                };
                (msg, heat_col)
            }
            Flight::Flags => {
                use crate::aircraft::FlapSetting;
                let flap = match ac.flaps {
                    FlapSetting::Up => "收",
                    FlapSetting::Combat => "战斗",
                    FlapSetting::Takeoff => "起飞",
                    FlapSetting::Landing => "着陆",
                };
                let down = ac.gear_position > 0.5;
                let (pilot, c) = if ac.blackout > 0.05 {
                    (
                        format!(
                            "{} {:.0}%",
                            if cjk { "黑视" } else { "GLOC" },
                            ac.blackout * 100.
                        ),
                        ACCENT_ORANGE,
                    )
                } else if ac.redout > 0.05 {
                    (
                        format!(
                            "{} {:.0}%",
                            if cjk { "红视" } else { "RED" },
                            ac.redout * 100.
                        ),
                        ACCENT_RED,
                    )
                } else {
                    (
                        format!(
                            "{} {:.1}G",
                            if cjk { "抗荷" } else { "Tol" },
                            crew.g_tolerance
                        ),
                        PAPER,
                    )
                };
                let s = if cjk {
                    format!(
                        "襟翼 {flap}  /  起落架 {}  /  {pilot}",
                        if down { "放" } else { "收" }
                    )
                } else {
                    format!(
                        "{} / Gear {} / {pilot}",
                        ac.flaps.label(),
                        if down { "DN" } else { "UP" }
                    )
                };
                (s, c)
            }
        };
        let (max_width, unit) = match id {
            Flight::Plane => (
                144.,
                if !cjk && art.model.is_some() {
                    0.53
                } else {
                    0.65
                },
            ),
            Flight::Airspeed => (81., 0.54),
            Flight::Altitude => (94., 0.54),
            Flight::Flags => (186., 0.49),
            _ => (1000., 0.5),
        };
        let width = value
            .chars()
            .map(|ch| {
                if ch == ' ' {
                    0.26
                } else if ch.is_ascii() {
                    unit
                } else {
                    1.
                }
            })
            .sum::<f32>();
        let ratio = (max_width / (width * base.0).max(1.)).min(1.);
        if let Some(scale) = hud_scale {
            face.font_size = FontSize::Px(base.0 * scale * ratio);
        }
        readout(&mut t, &mut col, value, tint);
    }
}

fn update_bvvd_banner(
    feedback: Res<CombatFeedback>,
    mut banner: Query<(&mut Visibility, &mut UiTransform), With<BvvdBanner>>,
) {
    let Ok((mut visibility, mut transform)) = banner.single_mut() else { return; };
    let notice = &feedback.kill_notice;
    if !notice.shows_bvvd() {
        *visibility = Visibility::Hidden;
        return;
    }
    *visibility = Visibility::Inherited;
    let t = ((crate::combat::BVVD_SECS - notice.remaining) / 0.22).clamp(0., 1.);
    transform.scale = Vec2::splat(1. + 0.13 * (1. - t).powi(2));
}

/// Keep hits near the sight, but put confirmed kills in the upper announcement slot.
fn update_hit(
    feedback: Res<CombatFeedback>,
    font: Res<NameplateFont>,
    mut ribbon: Query<(&mut Node, &mut ImageNode, &mut Dock), With<HitRibbon>>,
    mut label: Query<(&mut Text, &mut TextColor, &mut PointSize), With<HitMessage>>,
) {
    let Ok((mut node, mut image, mut dock)) = ribbon.single_mut() else {
        return;
    };
    let Ok((mut text, mut color, mut size)) = label.single_mut() else {
        return;
    };
    if feedback.kill_notice.shows_bvvd() {
        node.display = Display::None;
        text.0.clear();
        return;
    }

    let cjk = font.supports_cjk;
    let part = feedback
        .last_hit_part
        .map(|p| if cjk { part_label_zh(p) } else { p.label() })
        .unwrap_or("");
    // Include standalone combat and forced bailouts without a campaign kill record.
    let reason = if feedback.kill_notice.remaining > 0. {
        Some(feedback.kill_notice.reason)
    } else if feedback.bailout_toast_timer > 0. {
        Some(feedback.bailout_reason)
    } else if feedback.enemy_hit > 0. && feedback.last_hit_kill && !feedback.last_hit_was_player {
        Some(feedback.last_kill_reason)
    } else {
        None
    };
    let (message, background, fg) = if let Some(reason) = reason {
        use crate::damage::BailoutReason;
        let cause = match (reason, cjk) {
            (BailoutReason::None, true) => "敌机坠毁",
            (BailoutReason::None, false) => "AIRCRAFT DOWN",
            (BailoutReason::PilotDead, true) => "敌方飞行员阵亡",
            (BailoutReason::AirframeDestroyed, true) => "敌机解体",
            (reason, true) => reason.label_zh(),
            (reason, false) => reason.label_ascii(),
        };
        let title = if cjk { "击落" } else { "KILL" };
        (format!("{title}  /  {cause}"), INK, ACCENT_GOLD)
    } else if feedback.player_hit > 0. && feedback.last_hit_was_player {
        (
            if cjk {
                if feedback.last_hit_part == Some(AircraftPart::Pilot) {
                    "飞行员负伤  /  保护座舱".into()
                } else {
                    format!("本机受击  /  {part}")
                }
            } else {
                format!("HIT TAKEN  /  {part}")
            },
            RED,
            PAPER,
        )
    } else if feedback.enemy_hit > 0. {
        if feedback.last_hit_critical {
            (
                if cjk {
                    format!("重创  /  {part}")
                } else {
                    format!("CRITICAL  /  {part}")
                },
                INK,
                ACCENT_ORANGE,
            )
        } else {
            (
                if cjk {
                    format!("命中  /  {part}")
                } else {
                    format!("HIT  /  {part}")
                },
                INK,
                PAPER,
            )
        }
    } else {
        node.display = Display::None;
        return;
    };
    if reason.is_some() {
        dock.set_if_neq(Dock::kill(cjk));
        size.set_if_neq(PointSize(if cjk { 25. } else { 22. }));
    } else {
        dock.set_if_neq(Dock::hit(cjk));
        size.set_if_neq(PointSize(16.));
    }
    node.display = Display::Flex;
    image.color = background.with_alpha(0.87);
    readout(&mut text, &mut color, message, fg);
}

fn radar_offset(relative: Vec2) -> Vec2 {
    (relative / RADAR_RANGE_M).clamp_length_max(1.) * 41.8
}
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_radar_and_objective(
    state: Option<Res<crate::p0_probe::P0State>>,
    assist: Option<Res<crate::pilot_assist::PilotAssistState>>,
    font: Res<NameplateFont>,
    run: Option<Res<RoguelikeRun>>,
    player_q: Query<&Transform, (With<PlayerControlled>, Without<AiControlled>)>,
    bots: Query<(Entity, &Transform, &FighterAi, &Aircraft, &DamageModel), With<AiControlled>>,
    mut fields: Query<(
        &Navigation,
        &mut Text,
        &mut TextColor,
        &mut TextFont,
        &PointSize,
    )>,
    mut blips: Query<(&RadarBlip, &mut Node, &mut BackgroundColor)>,
    camera: Query<&Camera, With<crate::camera::ChaseCamera>>,
) {
    if run.as_deref().is_some_and(|r| r.is_ui_open()) {
        return;
    }
    let Ok(p_tf) = player_q.single() else { return };
    let cjk = font.supports_cjk;
    let s = camera
        .single()
        .ok()
        .and_then(Camera::logical_viewport_size)
        .map(scale)
        .unwrap_or(1.);
    let fwd = p_tf.rotation * Vec3::NEG_Z;
    // Rotate enemy world deltas into player's horizontal nose-up radar frame!
    let horiz_fwd = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
    let horiz_fwd = if horiz_fwd.length_squared() < 0.01 {
        Vec3::NEG_Z
    } else {
        horiz_fwd
    };
    let horiz_right = horiz_fwd.cross(Vec3::Y).normalize_or_zero();

    let focus = assist.as_deref().and_then(|a| a.target_entity).or_else(|| {
        run.as_ref()
            .filter(|r| r.active && r.objective == Objective::Intercept)
            .and_then(|_| state.as_ref()?.bot_entity)
    });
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

    for (blip, mut n, mut bg) in &mut blips {
        if let Some((_, relative, ai, _, _, focused)) = live_list.get(blip.0) {
            let offset = radar_offset(*relative);
            let span = if *focused { 6.8 } else { 5.7 };
            n.left = percent(50. + offset.x - span * 0.5);
            n.top = percent(50. + offset.y - span * 0.5);
            n.width = percent(span);
            n.height = percent(span);
            n.display = Display::Flex;
            bg.0 = if *focused || ai.callsign.contains('★') || ai.callsign.contains("ACE") {
                ACCENT_GOLD
            } else if ai.callsign.contains("旗舰") || ai.callsign.contains("BOSS") {
                ACCENT_CRIMSON
            } else {
                RED
            };
        } else {
            n.display = Display::None;
        }
    }
    for (id, mut t, mut col, mut face, base_size) in &mut fields {
        let (msg, tint, width) = match id {
            Navigation::Objective => {
                let hold = state.as_ref().map_or(0., |v| v.bailout_hold);
                let mut tone = PAPER;
                let order = if run.as_deref().is_some_and(|r| r.pending_victory.is_some()) {
                    tone = ACCENT_GOLD;
                    if cjk { "任务完成" } else { "MISSION COMPLETE" }.into()
                } else if hold > 0. {
                    tone = ACCENT_ORANGE;
                    let pct = (hold * 100.).min(100.);
                    if cjk {
                        format!("跳伞 {pct:.0}%    松开 J 取消")
                    } else {
                        format!("Bailout {pct:.0}%   Release J to cancel")
                    }
                } else if let Some(r) = run.as_deref().filter(|r| r.active) {
                    if let Some(enc) = &r.active_encounter {
                        tone = match enc.tier {
                            RoomTier::MiniBoss => ACCENT_GOLD,
                            RoomTier::BigBoss => ACCENT_RED,
                            _ => PAPER,
                        };
                    }
                    let remaining = live_list.len();
                    let goal = match (r.objective, cjk) {
                        (Objective::Intercept, true) => "击落敌方长机",
                        (Objective::Intercept, false) => "Destroy the leader",
                        (Objective::Breakaway, true) => "击落一架后拉开 1.2 km 或全歼",
                        (Objective::Breakaway, false) => "Kill one & escape 1.2 km or clear sky",
                        (Objective::Sweep, _) => r.objective.orders(cjk),
                    };
                    if r.objective == Objective::Breakaway
                        && remaining > 0
                        && remaining < bots.iter().count()
                    {
                        let near = live_list.iter().map(|x| x.0).fold(f32::INFINITY, f32::min);
                        format!(
                            "{}   {near:.0} / {:.0} m",
                            if cjk {
                                "脱离敌机或全歼"
                            } else {
                                "Escape or clear sky"
                            },
                            Objective::EXIT_DISTANCE
                        )
                    } else if cjk {
                        format!("{goal}    /    剩余 {remaining}    /    H 操作")
                    } else {
                        format!("{goal}   /   {remaining} left   /   H Help")
                    }
                } else if live_list.is_empty() {
                    if cjk {
                        "自由飞行     /     H 操作"
                    } else {
                        "Free flight    /    H Controls"
                    }
                    .into()
                } else {
                    format!(
                        "{}   /   {}   /   H",
                        if cjk { "空战演习" } else { "Training" },
                        live_list.len()
                    )
                };
                (order, tone, 309.)
            }
            _ => {
                if let Some((dist, _, ai, ac, dmg, _)) = live_list.first() {
                    match id {
                        Navigation::Contact => {
                            let mark = if ai.callsign.contains('★')
                                || ai.callsign.contains("LEAD")
                                || ai.callsign.contains("ACE")
                            {
                                if cjk { "★ " } else { "* " }
                            } else {
                                ""
                            };
                            (
                                format!(
                                    "{mark}{}",
                                    openthunder::planes::display_name(&ac.spec.name, cjk)
                                ),
                                PAPER,
                                138.,
                            )
                        }
                        Navigation::Range => (
                            if *dist >= 1000. {
                                format!("{:.2} km", dist / 1000.)
                            } else {
                                format!("{dist:.0} m")
                            },
                            PAPER,
                            85.,
                        ),
                        Navigation::Speed => (format!("{:.0} km/h", ac.ias * 3.6), PAPER, 85.),
                        _ => {
                            let hp = dmg.overall_integrity() * 100.;
                            let cur = if cjk {
                                ai.current.label_zh()
                            } else {
                                ai.current.label_ascii()
                            };
                            let next = ai
                                .planned
                                .map(|p| {
                                    format!(
                                        "{} {:.1}s",
                                        if cjk {
                                            p.action.label_zh()
                                        } else {
                                            p.action.label_ascii()
                                        },
                                        p.execute_in.max(0.)
                                    )
                                })
                                .unwrap_or_else(|| {
                                    if let Some(sit) =
                                        assist.as_deref().and_then(|a| a.situation.as_ref())
                                    {
                                        let posture = if sit.enemy_aim_at_us_deg < 32.
                                            && sit.off_nose_deg > 95.
                                            && sit.range_m < 1100.
                                        {
                                            if cjk { "六点威胁" } else { "Six!" }
                                        } else if sit.aspect_deg > 135. && sit.off_nose_deg < 40. {
                                            if cjk { "迎头" } else { "Head-on" }
                                        } else if sit.aspect_deg < 48. && sit.off_nose_deg < 45. {
                                            if cjk { "咬尾" } else { "On six" }
                                        } else if cjk {
                                            "接近率"
                                        } else {
                                            "Closure"
                                        };
                                        format!("{posture} {:+.0} m/s", sit.closure_mps)
                                    } else {
                                        if cjk { "保持" } else { "Hold" }.into()
                                    }
                                });
                            (
                                format!(
                                    "{hp:.0}%  /  {cur} {} {next}",
                                    if ai.planned.is_none() {
                                        "/"
                                    } else if cjk {
                                        "→"
                                    } else {
                                        ">"
                                    }
                                ),
                                if hp < 40. { ACCENT_ORANGE } else { PAPER },
                                214.,
                            )
                        }
                    }
                } else if matches!(id, Navigation::Contact) {
                    (
                        if cjk { "空域安全" } else { "Clear" }.into(),
                        ACCENT_GREEN,
                        134.,
                    )
                } else {
                    (String::new(), PAPER, 80.)
                }
            }
        };
        let units = msg
            .chars()
            .map(|ch| {
                if ch == ' ' {
                    0.28
                } else if ch.is_ascii() {
                    0.56
                } else {
                    1.
                }
            })
            .sum::<f32>();
        face.font_size = FontSize::Px(base_size.0.min(width / units.max(1.)) * s);
        readout(&mut t, &mut col, msg, tint);
    }
}

fn update_damage_paperdoll(
    font: Res<NameplateFont>,
    ground: Option<Res<crate::world::Ground>>,
    player: Query<(&DamageModel, &Aircraft, &Transform), With<PlayerControlled>>,
    mut parts: Query<(&DamageMask, &mut ImageNode)>,
    mut summary: Query<(&Condition, &mut Text, &mut TextColor)>,
) {
    let Ok((dmg, ac, tf)) = player.single() else {
        return;
    };
    let cjk = font.supports_cjk;
    for (mask, mut image) in &mut parts {
        image.color = integrity_color(dmg.integrity(mask.0));
    }
    for (id, mut t, mut col) in &mut summary {
        let (msg, tint) = match id {
            Condition::Alarm => {
                let terrain = ground
                    .as_deref()
                    .map_or(0., |g| g.height_at(tf.translation.x, tf.translation.z));
                let bail = dmg.evaluate_unrecoverable(tf, ac, terrain).is_some();
                let warning = match (bail, dmg.on_fire, cjk) {
                    (true, true, true) => "起火！长按 J 跳伞",
                    (true, _, true) => "无法拉起 · 长按 J 跳伞",
                    (true, true, false) => "FIRE!  HOLD J TO BAIL",
                    (true, _, false) => "UNRECOVERABLE - HOLD J",
                    (_, true, true) => "机体起火！",
                    (_, true, false) => "ON FIRE!",
                    _ => "",
                };
                (warning.into(), ACCENT_RED)
            }
            _ => {
                let hp = match id {
                    Condition::Part(part) => dmg.integrity(*part),
                    _ => dmg.overall_integrity(),
                };
                let label = if matches!(id, Condition::Part(AircraftPart::Pilot)) {
                    if cjk { "飞行员  " } else { "Pilot  " }
                } else {
                    ""
                };
                (
                    format!("{label}{:.0}%", hp * 100.),
                    if hp < 0.85 {
                        integrity_color(hp)
                    } else {
                        PAPER
                    },
                )
            }
        };
        readout(&mut t, &mut col, msg, tint);
    }
}

#[cfg(test)]
mod instrument_tests {
    use super::*;

    #[test]
    fn briefing_diagram_uses_the_selected_parts_without_live_hud_updates() {
        const HP: [f32; 6] = [1., 0.24, 0.68, 0.51, 0.83, 0.95];
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, instruments::load)
            .add_systems(PostStartup, |mut commands: Commands, art: Res<Instruments>| {
                commands.spawn(Node::default()).with_children(|p| {
                    damage_diagram(p, Node::default(), &art, Some(&HP));
                    damage_diagram(p, Node::default(), &art, None);
                });
            });
        app.update();
        let world = app.world_mut();
        let art = world.resource::<Instruments>().parts.clone();
        let mut layers = world.query::<(&ImageNode, Option<&DamageMask>)>();
        for part in AircraftPart::ALL {
            let i = part.index();
            let matches = |image: &ImageNode| image.image == art[i];
            let (briefing, _) = layers.iter(world)
                .find(|(image, marker)| matches(image) && marker.is_none())
                .unwrap();
            assert_eq!(briefing.color, integrity_color(HP[i]));
            assert!(layers.iter(world).any(|(image, marker)| {
                matches(image) && marker.is_some_and(|mask| mask.0 == part)
            }));
        }
    }

    #[test]
    fn kill_and_bvvd_are_exclusive_and_hits_return_below_the_sight() {
        let mut app = App::new();
        app.init_resource::<CombatFeedback>()
            .insert_resource(NameplateFont { supports_cjk: true, ..default() })
            .add_systems(Update, (update_hit, update_bvvd_banner));
        let ribbon = app.world_mut().spawn((HitRibbon, ImageNode::default(), Dock::hit(true))).id();
        let label = app.world_mut().spawn((HitMessage, Text::default(), PointSize(16.))).id();
        let banner = app.world_mut().spawn((BvvdBanner, UiTransform::default(), Visibility::Hidden)).id();

        {
            let mut fb = app.world_mut().resource_mut::<CombatFeedback>();
            fb.bailout_toast_timer = 2.6;
            fb.bailout_reason = crate::damage::BailoutReason::DeadEngineGlide;
        }
        app.update();
        assert!(app.world().get::<Dock>(ribbon).unwrap() == &Dock::kill(true));
        assert_eq!(app.world().get::<PointSize>(label).unwrap().0, 25.);
        assert!(app.world().get::<Text>(label).unwrap().0.contains("击落"));

        // A live bailout timer must not leave a second ribbon under BVVD.
        {
            let mut fb = app.world_mut().resource_mut::<CombatFeedback>();
            fb.kill_notice.remaining = 3.;
            fb.kill_notice.bvvd = true;
        }
        app.update();
        assert_eq!(app.world().get::<Node>(ribbon).unwrap().display, Display::None);
        assert_eq!(app.world().get::<Visibility>(banner), Some(&Visibility::Inherited));

        {
            let mut fb = app.world_mut().resource_mut::<CombatFeedback>();
            fb.kill_notice.remaining = 0.;
            fb.bailout_toast_timer = 0.;
            fb.enemy_hit = 0.55;
        }
        app.update();
        assert_eq!(app.world().get::<Visibility>(banner), Some(&Visibility::Hidden));
        assert_eq!(app.world().get::<Node>(ribbon).unwrap().display, Display::Flex);
        assert!(app.world().get::<Dock>(ribbon).unwrap() == &Dock::hit(true));
        assert_eq!(app.world().get::<PointSize>(label).unwrap().0, 16.);
    }

    #[test]
    fn radar_clips_far_contacts_to_inner_ring_without_changing_bearing() {
        let far = Vec2::new(4000., -5600.);
        assert!((radar_offset(far).length() - 41.8).abs() < 0.01);
        assert!(radar_offset(far).normalize().distance(far.normalize()) < 0.001);
        assert_eq!(radar_offset(Vec2::ZERO), Vec2::ZERO);
        assert!((radar_offset(Vec2::Y * 1700.).y - 20.9).abs() < 0.001);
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

fn update_perks(
    run: Option<Res<RoguelikeRun>>,
    bindings: Res<crate::flight::Bindings>,
    mut panel: Query<(&mut Visibility, &mut Dock), With<PerkPanel>>,
    player: Query<&Aircraft, With<PlayerControlled>>,
    mut label: Query<(&mut Text, &mut TextColor), With<PerkStatus>>,
) {
    use crate::rewards::Perk::*;
    let Ok((mut txt, mut tint)) = label.single_mut() else {
        return;
    };
    let Ok((mut visible, mut dock)) = panel.single_mut() else {
        return;
    };
    let Some(r) = run.filter(|r| r.active && r.phase == crate::roguelike::RunPhase::InCombat)
    else {
        *visible = Visibility::Hidden;
        return;
    };
    let Ok(ac) = player.single() else {
        *visible = Visibility::Hidden;
        return;
    };
    let kit = &ac.kit;
    let mut lines = Vec::new();
    let mut warning = false;
    if r.inventory.combat_toast_timer > 0.0 && !r.inventory.combat_toast_zh.is_empty() {
        warning = true;
        lines.push(r.inventory.combat_toast_zh.clone());
    }
    if r.inventory.chaff_blind > 0.0 {
        warning = true;
        lines.push(format!("★ 闪光干扰生效   /   {:.1} s", r.inventory.chaff_blind));
    }
    if let Some(pod) = kit.pod {
        lines.push(match pod.perk {
            Booster if kit.running => {
                warning = pod.seconds <= 10.;
                format!("喷气 +2000 kgf   {:.1}s 后爆炸   空格 抛弃", pod.seconds)
            }
            Booster => "空格   喷气加推   /   60 s".into(),
            Shield => format!(
                "空格   护盾{}   /   {:.1} s",
                if kit.running { "开启" } else { "待机" },
                pod.seconds
            ),
            Missile => format!(
                "AIM-9M   ×1   /   {}",
                if kit.target.is_some() {
                    "锁定   空格发射"
                } else {
                    "机头对准目标"
                }
            ),
            Magic => format!(
                "魔法子弹   /   {}",
                if kit.target.is_some() {
                    "已锁定"
                } else {
                    "前向 10°"
                }
            ),
            Turret => format!(
                "自动尾炮   /   {}",
                if kit.turret_active {
                    "★ 后向交火中!"
                } else {
                    "后方警戒 750m"
                }
            ),
            Rockets => format!(
                "空格   蜂巢火箭 ×8   /   剩余 {} 轮",
                pod.seconds.round() as u32
            ),
            Chaff => format!(
                "空格   闪光箔条   /   剩余 {} 次",
                pod.seconds.round() as u32
            ),
            NanoRepair => format!(
                "空格   纳米修复 +60%   /   剩余 {} 次",
                pod.seconds.round() as u32
            ),
            _ => String::new(),
        });
    }
    if r.active_aircraft().loadout.mods.contains(&Alpha) {
        lines.push(
            if kit.unlocked {
                "Y   攻角已解除"
            } else {
                "Y   解除攻角限制"
            }
            .into(),
        );
    }
    if kit.stalinium {
        lines.push("斯大林木免死护盾   /   就绪".into());
    }
    match kit.pilot {
        Some(Star) if r.time_stopped() => {
            lines.push(format!("时间暂停   /   {:.1} s", r.inventory.stop))
        }
        Some(Star) if !r.inventory.stop_used => lines.push("X   时间暂停   /   10 s".into()),
        Some(Engineer) => lines.push(if kit.repair_hold >= 0.5 {
            "机体维修中".into()
        } else {
            format!(
                "长按 {} 维修",
                bindings.name(openthunder::keybinds::THROTTLE_DOWN)
            )
        }),
        Some(RedBaron) if kit.red_baron_gap > 0.05 => {
            let dmg_pct = (kit.red_baron_gap * 30.0).min(220.0);
            lines.push(format!(
                "红男爵下克上   BR-{:.1}   /   火力 +{:.0}%",
                kit.red_baron_gap, dmg_pct
            ));
        }
        Some(RedComet) => lines.push(format!(
            "红色有角   /   闪避 35%  ·  自动改出 ×{}",
            kit.comet_saves
        )),
        Some(MartinBaker) => {
            let reserves = r.squadron.len().saturating_sub(1);
            lines.push(if reserves > 0 {
                format!("马丁-贝克弹射   /   备用机 ×{reserves}")
            } else {
                "马丁-贝克弹射   /   无备用机".into()
            });
        }
        _ => {}
    }
    let show = if lines.is_empty() {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    if *visible != show {
        *visible = show;
    }
    let height = 10. + lines.len() as f32 * 18.;
    if dock.3 != height {
        dock.3 = height;
    }
    let caption = lines.join("\n");
    if txt.0 != caption {
        txt.0 = caption;
    }
    tint.0 = if warning { ACCENT_RED } else { ACCENT_GOLD };
}
