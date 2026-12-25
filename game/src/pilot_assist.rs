//! Novice-Friendly 3-Mode AI Flight Assist, Target-Tracking Autopilot Camera,
//! Curved Ballistic Lead Reticle, and Forza Horizon-Style Dynamic Stunt Prompts:
//!
//! * **`Off` (无 AI)**: Pure manual War Thunder Air RB experience with zero AI overlays.
//! * **`Advisor` (AI 提示 — default in Roguelike)**:
//!   - Runs our trained plane-specific Champion BFM AI in shadow mode on the player's
//!     aircraft (zero interference with manual controls).
//!   - Projects a bold **2nd-order curved ballistic lead circle** connected to the
//!     enemy's fuselage by a crisp **dashed line** (same-frame zero-lag projection).
//!   - Displays a **Forza Horizon-inspired upper-center dynamic maneuver banner**
//!     with stunt/milestone combo popups (`×2`, `×3`, ...) AND a bold bottom-center
//!     **visual Boyd Energy tug-of-war bar** + situational alerts.
//! * **`Autopilot` (AI 接管)**:
//!   - Hands full 6-DoF flight, throttle/WEP/flaps, BFM maneuvering, and disciplined
//!     gunnery over to the trained Champion AI with target-stickiness (no 1v2 thrashing).
//!   - **Enemy-Tracking Camera**: smoothly keeps the locked bandit framed dead-center
//!     in view throughout turns, yo-yos, loops, and scissors, then seamlessly aligns
//!     back to the aircraft nose the instant you press `Tab` to resume manual flight!

use bevy::prelude::*;

use crate::ai::{
    AiAction, AiPolicyParams, FighterAi, NameplateFont, TargetSnapshot,
    solve_curved_ballistic_lead, step_fighter_ai,
};
use crate::aircraft::{Aircraft, PlayerControlled};
use crate::camera::{CameraSet, ChaseCamera, FreeLook};
use crate::combat::{CombatFeedback, GRAVITY, Projectile};
use crate::damage::DamageModel;
use crate::flight::{FlightSet, MouseAim};
use crate::menu::GameMenu;
use crate::p0_probe::AiControlled;
use crate::roguelike::RoguelikeRun;
use crate::spawn_menu::SpawnState;
use crate::ui_theme::*;
use crate::world::Ground;

/// Number of bold dash segments rendered between enemy fuselage center and ballistic lead pip.
const LEAD_DASH_COUNT: usize = 14;

/// Three freely switchable pilot AI assist levels (`Tab` anytime in combat).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PilotAssistMode {
    /// 无 AI：关闭一切提示与提前量圈，纯手操
    Off,
    /// AI 提示：手操 + 提前量虚线圆圈 + 地平线风格特技机动提示与能量态势条
    #[default]
    Advisor,
    /// AI 接管：冠军 BFM AI 自动代飞、自动锁敌视角与点射，随时按 Tab 接回控制
    Autopilot,
}

impl PilotAssistMode {
    pub fn next(self) -> Self {
        match self {
            PilotAssistMode::Advisor => PilotAssistMode::Autopilot,
            PilotAssistMode::Autopilot => PilotAssistMode::Off,
            PilotAssistMode::Off => PilotAssistMode::Advisor,
        }
    }

    pub fn label(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (PilotAssistMode::Off, true) => "无 AI (纯手操)",
            (PilotAssistMode::Advisor, true) => "AI 提示 (教练)",
            (PilotAssistMode::Autopilot, true) => "AI 接管 (代飞)",
            (PilotAssistMode::Off, false) => "AI: OFF",
            (PilotAssistMode::Advisor, false) => "AI: ADVISOR",
            (PilotAssistMode::Autopilot, false) => "AI: AUTOPILOT",
        }
    }

    pub fn short_tag(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (PilotAssistMode::Off, true) => "AI:关闭",
            (PilotAssistMode::Advisor, true) => "AI提示",
            (PilotAssistMode::Autopilot, true) => "★AI接管中",
            (PilotAssistMode::Off, false) => "AI:OFF",
            (PilotAssistMode::Advisor, false) => "AI HINT",
            (PilotAssistMode::Autopilot, false) => "* AUTOPILOT",
        }
    }
}

/// Real-time 3D ballistic intercept solution for the locked enemy aircraft.
#[derive(Clone, Copy, Debug)]
pub struct LeadSolution {
    pub enemy_world: Vec3,
    pub aim_world: Vec3,
    pub range_m: f32,
    pub in_fire_window: bool,
}

/// Relative Boyd energy & 3D BFM geometry snapshot used by the tactical prompts.
#[derive(Clone, Debug)]
pub struct TacticalSituation {
    pub target_plane: String,
    pub target_extending: bool,
    pub action: AiAction,
    pub range_m: f32,
    pub closure_mps: f32,
    pub alt_diff_m: f32,
    pub speed_diff_kmh: f32,
    pub energy_diff_m: f32,
    pub aspect_deg: f32,
    pub off_nose_deg: f32,
    pub enemy_aim_at_us_deg: f32,
    pub incoming_fire: bool,
    pub corner_ias_kmh: f32,
    pub min_fight_ias_kmh: f32,
    pub player_ias_kmh: f32,
    pub aileron_lock_kmh: f32,
    pub agl_m: f32,
    pub gun_overheated: bool,
    pub gun_heat: f32,
    pub in_fire_window: bool,
}

/// Forza Horizon-style dynamic combat stunt / milestone event popup!
#[derive(Clone, Debug)]
struct StuntPopup {
    text_zh: String,
    text_ascii: String,
    color: Color,
    timer: f32,
}

#[derive(Resource)]
pub struct PilotAssistState {
    pub mode: PilotAssistMode,
    was_autopilot: bool,
    brain: Option<FighterAi>,
    brain_plane: String,
    pub target_entity: Option<Entity>,
    pub lead: Option<LeadSolution>,
    pub situation: Option<TacticalSituation>,
    /// Brief toast timer when switching modes (`Tab`).
    pub switch_toast_timer: f32,
    // --- Forza Horizon-style stunt/skill chain state ---
    last_action: Option<AiAction>,
    was_energy_adv: bool,
    was_on_six: bool,
    was_under_fire: bool,
    last_enemy_hit_seen: f32,
    stunt_combo: u32,
    stunt_combo_decay: f32,
    active_stunt: Option<StuntPopup>,
}

impl Default for PilotAssistState {
    fn default() -> Self {
        let mode = if crate::p0_probe::enabled() {
            PilotAssistMode::Off
        } else {
            PilotAssistMode::Advisor
        };
        Self {
            mode,
            was_autopilot: false,
            brain: None,
            brain_plane: String::new(),
            target_entity: None,
            lead: None,
            situation: None,
            switch_toast_timer: 0.0,
            last_action: None,
            was_energy_adv: false,
            was_on_six: false,
            was_under_fire: false,
            last_enemy_hit_seen: 0.0,
            stunt_combo: 0,
            stunt_combo_decay: 0.0,
            active_stunt: None,
        }
    }
}

impl PilotAssistState {
    pub fn is_autopilot(&self) -> bool {
        self.mode == PilotAssistMode::Autopilot
    }

    pub fn set_mode(&mut self, mode: PilotAssistMode) {
        if self.mode != mode {
            self.mode = mode;
            self.switch_toast_timer = 2.4;
        }
    }

    pub fn cycle_mode(&mut self) {
        self.mode = self.mode.next();
        self.switch_toast_timer = 2.4;
    }

    /// Reset transient shadow brain & stunt chain state when launching a fresh encounter.
    pub fn reset_brain(&mut self) {
        self.brain = None;
        self.brain_plane.clear();
        self.target_entity = None;
        self.lead = None;
        self.situation = None;
        self.last_action = None;
        self.was_energy_adv = false;
        self.was_on_six = false;
        self.was_under_fire = false;
        self.last_enemy_hit_seen = 0.0;
        self.stunt_combo = 0;
        self.stunt_combo_decay = 0.0;
        self.active_stunt = None;
    }

    fn trigger_stunt(&mut self, zh: impl Into<String>, ascii: impl Into<String>, color: Color) {
        self.stunt_combo = (self.stunt_combo + 1).min(9);
        self.stunt_combo_decay = 7.5;
        self.active_stunt = Some(StuntPopup {
            text_zh: zh.into(),
            text_ascii: ascii.into(),
            color,
            timer: 2.8,
        });
    }
}

// --- UI Marker Components ---
#[derive(Component)]
struct LeadOverlayRoot;
#[derive(Component)]
struct LeadPipRing;
#[derive(Component)]
struct LeadPipDot;
#[derive(Component)]
struct LeadTargetAnchor;
#[derive(Component)]
struct LeadDash(usize);

// Forza Horizon-Style Top-Center Dynamic Maneuver Callout + Stunt Chain Banner
#[derive(Component)]
struct HorizonBannerRoot;
#[derive(Component)]
struct HorizonBannerPanel;
#[derive(Component)]
struct HorizonActionTitle;
#[derive(Component)]
struct HorizonActionSub;
#[derive(Component)]
struct HorizonStuntBadgeNode;
#[derive(Component)]
struct HorizonStuntBadgeText;

// Generous Bottom-Center Visual Energy Bar & Tactical Status Strip
#[derive(Component)]
struct CoachCardRoot;
#[derive(Component)]
struct CoachCardPanel;
#[derive(Component)]
struct CoachLineHeader;
#[derive(Component)]
struct EnergyBarFill;
#[derive(Component)]
struct CoachLineDetail;

#[derive(Component)]
struct ModeToastNode;
#[derive(Component)]
struct ModeToastText;

pub struct PilotAssistPlugin;

impl Plugin for PilotAssistPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PilotAssistState>()
            .add_systems(Startup, spawn_assist_ui)
            .add_systems(
                Update,
                (
                    toggle_assist_mode_input,
                    step_player_assist.before(FlightSet),
                    update_lead_indicator.after(CameraSet),
                    update_horizon_and_coach_ui,
                ),
            );
    }
}

fn spawn_assist_ui(mut commands: Commands) {
    // === 1. Bold 3D Ballistic Lead Circle + Dashed Line Layer ===
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            GlobalZIndex(6),
            LeadOverlayRoot,
        ))
        .with_children(|layer| {
            // Bold dashed segments connecting enemy fuselage -> ballistic lead circle
            for i in 0..LEAD_DASH_COUNT {
                layer.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(6.0),
                        height: px(6.0),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(ACCENT_GOLD.with_alpha(0.90)),
                    LeadDash(i),
                ));
            }

            // Crisp fuselage anchor marker on the enemy aircraft
            layer.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: px(8.0),
                    height: px(8.0),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(ACCENT_RED),
                LeadTargetAnchor,
            ));

            // Bold Ballistic Lead Aim Circle (30 x 30 ring + 6 x 6 center pip)
            layer
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(30.0),
                        height: px(30.0),
                        border: UiRect::all(px(2.5)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        display: Display::None,
                        ..default()
                    },
                    BorderColor::all(ACCENT_GOLD),
                    BackgroundColor(Color::srgba(0.05, 0.08, 0.12, 0.22)),
                    LeadPipRing,
                ))
                .with_children(|ring| {
                    ring.spawn((
                        Node {
                            width: px(6.0),
                            height: px(6.0),
                            ..default()
                        },
                        BackgroundColor(ACCENT_GOLD),
                        LeadPipDot,
                    ));
                });
        });

    // === 2. FORZA HORIZON-STYLE UPPER-CENTER DYNAMIC MANEUVER & STUNT BANNER ===
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(76.0),
                width: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(6),
                display: Display::None,
                ..default()
            },
            GlobalZIndex(7),
            HorizonBannerRoot,
        ))
        .with_children(|wrap| {
            // Main Bold Maneuver Callout Card (slanted/framed Horizon aesthetic)
            wrap.spawn((
                Node {
                    min_width: px(280.0),
                    max_width: px(620.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(3),
                    padding: UiRect::axes(px(16), px(5)),
                    border: UiRect {
                        left: px(5.0),
                        right: px(5.0),
                        top: px(1.5),
                        bottom: px(2.5),
                    },
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.06, 0.10, 0.74)),
                BorderColor::all(ACCENT_GOLD),
                HorizonBannerPanel,
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(19.0),
                        ..default()
                    },
                    TextLayout::justify(Justify::Center),
                    TextColor(ACCENT_GOLD),
                    HorizonActionTitle,
                ));
                card.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(15.5),
                        ..default()
                    },
                    TextLayout::justify(Justify::Center),
                    TextColor(TEXT_PRIMARY),
                    HorizonActionSub,
                ));
            });

            // Dynamic Skill/Stunt Event Pill (pops on maneuvers, energy flip, six-lock, hits, kills!)
            wrap.spawn((
                Node {
                    padding: UiRect::axes(px(18), px(5)),
                    border: UiRect::all(px(1.5)),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.14, 0.10, 0.02, 0.88)),
                BorderColor::all(ACCENT_GOLD),
                HorizonStuntBadgeNode,
            ))
            .with_children(|pill| {
                pill.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(ACCENT_GOLD),
                    HorizonStuntBadgeText,
                ));
            });
        });

    // === 3. GENEROUS BOTTOM-CENTER VISUAL ENERGY TUG-OF-WAR & TACTICAL STRIP ===
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: px(14.0),
                width: percent(100),
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            GlobalZIndex(7),
            CoachCardRoot,
        ))
        .with_children(|wrap| {
            wrap.spawn((
                Node {
                    width: px(560.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(5),
                    padding: UiRect::axes(px(18), px(10)),
                    border: UiRect::top(px(3.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.07, 0.11, 0.80)),
                BorderColor::all(ACCENT_CYAN),
                CoachCardPanel,
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(ACCENT_CYAN),
                    CoachLineHeader,
                ));

                // Visual Boyd Energy Tug-of-War Meter (`0% = Enemy Edge`, `50% = Even`, `100% = Our Edge`)
                card.spawn((
                    Node {
                        width: percent(100),
                        height: px(9.0),
                        position_type: PositionType::Relative,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.10, 0.05, 0.07, 0.92)),
                ))
                .with_children(|track| {
                    track.spawn((
                        Node {
                            width: percent(50.0),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(ACCENT_GREEN),
                        EnergyBarFill,
                    ));
                    // Center neutral equilibrium tick
                    track.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: percent(50.0),
                            top: px(-1.0),
                            width: px(2.0),
                            height: px(11.0),
                            ..default()
                        },
                        BackgroundColor(Color::WHITE),
                    ));
                });

                card.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                    CoachLineDetail,
                ));
            });
        });

    // === 4. Mode-Switch Confirmation Toast ===
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(230.0),
                width: percent(100),
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            GlobalZIndex(10),
            ModeToastNode,
        ))
        .with_children(|wrap| {
            wrap.spawn((
                Node {
                    padding: UiRect::axes(px(22), px(8)),
                    border: UiRect::all(px(2.0)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor::all(ACCENT_GOLD),
            ))
            .with_children(|box_n| {
                box_n.spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(17.0),
                        ..default()
                    },
                    TextColor(ACCENT_GOLD),
                    ModeToastText,
                ));
            });
        });
}

/// Press `Tab` anytime during combat to cycle freely:
/// `AI 提示 (Advisor)` -> `AI 接管 (Autopilot)` -> `无 AI (Off)` -> `AI 提示`.
fn toggle_assist_mode_input(
    keys: Res<ButtonInput<KeyCode>>,
    real_time: Option<Res<Time<Real>>>,
    menu: Res<GameMenu>,
    spawn_state: Option<Res<SpawnState>>,
    run: Option<Res<RoguelikeRun>>,
    mut assist: ResMut<PilotAssistState>,
) {
    let rdt = real_time.as_deref().map_or(0.016, |t| t.delta_secs());
    if assist.switch_toast_timer > 0.0 {
        assist.switch_toast_timer = (assist.switch_toast_timer - rdt).max(0.0);
    }

    let ui_blocked = menu.open
        || spawn_state.as_deref().is_some_and(|s| s.choosing)
        || run.as_deref().is_some_and(|r| r.is_ui_open());
    if ui_blocked {
        return;
    }

    if keys.just_pressed(KeyCode::Tab) {
        assist.cycle_mode();
    }
}

/// Select the most tactically urgent live enemy with target stickiness & finish-him
/// bias (eliminates endless 1v2 target ping-ponging!).
fn select_priority_target<'a>(
    player_pos: Vec3,
    player_fwd: Vec3,
    locked_entity: Option<Entity>,
    priority: Option<Entity>,
    bots: &'a [(Entity, &'a Transform, &'a Aircraft, &'a DamageModel, &'a FighterAi)],
) -> Option<(Entity, &'a Transform, &'a Aircraft, &'a DamageModel, &'a FighterAi)> {
    bots.iter()
        .copied()
        .filter(|(_, _, _, _, ai)| !ai.downed)
        .min_by(|(ea, ta, _, da, _), (eb, tb, _, db, _)| {
            let score = |ent: Entity, tf: &Transform, dmg: &DamageModel| -> f32 {
                let to_b = tf.translation - player_pos;
                let dist = to_b.length().max(1.0);
                let dir = to_b / dist;
                let b_fwd = tf.rotation * Vec3::NEG_Z;
                let aiming_at_us = b_fwd.angle_between(-dir);
                let behind_us = player_fwd.dot(dir) < -0.20;
                let mut s = if priority == Some(ent) { dist * 0.55 } else { dist };
                if locked_entity == Some(ent) {
                    s *= 0.70;
                }
                if dmg.overall_integrity() < 0.72 {
                    s *= 0.65;
                }
                if dist < 560.0 && behind_us && aiming_at_us < 28.0_f32.to_radians() {
                    s *= 0.45;
                }
                s
            };
            score(*ea, ta, da).total_cmp(&score(*eb, tb, db))
        })
}

/// Core per-frame Pilot Assist step:
/// - In `Autopilot` mode: runs Champion AI directly on the player's aircraft AND
///   aims the chase camera toward the locked enemy (War Thunder Target Tracking view!).
///   When exiting `Autopilot` back to manual, seamlessly aligns `MouseAim` to the
///   aircraft nose so there's zero abrupt pull!
/// - In `Advisor` mode: steps a shadow Champion brain on a clone (zero control interference).
/// - Also detects Forza Horizon-style combat stunt milestones & combo chains!
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn step_player_assist(
    state: Option<Res<crate::p0_probe::P0State>>,
    time: Res<Time>,
    ground: Option<Res<Ground>>,
    feedback: Option<Res<CombatFeedback>>,
    menu: Res<GameMenu>,
    spawn_state: Option<Res<SpawnState>>,
    run: Option<Res<RoguelikeRun>>,
    free_look: Res<FreeLook>,
    mut mouse_aim: ResMut<MouseAim>,
    mut assist: ResMut<PilotAssistState>,
    projectiles: Query<(&Transform, &Projectile)>,
    bots_q: Query<
        (Entity, &Transform, &Aircraft, &DamageModel, &FighterAi),
        (With<AiControlled>, Without<PlayerControlled>),
    >,
    mut player_q: Query<
        (Entity, &Transform, &mut Aircraft, &DamageModel),
        (With<PlayerControlled>, Without<AiControlled>),
    >,
) {
    let ui_blocked = menu.open
        || spawn_state.as_deref().is_some_and(|s| s.choosing)
        || run.as_deref().is_some_and(|r| r.is_ui_open());

    // Seamless manual handover: the instant we leave Autopilot, snap MouseAim
    // cleanly to our current nose so manual flight never snaps sideways!
    if assist.was_autopilot && !assist.is_autopilot() {
        if let Ok((_, p_tf, _, _)) = player_q.single() {
            mouse_aim.engage_along(p_tf.rotation * Vec3::NEG_Z);
        }
        assist.was_autopilot = false;
    }

    if assist.mode == PilotAssistMode::Off || ui_blocked {
        assist.lead = None;
        assist.situation = None;
        assist.target_entity = None;
        if let Ok((_, _, mut p_ac, _)) = player_q.single_mut() {
            if !assist.is_autopilot() {
                p_ac.trigger = false;
            }
        }
        return;
    }

    let dt = time.delta_secs().min(0.05);
    if dt <= 0.0 {
        return;
    }

    // Decay Horizon stunt popup & combo timers
    if let Some(ref mut popup) = assist.active_stunt {
        popup.timer -= dt;
        if popup.timer <= 0.0 {
            assist.active_stunt = None;
        }
    }
    if assist.stunt_combo_decay > 0.0 {
        assist.stunt_combo_decay -= dt;
        if assist.stunt_combo_decay <= 0.0 {
            assist.stunt_combo = 0;
        }
    }

    let Ok((player_entity, player_tf, mut player_ac, player_dmg)) = player_q.single_mut() else {
        assist.lead = None;
        assist.situation = None;
        return;
    };

    let bot_list: Vec<(Entity, &Transform, &Aircraft, &DamageModel, &FighterAi)> =
        bots_q.iter().collect();
    let player_pos = player_tf.translation;
    let player_fwd = player_tf.rotation * Vec3::NEG_Z;

    let priority = run.as_ref()
        .filter(|r| r.active && r.objective == crate::roguelike::Objective::Intercept)
        .and_then(|_| state.as_ref()?.bot_entity);
    let Some((target_e, target_tf, target_ac, _target_dmg, target_ai)) =
        select_priority_target(player_pos, player_fwd, assist.target_entity, priority, &bot_list)
    else {
        assist.target_entity = None;
        assist.lead = None;
        assist.situation = None;
        if assist.is_autopilot() {
            player_ac.trigger = false;
            player_ac.wep = false;
            player_ac.throttle = 0.78;
            if !free_look.active {
                let alpha = (1.0 - (-5.0 * dt).exp()).clamp(0.0, 1.0);
                let blended = mouse_aim
                    .target
                    .lerp(player_fwd, alpha)
                    .normalize_or_zero();
                mouse_aim.engage_along(blended);
            }
        }
        return;
    };

    let switched_plane = assist.brain.is_none() || assist.brain_plane != player_ac.spec.name;
    let switched_target = assist.target_entity != Some(target_e);
    if switched_plane {
        let mut params = AiPolicyParams::for_plane(&player_ac.spec.name);
        // Keep Autopilot aggressive & high-energy in multi-enemy dogfights:
        // only break defensively for tight, lethal six-o'clock threats (not wide rookie spray!).
        params.gun_fire_err_deg = (params.gun_fire_err_deg + 1.2).min(4.4);
        params.def_threat_range = params.def_threat_range.min(420.0);
        params.def_threat_cone_deg = params.def_threat_cone_deg.min(13.0);
        params.overshoot_trap_range = params.overshoot_trap_range.min(190.0);
        params.overshoot_throttle = params.overshoot_throttle.max(0.88);
        assist.brain = Some(FighterAi::with_params(
            format!("CO-PILOT {}", player_ac.spec.name),
            0xC0_9107_2026_u64,
            false,
            params,
        ));
        assist.brain_plane = player_ac.spec.name.clone();
    }
    if switched_target {
        if let Some(ref mut b) = assist.brain {
            b.has_target_vel = false;
            b.has_lead_dir = false;
            b.target_accel_smooth = Vec3::ZERO;
            b.downed = false;
        }
        assist.target_entity = Some(target_e);
    }

    let terrain_h = ground
        .as_deref()
        .map(|g| g.height_at(player_pos.x, player_pos.z))
        .unwrap_or(0.0);
    let agl = (player_pos.y - terrain_h).max(0.0);

    let mut incoming_fire = false;
    for (proj_tf, proj) in &projectiles {
        if proj.owner != player_entity
            && proj_tf.translation.distance_squared(player_pos) < 20.0 * 20.0
        {
            incoming_fire = true;
            break;
        }
    }

    let target_snap = TargetSnapshot {
        pos: target_tf.translation,
        vel: target_ac.velocity,
        fwd: target_tf.rotation * Vec3::NEG_Z,
    };
    let now = time.elapsed_secs();

    let Some(mut brain) = assist.brain.take() else {
        return;
    };
    brain.downed = false;
    brain.order = run.as_deref().filter(|r| r.active).map_or(
        crate::ai::FlightOrder::Engage,
        |r| crate::ai::FlightOrder::for_player(
            r.objective,
            bot_list.iter().any(|(_, _, _, _, ai)| ai.downed),
        ),
    );

    if assist.mode == PilotAssistMode::Autopilot {
        assist.was_autopilot = true;
        step_fighter_ai(
            &mut brain,
            player_tf,
            &mut player_ac,
            player_dmg,
            target_snap,
            incoming_fire,
            agl,
            now,
            dt,
        );
        if player_ac.gun_overheated || player_ac.gun_heat > 0.86 {
            player_ac.trigger = false;
        }
    } else {
        let mut shadow_ac = player_ac.clone();
        step_fighter_ai(
            &mut brain,
            player_tf,
            &mut shadow_ac,
            player_dmg,
            target_snap,
            incoming_fire,
            agl,
            now,
            dt,
        );
        player_ac.trigger = false;
    }

    // --- 2nd-Order Curved Ballistic Lead & Boyd Energy Readout ---
    let to_target = target_snap.pos - player_pos;
    let range_m = to_target.length().max(1.0);
    let dir_to_target = to_target / range_m;
    let muzzle_vel = player_ac
        .spec
        .guns
        .iter()
        .enumerate()
        .filter(|(i, _)| player_ac.ammo.get(*i).copied().unwrap_or(0) > 0)
        .max_by(|(_, a), (_, b)| {
            let da = a.muzzles.len() as f32 * a.rounds_per_second * a.damage;
            let db = b.muzzles.len() as f32 * b.rounds_per_second * b.damage;
            da.total_cmp(&db)
        })
        .or_else(|| player_ac.spec.guns.first().map(|g| (0, g)))
        .map_or(870.0, |(_, g)| g.muzzle_velocity);

    let (lead_dir, _tof) = solve_curved_ballistic_lead(
        player_pos,
        player_ac.velocity,
        target_snap.pos,
        target_snap.vel,
        brain.target_accel_smooth,
        brain.params.accel_lead_gain,
        muzzle_vel,
    );
    let aim_world = player_pos + lead_dir * range_m;
    let lead_err_deg = player_fwd.angle_between(lead_dir).to_degrees();
    let in_fire_window = !brain.current.is_defensive()
        && !matches!(brain.current, AiAction::TerrainPullUp | AiAction::Disengage)
        && !incoming_fire
        && range_m <= brain.params.gun_fire_range
        && range_m >= 65.0
        && lead_err_deg <= 6.2
        && !player_ac.gun_overheated;

    // --- Autopilot Cinematic Enemy-Tracking Camera! ---
    // Keeps the locked enemy aircraft framed right in center view throughout
    // high-G turns, loops, High Yo-Yos, Barrel Rolls, and Scissors!
    if assist.mode == PilotAssistMode::Autopilot && !free_look.active {
        let track_raw = if brain.current == AiAction::Disengage {
            player_fwd
        } else if range_m < 1400.0 {
            (dir_to_target * 0.86 + lead_dir * 0.14).normalize_or_zero()
        } else {
            dir_to_target
        };
        // Clamp pitch softly to ±64° so vertical loops never whip around the pole.
        let mut clamped = Vec3::new(track_raw.x, track_raw.y.clamp(-0.90, 0.90), track_raw.z)
            .normalize_or_zero();
        if clamped.length_squared() < 0.5 {
            clamped = player_fwd;
        }
        let blended = if mouse_aim.engaged && mouse_aim.target.length_squared() > 0.5 {
            let alpha = (1.0 - (-6.8 * dt).exp()).clamp(0.0, 1.0);
            mouse_aim.target.lerp(clamped, alpha).normalize_or_zero()
        } else {
            clamped
        };
        mouse_aim.engage_along(blended);
    }

    let p_spd = player_ac.velocity.length();
    let e_spd = target_ac.velocity.length();
    let p_energy = player_pos.y + p_spd * p_spd / (2.0 * GRAVITY);
    let e_energy = target_snap.pos.y + e_spd * e_spd / (2.0 * GRAVITY);
    let energy_diff_m = p_energy - e_energy;

    let closure_mps = (player_ac.velocity - target_ac.velocity).dot(dir_to_target);
    let aspect_deg = target_snap.fwd.angle_between(dir_to_target).to_degrees();
    let off_nose_deg = player_fwd.angle_between(dir_to_target).to_degrees();
    let enemy_aim_at_us_deg = target_snap.fwd.angle_between(-dir_to_target).to_degrees();
    let under_fire_now = incoming_fire || brain.under_fire_timer > 0.25;

    // --- Forza Horizon-Style Dynamic Stunt & Combat Milestone Detection ---
    let on_six_now = aspect_deg < 44.0 && off_nose_deg < 36.0 && range_m < 950.0;
    let energy_adv_now = energy_diff_m > 160.0;

    if let Some(fb) = feedback.as_deref() {
        if fb.bailout_toast_timer > 2.2 {
            assist.trigger_stunt(
                "★ 逼迫跳伞！敌机无法拉起弃机逃生！",
                "* FORCED BAILOUT! CHUTE DEPLOYED! *",
                ACCENT_GOLD,
            );
        } else if fb.enemy_hit > assist.last_enemy_hit_seen + 0.05 && !fb.last_hit_was_player {
            if fb.last_hit_kill {
                if fb.last_kill_reason == crate::damage::BailoutReason::PilotDead {
                    assist.trigger_stunt(
                        "★ 精准狙杀飞行员！一击毙命！",
                        "* PILOT SNIPE! KNOCKED OUT! *",
                        ACCENT_CRIMSON,
                    );
                } else {
                    assist.trigger_stunt(
                        "★ 绝杀击落！敌机凌空解体！",
                        "* AIRCRAFT DESTROYED! *",
                        ACCENT_CRIMSON,
                    );
                }
            } else if fb.last_hit_critical {
                assist.trigger_stunt("★ 致命重创！精准命中要害！", "* CRITICAL STRIKE! *", ACCENT_GOLD);
            } else {
                assist.trigger_stunt("★ 精准短点命中！", "* ON-TARGET BURST! *", ACCENT_GREEN);
            }
        }
        assist.last_enemy_hit_seen = fb.enemy_hit;
    }

    if assist.was_under_fire && !under_fire_now && range_m < 1400.0 {
        assist.trigger_stunt("★ 极限规避 · 成功甩脱火力！", "* EVASION BONUS! *", ACCENT_CYAN);
    } else if !assist.was_on_six && on_six_now {
        assist.trigger_stunt("★ 咬尾锁定 · 占据六点杀伤区！", "* SIX O'CLOCK LOCK! *", ACCENT_GREEN);
    } else if assist.last_action.is_some() && !assist.was_energy_adv && energy_adv_now {
        assist.trigger_stunt("★ 能量反超 · 夺取制高优势！", "* ENERGY SUPERIORITY! *", ACCENT_CYAN);
    } else if assist.last_action.is_some() && assist.last_action != Some(brain.current) {
        match brain.current {
            AiAction::BarrelRoll => {
                assist.trigger_stunt("★ 特技机动 · 桶滚诱超启动！", "* STUNT: BARREL ROLL TRAP! *", ACCENT_ORANGE);
            }
            AiAction::HighYoYo => {
                assist.trigger_stunt("★ 特技机动 · 高悠悠立体切弯！", "* BFM: HIGH YO-YO! *", ACCENT_GOLD);
            }
            AiAction::SplitS => {
                assist.trigger_stunt("★ 特技机动 · 半滚倒转脱离！", "* STUNT: SPLIT-S REVERSAL! *", ACCENT_ORANGE);
            }
            AiAction::RollingScissors => {
                assist.trigger_stunt("★ 特技机动 · 近距滚转剪刀！", "* BFM: ROLLING SCISSORS! *", ACCENT_GOLD);
            }
            AiAction::DiveAttack => {
                assist.trigger_stunt("★ 能量俯冲 · 雷霆高速截击！", "* BOOM & ZOOM DIVE! *", ACCENT_CYAN);
            }
            _ => {}
        }
    }

    assist.last_action = Some(brain.current);
    assist.was_on_six = on_six_now;
    assist.was_energy_adv = energy_adv_now;
    assist.was_under_fire = under_fire_now;

    assist.lead = (brain.current != AiAction::Disengage).then_some(LeadSolution {
        enemy_world: target_snap.pos,
        aim_world,
        range_m,
        in_fire_window,
    });
    assist.situation = Some(TacticalSituation {
        target_plane: target_ac.spec.name.clone(),
        target_extending: target_ai.current == AiAction::Disengage,
        action: brain.current,
        range_m,
        closure_mps,
        alt_diff_m: player_pos.y - target_snap.pos.y,
        speed_diff_kmh: (player_ac.ias - target_ac.ias) * 3.6,
        energy_diff_m,
        aspect_deg,
        off_nose_deg,
        enemy_aim_at_us_deg,
        incoming_fire: under_fire_now,
        corner_ias_kmh: brain.params.corner_ias * 3.6,
        min_fight_ias_kmh: brain.params.min_fight_ias * 3.6,
        player_ias_kmh: player_ac.ias * 3.6,
        aileron_lock_kmh: player_ac.spec.aileron_effective_speed * 3.6,
        agl_m: agl,
        gun_overheated: player_ac.gun_overheated,
        gun_heat: player_ac.gun_heat,
        in_fire_window,
    });
    assist.brain = Some(brain);
}

/// Project the bold 3D ballistic lead circle AND the dashed connector line from
/// the enemy's fuselage center onto the viewport using the same-frame camera.
#[allow(clippy::type_complexity)]
fn update_lead_indicator(
    assist: Res<PilotAssistState>,
    menu: Res<GameMenu>,
    spawn_state: Option<Res<SpawnState>>,
    run: Option<Res<RoguelikeRun>>,
    camera_q: Query<(&Camera, Option<&Transform>, &GlobalTransform), With<ChaseCamera>>,
    mut root_q: Query<
        &mut Node,
        (
            With<LeadOverlayRoot>,
            Without<LeadPipRing>,
            Without<LeadTargetAnchor>,
            Without<LeadDash>,
        ),
    >,
    mut ring_q: Query<
        (&mut Node, &mut BorderColor),
        (
            With<LeadPipRing>,
            Without<LeadOverlayRoot>,
            Without<LeadTargetAnchor>,
            Without<LeadDash>,
        ),
    >,
    mut dot_q: Query<
        &mut BackgroundColor,
        (With<LeadPipDot>, Without<LeadTargetAnchor>, Without<LeadDash>),
    >,
    mut anchor_q: Query<
        &mut Node,
        (
            With<LeadTargetAnchor>,
            Without<LeadOverlayRoot>,
            Without<LeadPipRing>,
            Without<LeadDash>,
        ),
    >,
    mut dashes_q: Query<
        (&LeadDash, &mut Node, &mut BackgroundColor),
        (
            Without<LeadOverlayRoot>,
            Without<LeadPipRing>,
            Without<LeadTargetAnchor>,
            Without<LeadPipDot>,
        ),
    >,
) {
    let ui_blocked = menu.open
        || spawn_state.as_deref().is_some_and(|s| s.choosing)
        || run.as_deref().is_some_and(|r| r.is_ui_open());
    let hide_all = assist.mode == PilotAssistMode::Off || ui_blocked || assist.lead.is_none();

    if let Ok(mut root) = root_q.single_mut() {
        root.display = if hide_all { Display::None } else { Display::Flex };
    }
    if hide_all {
        return;
    }

    let Some(lead) = assist.lead else {
        return;
    };
    let Ok((camera, cam_tf, cam_global_fallback)) = camera_q.single() else {
        return;
    };
    let cam_global = cam_tf
        .map(|t| GlobalTransform::from(*t))
        .unwrap_or(*cam_global_fallback);
    let cam_pos = cam_global.translation();
    let cam_fwd = cam_global.forward().as_vec3();
    let Some(size) = camera.logical_viewport_size() else {
        return;
    };

    let enemy_in_front = (lead.enemy_world - cam_pos).dot(cam_fwd) > 0.0;
    let aim_in_front = (lead.aim_world - cam_pos).dot(cam_fwd) > 0.0;

    let aim_screen = if aim_in_front {
        camera.world_to_viewport(&cam_global, lead.aim_world).ok().filter(|p| {
            p.x >= -24.0 && p.x <= size.x + 24.0 && p.y >= -24.0 && p.y <= size.y + 24.0
        })
    } else {
        None
    };

    let enemy_screen = if enemy_in_front {
        camera.world_to_viewport(&cam_global, lead.enemy_world).ok().filter(|p| {
            p.x >= -24.0 && p.x <= size.x + 24.0 && p.y >= -24.0 && p.y <= size.y + 24.0
        })
    } else {
        None
    };

    let pip_col = if lead.in_fire_window {
        ACCENT_GREEN
    } else if lead.range_m <= 920.0 {
        ACCENT_GOLD
    } else {
        ACCENT_CYAN
    };

    if let Ok((mut ring_node, mut ring_border)) = ring_q.single_mut() {
        if let Some(p) = aim_screen {
            ring_node.left = px(p.x - 15.0);
            ring_node.top = px(p.y - 15.0);
            ring_node.border = UiRect::all(px(if lead.in_fire_window { 3.5 } else { 2.5 }));
            ring_node.display = Display::Flex;
            *ring_border = BorderColor::all(pip_col);
        } else {
            ring_node.display = Display::None;
        }
    }
    if let Ok(mut dot_bg) = dot_q.single_mut() {
        *dot_bg = BackgroundColor(pip_col);
    }

    let show_line = enemy_screen.is_some() && aim_screen.is_some();
    if let Ok(mut anc) = anchor_q.single_mut() {
        if let Some(ep) = enemy_screen.filter(|_| show_line) {
            anc.left = px(ep.x - 4.0);
            anc.top = px(ep.y - 4.0);
            anc.display = Display::Flex;
        } else {
            anc.display = Display::None;
        }
    }

    if let (Some(ep), Some(ap)) = (enemy_screen, aim_screen) {
        let vec = ap - ep;
        let dist_px = vec.length();
        let usable = (dist_px - 24.0).max(0.0);
        let desired_dashes = ((usable / 14.0).floor() as usize).min(LEAD_DASH_COUNT);
        let dir = if dist_px > 1e-3 { vec / dist_px } else { Vec2::X };
        let start = ep + dir * 8.0;
        let end = ap - dir * 16.0;

        for (dash, mut d_node, mut d_bg) in &mut dashes_q {
            if desired_dashes > 0 && dash.0 < desired_dashes {
                let t = (dash.0 as f32 + 0.5) / (desired_dashes as f32);
                let pt = start.lerp(end, t);
                d_node.left = px(pt.x - 3.0);
                d_node.top = px(pt.y - 3.0);
                d_node.display = Display::Flex;
                *d_bg = BackgroundColor(pip_col.with_alpha(0.90));
            } else {
                d_node.display = Display::None;
            }
        }
    } else {
        for (_, mut d_node, _) in &mut dashes_q {
            d_node.display = Display::None;
        }
    }
}

/// Concise beginner-friendly Chinese/English tactical explanation for all 17 Champion BFM actions.
pub fn maneuver_coach(action: AiAction, cjk: bool) -> (&'static str, &'static str) {
    if cjk {
        match action {
            AiAction::Pursuit => ("咬尾追击", "顺势切入敌机六点，保持压迫"),
            AiAction::LagPursuit => ("后置追踪", "略瞄敌尾控速稳咬，防冲过头"),
            AiAction::GunAttack => ("前置截射", "压住虚线提前圈，短点开火！"),
            AiAction::DiveAttack => ("俯冲截击", "发挥高度优势高速俯冲压制"),
            AiAction::HighYoYo => ("高悠悠切弯", "拉高卸速抢内圈，勿平盘硬拉"),
            AiAction::LowYoYo => ("低悠悠增速", "轻压机头补速，再拉起切弯逼近"),
            AiAction::ZoomClimb => ("拉起抢高", "借高速斜爬脱离，重掌高度优势"),
            AiAction::Disengage => ("突围返航", "改平加速，拉开到 1.2 公里即可返航"),
            AiAction::Extend => ("脱离回能", "改平加力加速拉距，别低速缠斗"),
            AiAction::LeadTurnMerge => ("迎头抢弯", "侧偏避撞，错身瞬间抢先回转"),
            AiAction::HeadonBreakLeft => ("左偏急避", "迎头防撞！立刻向左拉杆脱离"),
            AiAction::HeadonBreakRight => ("右偏急避", "迎头防撞！立刻向右拉杆脱离"),
            AiAction::BreakTurnLeft => ("左急转防卫", "六点受威胁！向左拉满破瞄准"),
            AiAction::BreakTurnRight => ("右急转防卫", "六点受威胁！向右拉满破瞄准"),
            AiAction::BarrelRoll => ("桶滚规避", "微收油做桶滚，逼敌机冲过头！"),
            AiAction::RollingScissors => ("滚转剪刀", "左右交替滚转减速，抢后方身位"),
            AiAction::SplitS => ("半滚倒转", "倒扣机身向下拉杆，高速甩脱"),
            AiAction::TerrainPullUp => ("低空拉起", "高度危险！立刻拉高机头避障"),
        }
    } else {
        match action {
            AiAction::Pursuit => ("Pursuit", "Press into bandit's 6 o'clock"),
            AiAction::LagPursuit => ("Lag Pursuit", "Aim behind tail to prevent overshoot"),
            AiAction::GunAttack => ("Lead Gun Attack", "Track dashed lead pip & fire bursts!"),
            AiAction::DiveAttack => ("Dive Attack", "Boom-and-Zoom from altitude advantage"),
            AiAction::HighYoYo => ("High Yo-Yo", "Pull up & inside without bleeding speed"),
            AiAction::LowYoYo => ("Low Yo-Yo", "Dip nose to rebuild corner speed, pull up"),
            AiAction::ZoomClimb => ("Zoom Climb", "Convert speed back into altitude"),
            AiAction::Disengage => ("Break away", "Level out and open the gap to 1.2 km"),
            AiAction::Extend => ("Extend & Rebuild", "Unload wings + WEP to regain energy"),
            AiAction::LeadTurnMerge => ("Lead-Turn Merge", "Offset head-on & turn across tail"),
            AiAction::HeadonBreakLeft => ("Break Left", "Head-on collision avoidance!"),
            AiAction::HeadonBreakRight => ("Break Right", "Head-on collision avoidance!"),
            AiAction::BreakTurnLeft => ("Hard Break Left", "Threat on six! Max-G turn left"),
            AiAction::BreakTurnRight => ("Hard Break Right", "Threat on six! Max-G turn right"),
            AiAction::BarrelRoll => ("Barrel Roll", "Throttle chop + barrel roll overshoot trap!"),
            AiAction::RollingScissors => ("Rolling Scissors", "Alternate rolls to force bandit ahead"),
            AiAction::SplitS => ("Split-S Reversal", "Roll inverted & pull through dive"),
            AiAction::TerrainPullUp => ("Pull Up!", "Low altitude danger - climb now!"),
        }
    }
}

/// Bundled UI queries for the Horizon maneuver banner & bottom tactical bar so
/// the update system stays cleanly under Bevy's 16-parameter limit.
#[derive(bevy::ecs::system::SystemParam)]
#[allow(clippy::type_complexity)]
struct AssistHudQueries<'w, 's> {
    horizon_root: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<HorizonBannerRoot>,
            Without<CoachCardRoot>,
            Without<ModeToastNode>,
            Without<HorizonStuntBadgeNode>,
            Without<EnergyBarFill>,
        ),
    >,
    horizon_panel: Query<
        'w,
        's,
        &'static mut BorderColor,
        (
            With<HorizonBannerPanel>,
            Without<CoachCardPanel>,
            Without<HorizonStuntBadgeNode>,
        ),
    >,
    horizon_title: Query<
        'w,
        's,
        (&'static mut Text, &'static mut TextFont, &'static mut TextColor),
        (
            With<HorizonActionTitle>,
            Without<HorizonActionSub>,
            Without<HorizonStuntBadgeText>,
            Without<CoachLineHeader>,
            Without<CoachLineDetail>,
            Without<ModeToastText>,
        ),
    >,
    horizon_sub: Query<
        'w,
        's,
        (&'static mut Text, &'static mut TextFont),
        (
            With<HorizonActionSub>,
            Without<HorizonActionTitle>,
            Without<HorizonStuntBadgeText>,
            Without<CoachLineHeader>,
            Without<CoachLineDetail>,
            Without<ModeToastText>,
        ),
    >,
    stunt_node: Query<
        'w,
        's,
        (&'static mut Node, &'static mut BorderColor),
        (
            With<HorizonStuntBadgeNode>,
            Without<HorizonBannerRoot>,
            Without<CoachCardRoot>,
            Without<ModeToastNode>,
            Without<EnergyBarFill>,
            Without<HorizonBannerPanel>,
            Without<CoachCardPanel>,
        ),
    >,
    stunt_text: Query<
        'w,
        's,
        (&'static mut Text, &'static mut TextFont, &'static mut TextColor),
        (
            With<HorizonStuntBadgeText>,
            Without<HorizonActionTitle>,
            Without<HorizonActionSub>,
            Without<CoachLineHeader>,
            Without<CoachLineDetail>,
            Without<ModeToastText>,
        ),
    >,
    card_root: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<CoachCardRoot>,
            Without<HorizonBannerRoot>,
            Without<ModeToastNode>,
            Without<HorizonStuntBadgeNode>,
            Without<EnergyBarFill>,
        ),
    >,
    card_panel: Query<
        'w,
        's,
        &'static mut BorderColor,
        (
            With<CoachCardPanel>,
            Without<HorizonBannerPanel>,
            Without<HorizonStuntBadgeNode>,
        ),
    >,
    header_q: Query<
        'w,
        's,
        (&'static mut Text, &'static mut TextFont, &'static mut TextColor),
        (
            With<CoachLineHeader>,
            Without<HorizonActionTitle>,
            Without<HorizonActionSub>,
            Without<HorizonStuntBadgeText>,
            Without<CoachLineDetail>,
            Without<ModeToastText>,
        ),
    >,
    energy_bar: Query<
        'w,
        's,
        (&'static mut Node, &'static mut BackgroundColor),
        (
            With<EnergyBarFill>,
            Without<HorizonBannerRoot>,
            Without<CoachCardRoot>,
            Without<ModeToastNode>,
            Without<HorizonStuntBadgeNode>,
        ),
    >,
    detail_q: Query<
        'w,
        's,
        (&'static mut Text, &'static mut TextFont, &'static mut TextColor),
        (
            With<CoachLineDetail>,
            Without<HorizonActionTitle>,
            Without<HorizonActionSub>,
            Without<HorizonStuntBadgeText>,
            Without<CoachLineHeader>,
            Without<ModeToastText>,
        ),
    >,
    toast_node: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<ModeToastNode>,
            Without<HorizonBannerRoot>,
            Without<CoachCardRoot>,
            Without<HorizonStuntBadgeNode>,
            Without<EnergyBarFill>,
        ),
    >,
    toast_text: Query<
        'w,
        's,
        (&'static mut Text, &'static mut TextFont, &'static mut TextColor),
        (
            With<ModeToastText>,
            Without<HorizonActionTitle>,
            Without<HorizonActionSub>,
            Without<HorizonStuntBadgeText>,
            Without<CoachLineHeader>,
            Without<CoachLineDetail>,
        ),
    >,
}

/// Update the Forza Horizon-style maneuver banner, stunt chain popup, visual
/// Boyd energy tug-of-war bar, and mode-switch toast.
fn update_horizon_and_coach_ui(
    assist: Res<PilotAssistState>,
    font: Option<Res<NameplateFont>>,
    menu: Res<GameMenu>,
    spawn_state: Option<Res<SpawnState>>,
    run: Option<Res<RoguelikeRun>>,
    mut ui: AssistHudQueries,
) {
    let cjk = font.as_ref().is_some_and(|f| f.supports_cjk);
    let set_font = |tf: &mut TextFont| {
        if let Some(ref f) = font {
            if tf.font != f.source {
                tf.font = f.source.clone();
            }
        }
    };
    let ui_blocked = menu.open
        || spawn_state.as_deref().is_some_and(|s| s.choosing)
        || run.as_deref().is_some_and(|r| r.is_ui_open());

    // 1. Mode Switch Toast
    if let Ok(mut tn) = ui.toast_node.single_mut() {
        let show_toast = !ui_blocked && assist.switch_toast_timer > 0.0;
        tn.display = if show_toast { Display::Flex } else { Display::None };
        if show_toast {
            if let Ok((mut t, mut tf, mut col)) = ui.toast_text.single_mut() {
                set_font(&mut tf);
                **t = if cjk {
                    format!("已切换辅助档位 → {}  [按 Tab 随时切换]", assist.mode.label(true))
                } else {
                    format!("Assist Mode -> {}  [Tab to cycle]", assist.mode.label(false))
                };
                *col = TextColor(match assist.mode {
                    PilotAssistMode::Autopilot => ACCENT_GOLD,
                    PilotAssistMode::Advisor => ACCENT_CYAN,
                    PilotAssistMode::Off => TEXT_SECONDARY,
                });
            }
        }
    }

    let show_assist = !ui_blocked
        && assist.mode != PilotAssistMode::Off
        && assist.situation.is_some();

    if let Ok(mut hn) = ui.horizon_root.single_mut() {
        hn.display = if show_assist { Display::Flex } else { Display::None };
    }
    if let Ok(mut cn) = ui.card_root.single_mut() {
        cn.display = if show_assist { Display::Flex } else { Display::None };
    }
    if !show_assist {
        return;
    }
    let Some(ref sit) = assist.situation else {
        return;
    };

    // === 2. FORZA HORIZON-STYLE DYNAMIC MANEUVER BANNER ===
    let (act_name, act_tip) = maneuver_coach(sit.action, cjk);
    let banner_col = if sit.action == AiAction::TerrainPullUp || sit.incoming_fire {
        ACCENT_RED
    } else if sit.in_fire_window || sit.action == AiAction::GunAttack {
        ACCENT_GREEN
    } else if sit.action.is_defensive() {
        ACCENT_ORANGE
    } else if assist.is_autopilot() {
        ACCENT_GOLD
    } else {
        ACCENT_CYAN
    };

    if let Ok(mut border) = ui.horizon_panel.single_mut() {
        *border = BorderColor::all(banner_col);
    }
    if let Ok((mut t, mut tf, mut col)) = ui.horizon_title.single_mut() {
        set_font(&mut tf);
        let prefix = if assist.is_autopilot() {
            if cjk { "★ AI代飞 · " } else { "* AUTO: " }
        } else if sit.in_fire_window {
            if cjk { "★ 开火窗口 · " } else { "* FIRE: " }
        } else if sit.action.is_defensive() {
            if cjk { "◆ 机动规避 · " } else { "! EVADE: " }
        } else if cjk {
            "◆ 推荐机动 · "
        } else {
            "> MOVE: "
        };
        **t = format!("{prefix}{act_name}");
        *col = TextColor(banner_col);
    }
    if let Ok((mut t, mut tf)) = ui.horizon_sub.single_mut() {
        set_font(&mut tf);
        **t = act_tip.to_owned();
    }

    // Dynamic Horizon Stunt / Event Chain Popup Pill
    if let Ok((mut snode, mut sborder)) = ui.stunt_node.single_mut() {
        if let Some(ref pop) = assist.active_stunt {
            snode.display = Display::Flex;
            *sborder = BorderColor::all(pop.color);
            if let Ok((mut t, mut tf, mut col)) = ui.stunt_text.single_mut() {
                set_font(&mut tf);
                let combo = if assist.stunt_combo > 1 {
                    format!("   ×{} 连击态势", assist.stunt_combo)
                } else {
                    String::new()
                };
                **t = if cjk {
                    format!("{}{combo}", pop.text_zh)
                } else {
                    format!("{}{combo}", pop.text_ascii)
                };
                *col = TextColor(pop.color);
            }
        } else {
            snode.display = Display::None;
        }
    }

    // === 3. BOTTOM-CENTER VISUAL BOYD ENERGY TUG-OF-WAR & TACTICAL STRIP ===
    let (energy_lbl, energy_col) = if sit.energy_diff_m > 140.0 {
        (if cjk { "能量占优" } else { "E-ADV" }, ACCENT_GREEN)
    } else if sit.energy_diff_m < -140.0 {
        (if cjk { "能量劣势" } else { "E-LOW" }, ACCENT_RED)
    } else {
        (if cjk { "能量均势" } else { "E-EVEN" }, ACCENT_GOLD)
    };

    let posture_lbl = if sit.incoming_fire {
        if cjk { "来袭火力" } else { "! UNDER FIRE !" }
    } else if sit.enemy_aim_at_us_deg < 32.0 && sit.off_nose_deg > 95.0 && sit.range_m < 1100.0 {
        if cjk { "六点受威胁!" } else { "SIX THREAT!" }
    } else if sit.action == AiAction::Disengage {
        if cjk { "正在突围" } else { "EXITING" }
    } else if sit.aspect_deg < 48.0 && sit.off_nose_deg < 45.0 {
        if cjk { "咬尾压制" } else { "ON SIX" }
    } else if sit.aspect_deg > 135.0 && sit.off_nose_deg < 40.0 {
        if cjk { "迎头交汇" } else { "HEAD-ON" }
    } else if sit.range_m < 520.0 && sit.aspect_deg > 70.0 {
        if cjk { "近距缠斗" } else { "SCISSORS" }
    } else if cjk {
        "侧向周旋"
    } else {
        "NEUTRAL"
    };

    if let Ok(mut border) = ui.card_panel.single_mut() {
        *border = BorderColor::all(if sit.incoming_fire || sit.agl_m < 290.0 {
            ACCENT_RED
        } else if assist.is_autopilot() {
            ACCENT_GOLD
        } else {
            energy_col
        });
    }

    if let Ok((mut t, mut tf, mut col)) = ui.header_q.single_mut() {
        set_font(&mut tf);
        **t = if cjk {
            format!(
                "[Tab] {}  |  {}  高{:+.0}m  速{:+.0}km/h  |  {}",
                assist.mode.short_tag(true),
                energy_lbl,
                sit.alt_diff_m,
                sit.speed_diff_kmh,
                posture_lbl
            )
        } else {
            format!(
                "[Tab] {} | {} (Alt {:+.0}m / Spd {:+.0}) | {}",
                assist.mode.short_tag(false),
                energy_lbl,
                sit.alt_diff_m,
                sit.speed_diff_kmh,
                posture_lbl
            )
        };
        *col = TextColor(if assist.is_autopilot() {
            ACCENT_GOLD
        } else {
            energy_col
        });
    }

    // Visual Boyd Specific Energy Tug-of-War Fill (`-600m..+600m` -> `8%..92%`)
    if let Ok((mut bar_node, mut bar_bg)) = ui.energy_bar.single_mut() {
        let pct = (50.0 + (sit.energy_diff_m / 600.0) * 44.0).clamp(6.0, 96.0);
        bar_node.width = percent(pct);
        *bar_bg = BackgroundColor(energy_col);
    }

    let closure_txt = match (sit.closure_mps, cjk) {
        (v, true) if v >= 1. => format!("靠近 {:.0}m/s", v),
        (v, true) if v <= -1. => format!("拉开 {:.0}m/s", -v),
        (v, false) if v >= 1. => format!("closing {:.0}m/s", v),
        (v, false) if v <= -1. => format!("opening {:.0}m/s", -v),
        (_, true) => "间距稳定".into(),
        _ => "steady".into(),
    };

    let (alert_txt, alert_col) = if sit.agl_m < 290.0 {
        (
            if cjk { "警戒: 高度过低，立刻拉起！".into() } else { "LOW ALT - PULL UP!".into() },
            ACCENT_RED,
        )
    } else if matches!(sit.action, AiAction::HeadonBreakLeft | AiAction::HeadonBreakRight) {
        (if cjk { "先避撞，停止对头射击".into() } else { "Break away to avoid collision".into() }, ACCENT_ORANGE)
    } else if sit.incoming_fire {
        (
            if cjk { "避开弹线，先保住速度".into() } else { "Evade fire and keep speed".into() },
            ACCENT_RED,
        )
    } else if sit.action == AiAction::Disengage {
        let remaining = (crate::roguelike::Objective::EXIT_DISTANCE - sit.range_m).max(0.);
        if sit.enemy_aim_at_us_deg < 32. && sit.range_m < 600. {
            (if cjk { "追兵瞄准，侧滚规避！".into() } else { "Threat behind - break!".into() }, ACCENT_RED)
        } else if sit.closure_mps > 1. {
            (if cjk { "追兵逼近，保持加力".into() } else { "Losing ground - use WEP".into() }, ACCENT_ORANGE)
        } else {
            (if cjk { format!("再拉开 {remaining:.0} 米即可返航") } else { format!("{remaining:.0} m left to safety") }, ACCENT_CYAN)
        }
    } else if sit.gun_overheated {
        (
            if cjk { "枪管过热卡壳，松扳机冷却".into() } else { "GUN JAMMED - COOLING".into() },
            ACCENT_RED,
        )
    } else if sit.in_fire_window {
        (
            if cjk { "★ 瞄准绿圈短点开火！".into() } else { "* FIRE WINDOW - SHOOT LEAD! *".into() },
            ACCENT_GREEN,
        )
    } else if sit.player_ias_kmh < sit.min_fight_ias_kmh {
        (
            if cjk {
                format!("低速预警! 改平加力至 {:.0}km/h", sit.corner_ias_kmh)
            } else {
                format!("LOW SPEED! Rebuild to {:.0} km/h", sit.corner_ias_kmh)
            },
            ACCENT_ORANGE,
        )
    } else if sit.target_extending && !sit.incoming_fire && !sit.action.is_defensive() {
        (
            if cjk { "敌机正在拉开，切入内圈咬尾".into() } else { "Enemy extending - cut inside".into() },
            ACCENT_CYAN,
        )
    } else if sit.target_plane.contains("Zero") && sit.player_ias_kmh < 335.0 && sit.range_m < 900.0 {
        (
            if cjk { "对手为零战：切勿低速绕圈，增速拉距！".into() } else { "VS ZERO: DO NOT TURN SLOW!".into() },
            ACCENT_ORANGE,
        )
    } else if sit.gun_heat > 0.72 {
        (
            if cjk { "枪管接近过热，注意短点".into() } else { "Barrel hot - short bursts".into() },
            ACCENT_ORANGE,
        )
    } else if sit.player_ias_kmh > sit.aileron_lock_kmh * 1.15 {
        (
            if cjk { "高速副翼变沉，可拉高悠悠控速".into() } else { "Roll stiffening - High Yo-Yo".into() },
            ACCENT_CYAN,
        )
    } else {
        (
            if cjk {
                format!("最佳角速 ~{:.0}km/h · 盯紧虚线提前圈", sit.corner_ias_kmh)
            } else {
                format!("Corner ~{:.0} km/h | Track lead pip", sit.corner_ias_kmh)
            },
            TEXT_SECONDARY,
        )
    };

    if let Ok((mut t, mut tf, mut col)) = ui.detail_q.single_mut() {
        set_font(&mut tf);
        **t = format!(
            "{:.0}m ({closure_txt})  |  {alert_txt}", sit.range_m
        );
        *col = TextColor(alert_col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assist_mode_cycles_cleanly_through_all_three_tiers() {
        assert_eq!(PilotAssistMode::Advisor.next(), PilotAssistMode::Autopilot);
        assert_eq!(PilotAssistMode::Autopilot.next(), PilotAssistMode::Off);
        assert_eq!(PilotAssistMode::Off.next(), PilotAssistMode::Advisor);
    }

    #[test]
    fn every_bfm_action_has_concise_chinese_and_ascii_coach_copy() {
        let all = [
            AiAction::Pursuit,
            AiAction::LagPursuit,
            AiAction::GunAttack,
            AiAction::DiveAttack,
            AiAction::HighYoYo,
            AiAction::LowYoYo,
            AiAction::ZoomClimb,
            AiAction::Extend,
            AiAction::Disengage,
            AiAction::LeadTurnMerge,
            AiAction::HeadonBreakLeft,
            AiAction::HeadonBreakRight,
            AiAction::BreakTurnLeft,
            AiAction::BreakTurnRight,
            AiAction::BarrelRoll,
            AiAction::RollingScissors,
            AiAction::SplitS,
            AiAction::TerrainPullUp,
        ];
        for act in all {
            let (n_zh, tip_zh) = maneuver_coach(act, true);
            let (n_en, tip_en) = maneuver_coach(act, false);
            assert!(!n_zh.is_empty() && !tip_zh.is_empty());
            assert!(!n_en.is_empty() && !tip_en.is_empty());
        }
    }

    #[test]
    fn advisor_computes_curved_lead_and_autopilot_tracks_enemy_with_camera() {
        let p40_cfg = openthunder::plane_config::default_planes()
            .into_iter()
            .find(|c| c.name == "P-40E Warhawk")
            .unwrap();
        let spec = crate::aircraft::AircraftSpec::from_config(&p40_cfg);

        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<GameMenu>()
            .init_resource::<FreeLook>()
            .init_resource::<MouseAim>()
            .insert_resource(PilotAssistState {
                mode: PilotAssistMode::Advisor,
                ..default()
            })
            .add_systems(Update, step_player_assist);

        let mut p_ac = Aircraft::new(spec.clone());
        p_ac.velocity = Vec3::new(0.0, 0.0, -120.0);
        p_ac.ias = 120.0;
        let player_e = app
            .world_mut()
            .spawn((
                Transform::from_xyz(0.0, 1400.0, 0.0),
                p_ac,
                DamageModel::new(100.0),
                PlayerControlled,
            ))
            .id();

        let mut e_ac = Aircraft::new(spec.clone());
        e_ac.velocity = Vec3::new(110.0, 0.0, 0.0);
        e_ac.ias = 110.0;
        // Place enemy off to our right (beam) at 500 m so Autopilot tracking camera must swing right!
        app.world_mut().spawn((
            Transform::from_xyz(420.0, 1480.0, -240.0),
            e_ac,
            DamageModel::new(100.0),
            AiControlled,
            FighterAi::new("Bandit", 42, false),
        ));

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(20));
        app.update();

        {
            let st = app.world().resource::<PilotAssistState>();
            let lead = st.lead.expect("Advisor should compute curved ballistic lead");
            assert!(lead.aim_world.x > lead.enemy_world.x + 20.0);
            let p_ctrl = app.world().get::<Aircraft>(player_e).unwrap().controls;
            assert_eq!(p_ctrl.pitch, 0.0, "Advisor must never mutate manual controls");
        }

        // Switch to Autopilot -> drives controls AND turns MouseAim camera directly toward enemy!
        app.world_mut()
            .resource_mut::<PilotAssistState>()
            .set_mode(PilotAssistMode::Autopilot);
        for _ in 0..8 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_millis(50));
            app.update();
        }

        {
            let ac = app.world().get::<Aircraft>(player_e).unwrap();
            let active_ctrl =
                ac.controls.pitch.abs() + ac.controls.roll.abs() + ac.controls.yaw.abs();
            assert!(active_ctrl > 0.05, "Autopilot must actively fly the plane");
            let cam_dir = app.world().resource::<MouseAim>().target.normalize_or_zero();
            let to_enemy = Vec3::new(420.0, 80.0, -240.0).normalize();
            assert!(
                cam_dir.dot(to_enemy) > 0.85,
                "Autopilot camera should track toward enemy! cam_dir={cam_dir:?} to_enemy={to_enemy:?}"
            );
        }

        // Switch back to Off -> camera aligns cleanly back to nose & lead clears!
        app.world_mut()
            .resource_mut::<PilotAssistState>()
            .set_mode(PilotAssistMode::Off);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(20));
        app.update();

        let st = app.world().resource::<PilotAssistState>();
        assert!(st.lead.is_none() && st.situation.is_none());
        let cam_after = app.world().resource::<MouseAim>().target.normalize_or_zero();
        assert!(
            cam_after.dot(Vec3::NEG_Z) > 0.99,
            "Exiting Autopilot must align MouseAim cleanly to nose, got {cam_after:?}"
        );
    }
}
