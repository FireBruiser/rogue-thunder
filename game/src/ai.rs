//! War Thunder-inspired fighter AI upgraded with Basic Fighter Maneuvers (BFM)
//! from air combat textbooks (Shaw *Fighter Combat*, Boyd E-M Theory, TOPGUN
//! BFM) and tuned via headless 6-DoF self-play training.
//!
//! # Architecture
//!
//! 1. **Same physical flight envelope & War Thunder Instructor**:
//!    AI aircraft fly through [`crate::flight::instructor_fly_toward`] and the
//!    same 6-DoF rigid-body physics, AoA/G guards, and weapon ballistics as the
//!    player — zero physics cheating.
//! 2. **Textbook BFM & War Thunder Priority Hierarchy**:
//!    - Priority 0: Terrain avoidance (`groundAhead` -> `TerrainPullUp` + WEP).
//!    - Priority 1: Neutral merge lead-turn (`LeadTurnMerge`) & emergency head-on
//!      anti-collision (`HeadonBreakLeft/Right`).
//!    - Priority 2: Defensive BFM (`BreakTurnLeft/Right` into attacker at corner
//!      speed, `BarrelRoll` overshoot trap with throttle chop, `RollingScissors`,
//!      high-altitude `SplitS`) with direction commitment & hysteresis.
//!    - Priority 3: Energy-Maneuverability (Boyd E-M): `LowYoYo` to regain
//!      corner speed inside a turn, `Extend` when critically slow, `HighYoYo`
//!      and `LagPursuit` to convert excess closure/speed without overshooting,
//!      Boom-and-Zoom `DiveAttack` -> `ZoomClimb`.
//!    - Priority 4: 2nd-order curved ballistic-lead gunnery (`GunAttack`)
//!      accounting for target velocity, turn-G acceleration, bullet drag & drop.
//! 3. **Truthful Plan-Before-Execute Intent & 3D Overhead Nameplate**:
//!    Every tactical switch queues a real [`PlannedMove`] displayed directly
//!    above the enemy's callsign in 3D space (with off-screen directional edge
//!    arrow). Both live play and headless self-play call [`step_fighter_ai`].

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use bevy::text::FontSource;

use crate::aircraft::{Aircraft, FlapSetting, PlayerControlled};
use crate::camera::{CameraSet, ChaseCamera};
use crate::combat::{DRAG as COMBAT_DRAG, GRAVITY, Projectile};
use crate::damage::DamageModel;
use crate::flight::{FlightSet, instructor_fly_toward};
use crate::p0_probe::AiControlled;
use crate::spotting::contacts::{AirframeSize, Contact, ContactDot};
use crate::world::Ground;

/// Number of continuous genes in [`AiPolicyParams`].
pub const POLICY_PARAM_COUNT: usize = 30;

/// Tunable tactical BFM policy parameters trained in the headless 6-DoF
/// self-play arena (`--train-ai`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiPolicyParams {
    // --- Boyd Energy-Maneuverability ---
    /// Target corner maneuvering IAS (m/s). Below -> Low Yo-Yo; above -> High Yo-Yo.
    pub corner_ias: f32,
    /// Minimum safe fighting IAS (m/s) before unloading to recover energy.
    pub min_fight_ias: f32,
    /// Specific energy advantage (m) to trigger Boom-and-Zoom DiveAttack.
    pub bnz_energy_adv: f32,
    /// Altitude advantage (m) to trigger DiveAttack.
    pub bnz_alt_adv: f32,
    /// IAS threshold (m/s) to ZoomClimb after a pass/dive.
    pub zoom_exit_ias: f32,
    /// Boyd E-M sustained-turn AoA fraction (`0.48..0.92`) used during turning
    /// pursuit below corner speed to prevent induced-drag energy bleeding.
    pub sustained_aoa_frac: f32,

    // --- Shaw Pursuit Curves & Out-of-Plane BFM ---
    /// Lead-vs-tail pursuit blend aggressiveness.
    pub lead_pursuit_gain: f32,
    /// Range below which excessive closure triggers LagPursuit / HighYoYo (m).
    pub lag_range_max: f32,
    /// Minimum closure speed (m/s) that triggers LagPursuit / HighYoYo.
    pub lag_closure_min: f32,
    /// Aim distance behind bandit tail during LagPursuit (m).
    pub lag_tail_offset: f32,
    /// Vertical pitch-up bias in phase 1 of HighYoYo.
    pub high_yoyo_climb: f32,
    /// Vertical nose-down bias in phase 1 of LowYoYo.
    pub low_yoyo_dive: f32,
    /// Off-nose angle (deg) threshold for HighYoYo inside a turning fight.
    pub high_yoyo_off_nose_deg: f32,
    /// Off-nose angle (deg) threshold for LowYoYo when below corner speed.
    pub low_yoyo_off_nose_deg: f32,

    // --- Neutral Merge & Rolling Scissors ---
    /// Range (m) at which head-on approach executes an oblique LeadTurnMerge.
    pub merge_lead_turn_range: f32,
    /// Vertical climb/dive bias during LeadTurnMerge.
    pub merge_vertical_bias: f32,
    /// Close-in range threshold (m) for RollingScissors.
    pub scissors_range: f32,
    /// Minimum aspect angle (deg) for RollingScissors.
    pub scissors_aspect_deg: f32,

    // --- Defensive BFM ---
    /// Range (m) at which a bandit pointing at our rear triggers defense.
    pub def_threat_range: f32,
    /// Enemy nose cone angle (deg) considered a rear gun threat.
    pub def_threat_cone_deg: f32,
    /// Vertical dive/climb bias during BreakTurn to sustain corner speed.
    pub def_break_dive_bias: f32,
    /// Close rear-threat range (m) to trigger BarrelRoll overshoot trap.
    pub overshoot_trap_range: f32,
    /// Throttle setting during BarrelRoll overshoot trap (forces attacker past).
    pub overshoot_throttle: f32,
    /// Minimum AGL (m) required to perform a Split-S reversal.
    pub split_s_min_agl: f32,

    // --- 2nd-Order Curved Ballistic Gunnery & Planning ---
    /// Curved turn-acceleration lead factor (`0.0` linear .. `0.95` full curved).
    pub accel_lead_gain: f32,
    /// K-14 angular-rate feed-forward time (s) canceling Instructor servo lag on moving targets.
    pub lead_track_ff: f32,
    /// Range (m) to queue GunAttack when nose approaches bandit.
    pub gun_enter_range: f32,
    /// Max range (m) to squeeze the trigger.
    pub gun_fire_range: f32,
    /// Max ballistic lead error (deg) allowed to fire.
    pub gun_fire_err_deg: f32,
    /// Preview countdown (s) before executing a planned maneuver (`>= 0.65s`).
    pub plan_lead_secs: f32,
}

impl AiPolicyParams {
    /// Textbook Shaw/Boyd initial BFM parameters (baseline prior to self-play).
    pub const fn textbook_seed() -> Self {
        Self {
            corner_ias: 102.0,
            min_fight_ias: 68.0,
            bnz_energy_adv: 190.0,
            bnz_alt_adv: 130.0,
            zoom_exit_ias: 115.0,
            sustained_aoa_frac: 0.64,
            lead_pursuit_gain: 0.85,
            lag_range_max: 430.0,
            lag_closure_min: 38.0,
            lag_tail_offset: 135.0,
            high_yoyo_climb: 0.54,
            low_yoyo_dive: 0.30,
            high_yoyo_off_nose_deg: 36.0,
            low_yoyo_off_nose_deg: 44.0,
            merge_lead_turn_range: 680.0,
            merge_vertical_bias: 0.18,
            scissors_range: 420.0,
            scissors_aspect_deg: 76.0,
            def_threat_range: 920.0,
            def_threat_cone_deg: 24.0,
            def_break_dive_bias: -0.06,
            overshoot_trap_range: 360.0,
            overshoot_throttle: 0.36,
            split_s_min_agl: 780.0,
            accel_lead_gain: 0.68,
            lead_track_ff: 0.18,
            gun_enter_range: 920.0,
            gun_fire_range: 760.0,
            gun_fire_err_deg: 2.8,
            plan_lead_secs: 0.72,
        }
    }

    /// Pre-upgrade v1 AI behavior profile (linear lead, max-AoA bleed, no Low Yo-Yo/Lag/Scissors,
    /// used in the headless self-play arena as an objective benchmark).
    pub const fn v1_legacy() -> Self {
        Self {
            corner_ias: 92.0,
            min_fight_ias: 66.0,
            bnz_energy_adv: 260.0,
            bnz_alt_adv: 160.0,
            zoom_exit_ias: 118.0,
            sustained_aoa_frac: 0.95, // v1 always yanked max AoA and bled speed!
            lead_pursuit_gain: 0.55,
            lag_range_max: 100.0,
            lag_closure_min: 120.0,
            lag_tail_offset: 140.0,
            high_yoyo_climb: 0.55,
            low_yoyo_dive: 0.15,
            high_yoyo_off_nose_deg: 42.0,
            low_yoyo_off_nose_deg: 89.0,
            merge_lead_turn_range: 300.0,
            merge_vertical_bias: 0.22,
            scissors_range: 100.0,
            scissors_aspect_deg: 170.0,
            def_threat_range: 1150.0,
            def_threat_cone_deg: 25.0,
            def_break_dive_bias: -0.06,
            overshoot_trap_range: 200.0,
            overshoot_throttle: 1.0,
            split_s_min_agl: 700.0,
            accel_lead_gain: 0.0,
            lead_track_ff: 0.0,
            gun_enter_range: 1050.0,
            gun_fire_range: 820.0,
            gun_fire_err_deg: 5.5,
            plan_lead_secs: 0.85,
        }
    }

    /// Active P-40E Warhawk Champion profile (cross-roster & mirror self-play).
    pub const fn trained() -> Self {
        Self::p40e_champion()
    }

    /// Look up the dedicated 6-DoF self-play Champion genome trained or envelope-calibrated
    /// for every one of our 19 Rank I-IV WWII fighters (`id` or display `name`).
    pub fn for_plane(plane_key: &str) -> Self {
        let k = plane_key.to_ascii_lowercase();
        // --- Rank IV Legendary Superprops (BR 6.0 - 6.7) ---
        if k.contains("p-51h") {
            let mut p = Self::f4u4_champion();
            p.corner_ias = 136.0;
            p.zoom_exit_ias = 166.0;
            p.gun_fire_range = 840.0;
            p.gun_fire_err_deg = 2.45;
            p.sustained_aoa_frac = 0.72;
            p
        } else if k.contains("mk 24") || k.contains("f24") {
            let mut p = Self::spitfire_ix_champion();
            p.corner_ias = 104.0;
            p.zoom_exit_ias = 148.0;
            p.gun_fire_range = 810.0;
            p.gun_fire_err_deg = 2.35;
            p
        // --- Rank IV Superprops (BR 5.7 - 6.7) ---
        } else if k.contains("p-51") || k.contains("p-47") || k.contains("tempest") || k.contains("typhoon") || k.contains("f8f") {
            let mut p = Self::f4u4_champion();
            p.corner_ias = 114.0;
            p.zoom_exit_ias = 152.0;
            p.gun_fire_range = 820.0;
            p.gun_fire_err_deg = 2.45;
            p
        } else if k.contains("ta 152") || k.contains("ta-152") || k.contains("190 d") || k.contains("109 k") {
            let mut p = Self::bf109g6_champion();
            p.corner_ias = 112.0;
            p.zoom_exit_ias = 152.0;
            p.high_yoyo_climb = 0.72;
            p.gun_fire_range = 740.0;
            p.gun_fire_err_deg = 2.25;
            p
        } else if k.contains("la-9") || k.contains("la-7") || k.contains("la-5") || k.contains("yak-3") {
            let mut p = Self::bf109g6_champion();
            p.corner_ias = 104.0;
            p.zoom_exit_ias = 140.0;
            p.sustained_aoa_frac = 0.72;
            p.gun_fire_range = 760.0;
            p.gun_fire_err_deg = 2.40;
            p
        } else if k.contains("ki-84") || k.contains("n1k2") || k.contains("j2m") {
            let mut p = Self::spitfire_ix_champion();
            p.corner_ias = 96.0;
            p.zoom_exit_ias = 138.0;
            p.sustained_aoa_frac = 0.76;
            p.gun_fire_range = 750.0;
            p.gun_fire_err_deg = 2.40;
            p
        // --- Cold War & Modern Soviet Jets ---
        } else if openthunder::planes::is_jet(plane_key) {
            let mut p = Self::f4u4_champion();
            p.corner_ias = 168.0;
            p.min_fight_ias = 95.0;
            p.zoom_exit_ias = 235.0;
            p.gun_enter_range = 1450.0;
            p.gun_fire_range = 1050.0;
            p.gun_fire_err_deg = 2.60;
            p
        // --- Rank III Iconic Aces (BR 4.0 - 5.3) ---
        } else if k.contains("f4u") || k.contains("corsair") || k.contains("f2a") || k.contains("p-39") {
            Self::f4u4_champion()
        } else if k.contains("190") {
            let mut p = Self::f4u4_champion();
            p.corner_ias = 122.0;
            p.scissors_range = 340.0;
            p.overshoot_trap_range = 380.0;
            p.gun_fire_err_deg = 2.45;
            p
        } else if k.contains("109 g-6") || k.contains("109g-6") || k.contains("109 f") {
            Self::bf109g6_champion()
        } else if k.contains("spitfire f mk ix") || k.contains("spitfire_ix") || k.contains("spitfire lf") || k.contains("spitfire f mk xiv") {
            Self::spitfire_ix_champion()
        } else if k.contains("a6m") || k.contains("zero") || k.contains("ki-43") {
            Self::a6m3_zero_champion()
        // --- Rank II Mid-War Fighters (BR 2.7 - 3.7) ---
        } else if k.contains("109") || k.contains("ki-44") || k.contains("he 100") {
            let mut p = Self::bf109g6_champion();
            p.corner_ias = 84.0;
            p.zoom_exit_ias = 118.0;
            p
        } else if k.contains("yak") || k.contains("lagg") {
            let mut p = Self::spitfire_ix_champion();
            p.corner_ias = 84.0;
            p.sustained_aoa_frac = 0.72;
            p.gun_fire_err_deg = 2.35;
            p
        } else if k.contains("spitfire") {
            let mut p = Self::spitfire_ix_champion();
            p.corner_ias = 74.0;
            p
        // --- Rank I Starter Props (BR 1.3 - 2.3) ---
        } else if k.contains("i-153") || k.contains("ki-27") || k.contains("gladiator") || k.contains("i-16") {
            let mut p = Self::a6m3_zero_champion();
            p.corner_ias = 68.0;
            p.min_fight_ias = 46.0;
            p.zoom_exit_ias = 96.0;
            p.gun_fire_range = 640.0;
            p.gun_fire_err_deg = 2.65;
            p
        } else if k.contains("he 112") || k.contains("he-112") || k.contains("p-36") || k.contains("hurricane") {
            let mut p = Self::p40e_champion();
            p.corner_ias = 74.0;
            p.min_fight_ias = 48.0;
            p.zoom_exit_ias = 100.0;
            p.gun_fire_range = 720.0;
            p
        } else {
            Self::p40e_champion()
        }
    }

    /// F4U-4 Corsair Champion: 462 km/h corner speed, 591 km/h zoom exit,
    /// avoids low-speed scissors (220 m), relies on high-speed BnZ & 807 m .50 bursts.
    pub const fn f4u4_champion() -> Self {
        Self {
            corner_ias: 128.38,
            min_fight_ias: 68.04,
            bnz_energy_adv: 236.83,
            bnz_alt_adv: 212.29,
            zoom_exit_ias: 164.14,
            sustained_aoa_frac: 0.837,
            lead_pursuit_gain: 1.132,
            lag_range_max: 260.00,
            lag_closure_min: 36.09,
            lag_tail_offset: 121.00,
            high_yoyo_climb: 0.599,
            low_yoyo_dive: 0.234,
            high_yoyo_off_nose_deg: 21.22,
            low_yoyo_off_nose_deg: 52.89,
            merge_lead_turn_range: 554.78,
            merge_vertical_bias: 0.013,
            scissors_range: 220.00,
            scissors_aspect_deg: 101.93,
            def_threat_range: 1177.23,
            def_threat_cone_deg: 30.70,
            def_break_dive_bias: -0.093,
            overshoot_trap_range: 248.57,
            overshoot_throttle: 0.605,
            split_s_min_agl: 906.45,
            accel_lead_gain: 0.905,
            lead_track_ff: 0.205,
            gun_enter_range: 1150.00,
            gun_fire_range: 806.93,
            gun_fire_err_deg: 3.37,
            plan_lead_secs: 0.678,
        }
    }

    /// Bf 109 G-6 Champion: strictest 60.5% AoA energy discipline, highest High
    /// Yo-Yo usage (12.4%) & Dive Attack (3.9%), nose 20mm sniper discipline (2.35 deg).
    pub const fn bf109g6_champion() -> Self {
        Self {
            corner_ias: 64.00,
            min_fight_ias: 46.51,
            bnz_energy_adv: 211.26,
            bnz_alt_adv: 119.56,
            zoom_exit_ias: 121.17,
            sustained_aoa_frac: 0.605,
            lead_pursuit_gain: 1.132,
            lag_range_max: 366.71,
            lag_closure_min: 48.49,
            lag_tail_offset: 177.41,
            high_yoyo_climb: 0.635,
            low_yoyo_dive: 0.377,
            high_yoyo_off_nose_deg: 35.02,
            low_yoyo_off_nose_deg: 34.37,
            merge_lead_turn_range: 680.60,
            merge_vertical_bias: 0.169,
            scissors_range: 305.19,
            scissors_aspect_deg: 82.34,
            def_threat_range: 620.00,
            def_threat_cone_deg: 15.00,
            def_break_dive_bias: 0.017,
            overshoot_trap_range: 266.02,
            overshoot_throttle: 0.329,
            split_s_min_agl: 854.47,
            accel_lead_gain: 0.704,
            lead_track_ff: 0.227,
            gun_enter_range: 979.45,
            gun_fire_range: 759.24,
            gun_fire_err_deg: 2.35,
            plan_lead_secs: 0.723,
        }
    }

    /// Spitfire F Mk IXc Champion: apex balanced dogfighter (95% decisive mirror
    /// fights, 60-70% vs Bf 109 G-6), crisp 0.65s reaction & 422 m overshoot trap.
    pub const fn spitfire_ix_champion() -> Self {
        Self {
            corner_ias: 74.81,
            min_fight_ias: 54.20,
            bnz_energy_adv: 252.79,
            bnz_alt_adv: 98.67,
            zoom_exit_ias: 104.50,
            sustained_aoa_frac: 0.694,
            lead_pursuit_gain: 0.943,
            lag_range_max: 407.71,
            lag_closure_min: 43.46,
            lag_tail_offset: 131.80,
            high_yoyo_climb: 0.534,
            low_yoyo_dive: 0.356,
            high_yoyo_off_nose_deg: 43.71,
            low_yoyo_off_nose_deg: 48.83,
            merge_lead_turn_range: 654.58,
            merge_vertical_bias: 0.185,
            scissors_range: 285.92,
            scissors_aspect_deg: 105.13,
            def_threat_range: 898.82,
            def_threat_cone_deg: 21.71,
            def_break_dive_bias: -0.083,
            overshoot_trap_range: 422.12,
            overshoot_throttle: 0.359,
            split_s_min_agl: 776.14,
            accel_lead_gain: 0.739,
            lead_track_ff: 0.192,
            gun_enter_range: 997.95,
            gun_fire_range: 757.52,
            gun_fire_err_deg: 2.51,
            plan_lead_secs: 0.650,
        }
    }

    /// P-40E Warhawk Champion: longest gun reach (919 m) & tightest sniper error
    /// (2.32 deg), steep vertical High Yo-Yo (0.803 climb) & sturdy 6x.50 firepower.
    pub const fn p40e_champion() -> Self {
        Self {
            corner_ias: 67.67,
            min_fight_ias: 52.00,
            bnz_energy_adv: 244.28,
            bnz_alt_adv: 223.32,
            zoom_exit_ias: 99.89,
            sustained_aoa_frac: 0.741,
            lead_pursuit_gain: 1.133,
            lag_range_max: 271.07,
            lag_closure_min: 33.79,
            lag_tail_offset: 149.48,
            high_yoyo_climb: 0.803,
            low_yoyo_dive: 0.283,
            high_yoyo_off_nose_deg: 21.73,
            low_yoyo_off_nose_deg: 61.15,
            merge_lead_turn_range: 667.67,
            merge_vertical_bias: 0.285,
            scissors_range: 309.34,
            scissors_aspect_deg: 98.33,
            def_threat_range: 1245.07,
            def_threat_cone_deg: 20.80,
            def_break_dive_bias: 0.044,
            overshoot_trap_range: 382.50,
            overshoot_throttle: 0.778,
            split_s_min_agl: 675.44,
            accel_lead_gain: 0.649,
            lead_track_ff: 0.224,
            gun_enter_range: 969.57,
            gun_fire_range: 919.32,
            gun_fire_err_deg: 2.32,
            plan_lead_secs: 0.724,
        }
    }

    /// A6M3 Zero Champion: 91.2% full-AoA continuous turn dominance at 258 km/h
    /// avg IAS (108 kg/m^2 wing loading), eagerly drags merges into tight low-speed
    /// turning & rolling scissors (65-95% close-in win rate vs heavier fighters).
    pub const fn a6m3_zero_champion() -> Self {
        Self {
            corner_ias: 84.14,
            min_fight_ias: 46.00,
            bnz_energy_adv: 177.25,
            bnz_alt_adv: 164.28,
            zoom_exit_ias: 112.05,
            sustained_aoa_frac: 0.912,
            lead_pursuit_gain: 0.782,
            lag_range_max: 429.40,
            lag_closure_min: 72.00,
            lag_tail_offset: 97.11,
            high_yoyo_climb: 0.662,
            low_yoyo_dive: 0.464,
            high_yoyo_off_nose_deg: 30.57,
            low_yoyo_off_nose_deg: 66.63,
            merge_lead_turn_range: 450.00,
            merge_vertical_bias: 0.060,
            scissors_range: 254.03,
            scissors_aspect_deg: 102.75,
            def_threat_range: 1095.08,
            def_threat_cone_deg: 23.93,
            def_break_dive_bias: 0.031,
            overshoot_trap_range: 223.50,
            overshoot_throttle: 0.613,
            split_s_min_agl: 906.58,
            accel_lead_gain: 0.203,
            lead_track_ff: 0.264,
            gun_enter_range: 1002.04,
            gun_fire_range: 762.37,
            gun_fire_err_deg: 2.79,
            plan_lead_secs: 0.739,
        }
    }

    /// Parameter lower/upper bounds `(min, max)` for multi-aircraft evolutionary training
    /// (spans slow ultralight turnfighters like A6M3 Zero up to fast BnZ heavies like F4U-4).
    pub const BOUNDS: [(f32, f32); POLICY_PARAM_COUNT] = [
        (64.0, 148.0),   // 0 corner_ias (230..533 km/h)
        (46.0, 96.0),    // 1 min_fight_ias
        (100.0, 420.0),  // 2 bnz_energy_adv
        (70.0, 320.0),   // 3 bnz_alt_adv
        (85.0, 168.0),   // 4 zoom_exit_ias
        (0.48, 0.94),    // 5 sustained_aoa_frac
        (0.35, 1.30),    // 6 lead_pursuit_gain
        (260.0, 620.0),  // 7 lag_range_max
        (16.0, 72.0),    // 8 lag_closure_min
        (65.0, 240.0),   // 9 lag_tail_offset
        (0.25, 0.85),    // 10 high_yoyo_climb
        (0.15, 0.52),    // 11 low_yoyo_dive
        (20.0, 62.0),    // 12 high_yoyo_off_nose_deg
        (24.0, 72.0),    // 13 low_yoyo_off_nose_deg
        (450.0, 960.0),  // 14 merge_lead_turn_range
        (-0.14, 0.44),   // 15 merge_vertical_bias
        (220.0, 600.0),  // 16 scissors_range
        (45.0, 125.0),   // 17 scissors_aspect_deg
        (620.0, 1280.0), // 18 def_threat_range
        (15.0, 40.0),    // 19 def_threat_cone_deg
        (-0.22, 0.16),   // 20 def_break_dive_bias
        (210.0, 540.0),  // 21 overshoot_trap_range
        (0.16, 0.78),    // 22 overshoot_throttle
        (600.0, 1140.0), // 23 split_s_min_agl
        (0.0, 0.95),     // 24 accel_lead_gain
        (0.0, 0.34),     // 25 lead_track_ff
        (620.0, 1150.0), // 26 gun_enter_range
        (600.0, 940.0),  // 27 gun_fire_range
        (1.6, 5.0),      // 28 gun_fire_err_deg
        (0.65, 0.92),    // 29 plan_lead_secs
    ];

    pub fn to_array(self) -> [f32; POLICY_PARAM_COUNT] {
        [
            self.corner_ias,
            self.min_fight_ias,
            self.bnz_energy_adv,
            self.bnz_alt_adv,
            self.zoom_exit_ias,
            self.sustained_aoa_frac,
            self.lead_pursuit_gain,
            self.lag_range_max,
            self.lag_closure_min,
            self.lag_tail_offset,
            self.high_yoyo_climb,
            self.low_yoyo_dive,
            self.high_yoyo_off_nose_deg,
            self.low_yoyo_off_nose_deg,
            self.merge_lead_turn_range,
            self.merge_vertical_bias,
            self.scissors_range,
            self.scissors_aspect_deg,
            self.def_threat_range,
            self.def_threat_cone_deg,
            self.def_break_dive_bias,
            self.overshoot_trap_range,
            self.overshoot_throttle,
            self.split_s_min_agl,
            self.accel_lead_gain,
            self.lead_track_ff,
            self.gun_enter_range,
            self.gun_fire_range,
            self.gun_fire_err_deg,
            self.plan_lead_secs,
        ]
    }

    pub fn from_array(v: [f32; POLICY_PARAM_COUNT]) -> Self {
        let mut c = [0.0_f32; POLICY_PARAM_COUNT];
        for i in 0..POLICY_PARAM_COUNT {
            let (lo, hi) = Self::BOUNDS[i];
            c[i] = v[i].clamp(lo, hi);
        }
        c[1] = c[1].min(c[0] - 12.0);
        c[27] = c[27].min(c[26]);
        Self {
            corner_ias: c[0],
            min_fight_ias: c[1],
            bnz_energy_adv: c[2],
            bnz_alt_adv: c[3],
            zoom_exit_ias: c[4],
            sustained_aoa_frac: c[5],
            lead_pursuit_gain: c[6],
            lag_range_max: c[7],
            lag_closure_min: c[8],
            lag_tail_offset: c[9],
            high_yoyo_climb: c[10],
            low_yoyo_dive: c[11],
            high_yoyo_off_nose_deg: c[12],
            low_yoyo_off_nose_deg: c[13],
            merge_lead_turn_range: c[14],
            merge_vertical_bias: c[15],
            scissors_range: c[16],
            scissors_aspect_deg: c[17],
            def_threat_range: c[18],
            def_threat_cone_deg: c[19],
            def_break_dive_bias: c[20],
            overshoot_trap_range: c[21],
            overshoot_throttle: c[22],
            split_s_min_agl: c[23],
            accel_lead_gain: c[24],
            lead_track_ff: c[25],
            gun_enter_range: c[26],
            gun_fire_range: c[27],
            gun_fire_err_deg: c[28],
            plan_lead_secs: c[29],
        }
    }
}

impl Default for AiPolicyParams {
    fn default() -> Self {
        Self::trained()
    }
}

/// Snapshot of the opponent aircraft passed into [`step_fighter_ai`].
#[derive(Clone, Copy, Debug)]
pub struct TargetSnapshot {
    pub pos: Vec3,
    pub vel: Vec3,
    pub fwd: Vec3,
}

/// High-level tactical BFM maneuvers the fighter AI plans and executes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AiAction {
    Pursuit,
    LagPursuit,
    GunAttack,
    DiveAttack,
    HighYoYo,
    LowYoYo,
    ZoomClimb,
    Extend,
    LeadTurnMerge,
    HeadonBreakLeft,
    HeadonBreakRight,
    BreakTurnLeft,
    BreakTurnRight,
    BarrelRoll,
    RollingScissors,
    SplitS,
    TerrainPullUp,
    Disengage,
}

impl AiAction {
    /// Stable integer index `0..18` for telemetry histograms.
    pub const COUNT: usize = 18;

    pub fn index(self) -> usize {
        match self {
            AiAction::Pursuit => 0,
            AiAction::LagPursuit => 1,
            AiAction::GunAttack => 2,
            AiAction::DiveAttack => 3,
            AiAction::HighYoYo => 4,
            AiAction::LowYoYo => 5,
            AiAction::ZoomClimb => 6,
            AiAction::Extend => 7,
            AiAction::LeadTurnMerge => 8,
            AiAction::HeadonBreakLeft => 9,
            AiAction::HeadonBreakRight => 10,
            AiAction::BreakTurnLeft => 11,
            AiAction::BreakTurnRight => 12,
            AiAction::BarrelRoll => 13,
            AiAction::RollingScissors => 14,
            AiAction::SplitS => 15,
            AiAction::TerrainPullUp => 16,
            AiAction::Disengage => 17,
        }
    }

    /// Stable machine-readable identifier for P0/P1 telemetry logs.
    pub fn code(self) -> &'static str {
        match self {
            AiAction::Pursuit => "PURSUIT",
            AiAction::LagPursuit => "LAG_PURSUIT",
            AiAction::GunAttack => "FIRE_BURST",
            AiAction::DiveAttack => "DIVE_ATTACK",
            AiAction::HighYoYo => "HIGH_YOYO",
            AiAction::LowYoYo => "LOW_YOYO",
            AiAction::ZoomClimb => "ZOOM_CLIMB",
            AiAction::Extend => "EXTEND_RECOVER",
            AiAction::LeadTurnMerge => "LEAD_TURN_MERGE",
            AiAction::HeadonBreakLeft => "HEADON_BREAK_L",
            AiAction::HeadonBreakRight => "HEADON_BREAK_R",
            AiAction::BreakTurnLeft => "BREAK_TURN_L",
            AiAction::BreakTurnRight => "BREAK_TURN_R",
            AiAction::BarrelRoll => "BARREL_ROLL",
            AiAction::RollingScissors => "ROLLING_SCISSORS",
            AiAction::SplitS => "SPLIT_S",
            AiAction::TerrainPullUp => "TERRAIN_PULL_UP",
            AiAction::Disengage => "DISENGAGE",
        }
    }

    /// Concise Chinese tactical label shown directly on the enemy's 3D nameplate
    /// (every glyph verified in Windows `simhei.ttf` and `Dengb.ttf`).
    pub fn label_zh(self) -> &'static str {
        match self {
            AiAction::Pursuit => "咬尾追击",
            AiAction::LagPursuit => "滞后咬尾",
            AiAction::GunAttack => "机炮点射",
            AiAction::DiveAttack => "俯冲截击",
            AiAction::HighYoYo => "高悠悠切弯",
            AiAction::LowYoYo => "低悠悠增速",
            AiAction::ZoomClimb => "拉起抢高",
            AiAction::Extend => "脱离回能",
            AiAction::LeadTurnMerge => "迎头抢弯",
            AiAction::HeadonBreakLeft => "左偏避撞",
            AiAction::HeadonBreakRight => "右偏避撞",
            AiAction::BreakTurnLeft => "左急转防卫",
            AiAction::BreakTurnRight => "右急转防卫",
            AiAction::BarrelRoll => "桶滚诱超",
            AiAction::RollingScissors => "滚转剪刀",
            AiAction::SplitS => "半滚倒转",
            AiAction::TerrainPullUp => "低空拉起",
            AiAction::Disengage => "拉开距离",
        }
    }

    /// ASCII fallback label if no CJK font is available on the host OS.
    pub fn label_ascii(self) -> &'static str {
        match self {
            AiAction::Pursuit => "Pursuit",
            AiAction::LagPursuit => "Lag Pursuit",
            AiAction::GunAttack => "GUN BURST",
            AiAction::DiveAttack => "Dive Attack",
            AiAction::HighYoYo => "High Yo-Yo",
            AiAction::LowYoYo => "Low Yo-Yo",
            AiAction::ZoomClimb => "Zoom Climb",
            AiAction::Extend => "Extend",
            AiAction::LeadTurnMerge => "Lead Turn",
            AiAction::HeadonBreakLeft => "Break Left",
            AiAction::HeadonBreakRight => "Break Right",
            AiAction::BreakTurnLeft => "Hard Left",
            AiAction::BreakTurnRight => "Hard Right",
            AiAction::BarrelRoll => "Barrel Roll",
            AiAction::RollingScissors => "Scissors",
            AiAction::SplitS => "Split-S",
            AiAction::TerrainPullUp => "Pull Up",
            AiAction::Disengage => "Disengage",
        }
    }

    /// High-level phase bucket (for compact HUD/log reporting).
    pub fn phase_label(self) -> &'static str {
        match self {
            AiAction::Pursuit | AiAction::LagPursuit | AiAction::HighYoYo | AiAction::LowYoYo => {
                "Pursuit"
            }
            AiAction::GunAttack | AiAction::DiveAttack => "Attack",
            AiAction::LeadTurnMerge
            | AiAction::BreakTurnLeft
            | AiAction::BreakTurnRight
            | AiAction::BarrelRoll
            | AiAction::RollingScissors
            | AiAction::SplitS
            | AiAction::HeadonBreakLeft
            | AiAction::HeadonBreakRight => "Defense",
            AiAction::Extend | AiAction::ZoomClimb | AiAction::Disengage => "Energy",
            AiAction::TerrainPullUp => "Safety",
        }
    }

    /// True if this action poses immediate firing danger to the opponent.
    pub fn is_attack_warning(self) -> bool {
        matches!(self, AiAction::GunAttack | AiAction::DiveAttack)
    }

    /// True if this is a defensive evasion/reversal maneuver.
    pub fn is_defensive(self) -> bool {
        matches!(
            self,
            AiAction::BreakTurnLeft
                | AiAction::BreakTurnRight
                | AiAction::BarrelRoll
                | AiAction::RollingScissors
                | AiAction::SplitS
                | AiAction::LeadTurnMerge
                | AiAction::HeadonBreakLeft
                | AiAction::HeadonBreakRight
        )
    }

    /// True if combat flaps help tighten turn radius during tight high-angle maneuvers.
    /// Note: P-40E combat flaps add +151% parasitic drag (`cd_flap=0.091`), so we
    /// never leave them out during normal pursuit/climb/merge (Boyd E-M discipline!).
    fn wants_combat_flaps(self) -> bool {
        matches!(
            self,
            AiAction::BreakTurnLeft
                | AiAction::BreakTurnRight
                | AiAction::BarrelRoll
                | AiAction::RollingScissors
        )
    }

    /// Minimum commitment duration (seconds) once entered so maneuvers complete cleanly.
    fn min_commit_secs(self) -> f32 {
        match self {
            AiAction::Pursuit => 0.65,
            AiAction::LagPursuit => 0.95,
            AiAction::GunAttack => 0.90,
            AiAction::DiveAttack => 1.25,
            AiAction::HighYoYo => 1.75,
            AiAction::LowYoYo => 1.65,
            AiAction::ZoomClimb => 1.85,
            AiAction::Extend => 1.35,
            AiAction::LeadTurnMerge => 1.25,
            AiAction::HeadonBreakLeft | AiAction::HeadonBreakRight => 1.05,
            AiAction::BreakTurnLeft | AiAction::BreakTurnRight => 1.45,
            AiAction::BarrelRoll => 1.65,
            AiAction::RollingScissors => 1.75,
            AiAction::SplitS => 1.85,
            AiAction::TerrainPullUp => 1.25,
            AiAction::Disengage => 6.0,
        }
    }
}

/// A genuinely queued tactical transition scheduled ahead of execution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlannedMove {
    pub action: AiAction,
    /// Seconds until `action` begins executing.
    pub execute_in: f32,
    /// Committed lateral direction (`+1` right, `-1` left).
    pub side: i8,
}

/// Only the player copilot receives a breakaway order. Enemy pilots always engage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FlightOrder {
    #[default]
    Engage,
    BreakAway,
}

impl FlightOrder {
    pub(crate) fn for_player(goal: crate::roguelike::Objective, has_kill: bool) -> Self {
        if goal == crate::roguelike::Objective::Breakaway && has_kill {
            Self::BreakAway
        } else {
            Self::Engage
        }
    }
}

/// Complete tactical brain & observable intent state for one AI fighter.
#[derive(Component, Clone, Debug)]
pub struct FighterAi {
    pub callsign: String,
    pub(crate) order: FlightOrder,
    pub params: AiPolicyParams,
    pub current: AiAction,
    pub state_time: f32,
    pub min_commit: f32,
    /// Committed side (`+1` right, `-1` left) for the active maneuver.
    pub side: i8,
    /// Upcoming planned maneuver (displayed on the 3D enemy nameplate).
    pub planned: Option<PlannedMove>,
    /// Last sampled overall structural integrity (detects fresh hits).
    pub last_integrity: f32,
    /// Seconds remaining on the "under fire / recent hit" panic awareness.
    pub under_fire_timer: f32,
    /// Hysteresis flag for Vne overspeed throttle cut (`offline_air_control_policy`).
    pub was_fast: bool,
    /// Hysteresis flag for combat flaps (`offline_air_control_policy`).
    pub flaps_deployed: bool,
    /// Reference heading anchored when starting a Break/Split-S/BarrelRoll/Merge.
    pub anchor_dir: Vec3,
    /// Smoothed opponent acceleration for 2nd-order curved ballistic lead.
    pub last_target_vel: Vec3,
    pub target_accel_smooth: Vec3,
    pub has_target_vel: bool,
    /// Smoothed rate of change of ballistic `lead_dir` for K-14 servo lag feed-forward.
    pub last_lead_dir: Vec3,
    pub lead_dir_vel: Vec3,
    pub has_lead_dir: bool,
    /// Telemetry sequence number & log throttle.
    pub seq: u32,
    pub last_log: f32,
    pub rng_state: u64,
    /// True once destroyed (cancels all plans & stops firing).
    pub downed: bool,
    /// Emit `[P0]` stdout logs when running under P0 probe.
    pub log_p0: bool,
}

impl FighterAi {
    pub fn new(callsign: impl Into<String>, seed: u64, log_p0: bool) -> Self {
        let name = callsign.into();
        let params = AiPolicyParams::for_plane(&name);
        Self::with_params(name, seed, log_p0, params)
    }

    pub fn with_params(
        callsign: impl Into<String>,
        seed: u64,
        log_p0: bool,
        params: AiPolicyParams,
    ) -> Self {
        Self {
            callsign: callsign.into(),
            order: FlightOrder::Engage,
            params,
            current: AiAction::Pursuit,
            state_time: 0.0,
            min_commit: 0.5,
            side: 1,
            planned: None,
            last_integrity: 1.0,
            under_fire_timer: 0.0,
            was_fast: false,
            flaps_deployed: false,
            anchor_dir: Vec3::Z,
            last_target_vel: Vec3::ZERO,
            target_accel_smooth: Vec3::ZERO,
            has_target_vel: false,
            last_lead_dir: Vec3::NEG_Z,
            lead_dir_vel: Vec3::ZERO,
            has_lead_dir: false,
            seq: 0,
            last_log: -10.0,
            rng_state: seed | 1,
            downed: false,
            log_p0,
        }
    }

    /// Next pseudo-random `u32` (deterministic xorshift64 for reproducible self-play).
    fn next_rand(&mut self) -> u32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        (x >> 32) as u32
    }

    /// Format the predicted-action line for the enemy's 3D nameplate.
    pub fn intent_line(&self, cjk: bool) -> Option<(String, Color)> {
        if self.downed {
            return None;
        }
        if let Some(plan) = self.planned {
            let name = if cjk {
                plan.action.label_zh()
            } else {
                plan.action.label_ascii()
            };
            let secs = plan.execute_in.max(0.0);
            let text = if cjk {
                format!("→ 下步: {name} ({secs:.1}s)")
            } else {
                format!("> NEXT: {name} ({secs:.1}s)")
            };
            let color = if plan.action.is_attack_warning() {
                Color::srgb(1.0, 0.52, 0.20)
            } else if plan.action == AiAction::TerrainPullUp {
                Color::srgb(0.65, 0.95, 0.65)
            } else {
                Color::srgb(1.0, 0.88, 0.36)
            };
            Some((text, color))
        } else {
            let name = if cjk {
                self.current.label_zh()
            } else {
                self.current.label_ascii()
            };
            let text = if cjk {
                format!("· 机动: {name}")
            } else {
                format!("* {name}")
            };
            let color = if self.current.is_attack_warning() {
                Color::srgb(1.0, 0.55, 0.28)
            } else {
                Color::srgb(0.68, 0.88, 1.0)
            };
            Some((text, color))
        }
    }

    fn queue_plan(
        &mut self,
        action: AiAction,
        execute_in: f32,
        side: i8,
        now: f32,
        range: f32,
        off_nose: f32,
    ) {
        self.planned = Some(PlannedMove {
            action,
            execute_in,
            side,
        });
        self.seq += 1;
        self.last_log = now;
        if self.log_p0 {
            println!(
                "[P0] AI_PLAN t_ms={:.1} seq={} phase={} next_action={} execute_in_ms={:.0} range_m={:.0} off_nose_deg={:.1}",
                crate::p0_probe::elapsed_ms_public(),
                self.seq,
                self.current.phase_label(),
                action.code(),
                execute_in * 1000.0,
                range,
                off_nose.to_degrees()
            );
        }
    }

    fn replan(
        &mut self,
        action: AiAction,
        execute_in: f32,
        side: i8,
        reason: &str,
        now: f32,
        range: f32,
        off_nose: f32,
    ) {
        self.planned = Some(PlannedMove {
            action,
            execute_in,
            side,
        });
        self.seq += 1;
        self.last_log = now;
        if self.log_p0 {
            println!(
                "[P0] AI_REPLAN t_ms={:.1} seq={} phase={} new_next_action={} reason={} range_m={:.0} off_nose_deg={:.1}",
                crate::p0_probe::elapsed_ms_public(),
                self.seq,
                self.current.phase_label(),
                action.code(),
                reason,
                range,
                off_nose.to_degrees()
            );
        }
    }

    fn execute_now(
        &mut self,
        action: AiAction,
        side: i8,
        anchor_dir: Vec3,
        range: f32,
        off_nose: f32,
    ) {
        self.current = action;
        self.side = side;
        self.state_time = 0.0;
        self.min_commit = action.min_commit_secs();
        self.anchor_dir = anchor_dir.normalize_or_zero();
        self.planned = None;
        self.seq += 1;
        if self.log_p0 {
            println!(
                "[P0] AI_EXECUTE t_ms={:.1} seq={} action={} range_m={:.0} off_nose_deg={:.1}",
                crate::p0_probe::elapsed_ms_public(),
                self.seq,
                action.code(),
                range,
                off_nose.to_degrees()
            );
        }
    }
}

/// Loaded UI font for Chinese enemy nameplates (falls back gracefully to Bevy's default font).
#[derive(Resource, Default)]
pub struct NameplateFont {
    pub source: FontSource,
    pub supports_cjk: bool,
}

#[derive(Component)]
struct AiNameplateRoot;
#[derive(Component)]
struct AiNameplateTitle;
#[derive(Component)]
struct AiNameplateIntent;

#[derive(Resource, Default)]
struct AiNameplates(HashMap<Entity, (Entity, Entity, Entity, Entity)>);

pub struct FighterAiPlugin;

impl Plugin for FighterAiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NameplateFont>()
            .init_resource::<AiNameplates>()
            .add_systems(Startup, load_cjk_nameplate_font)
            .add_systems(Update, fighter_ai_step.before(FlightSet))
            .add_systems(
                Update,
                (sync_ai_nameplates, update_ai_nameplates)
                    .chain()
                    .after(CameraSet),
            );
    }
}

fn load_cjk_nameplate_font(
    mut fonts: ResMut<Assets<Font>>,
    mut nameplate_font: ResMut<NameplateFont>,
) {
    #[cfg(windows)]
    {
        use std::path::PathBuf;

        let mut candidates: Vec<PathBuf> = Vec::with_capacity(12);
        // 1. Optional portable font placed beside the executable
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join("font.ttf"));
                candidates.push(dir.join("fonts").join("simhei.ttf"));
            }
        }
        // 2. System Fonts directory via %WINDIR% (supports non-C: Windows installs too!)
        let windir = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let sys_fonts = windir.join("Fonts");
        for name in [
            "simhei.ttf",
            "Dengb.ttf",
            "Deng.ttf",
            "NotoSansSC-VF.ttf",
            "msyh.ttc",
            "simsun.ttc",
        ] {
            candidates.push(sys_fonts.join(name));
        }
        // 3. Per-user installed Windows fonts (%LOCALAPPDATA%\Microsoft\Windows\Fonts)
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let user_fonts = PathBuf::from(local)
                .join("Microsoft")
                .join("Windows")
                .join("Fonts");
            for name in ["simhei.ttf", "Dengb.ttf", "Deng.ttf", "NotoSansSC-VF.ttf"] {
                candidates.push(user_fonts.join(name));
            }
        }

        for path in candidates {
            if let Ok(bytes) = std::fs::read(&path) {
                let handle = fonts.add(Font::from_bytes(bytes));
                nameplate_font.source = FontSource::Handle(handle);
                nameplate_font.supports_cjk = true;
                return;
            }
        }
    }
    // Keep the Chinese UI on PCs without the optional Windows language pack.
    #[cfg(feature = "standalone")]
    {
        let bytes = include_bytes!("../art/fonts/NotoSansSC.ttf");
        nameplate_font.source = FontSource::Handle(fonts.add(Font::from_bytes(bytes.to_vec())));
        nameplate_font.supports_cjk = true;
        info!("Using embedded Noto Sans SC for the portable UI");
    }
    #[cfg(not(any(windows, feature = "standalone")))]
    let _ = (&mut fonts, &mut nameplate_font);
}

/// Iterative 2nd-order curved ballistic lead solver accounting for shooter
/// velocity, target velocity, target turn-G acceleration (`accel_lead_gain`),
/// quadratic projectile air drag (`COMBAT_DRAG`), and gravity drop.
pub fn solve_curved_ballistic_lead(
    shooter_pos: Vec3,
    shooter_vel: Vec3,
    target_pos: Vec3,
    target_vel: Vec3,
    target_accel: Vec3,
    accel_lead_gain: f32,
    muzzle_velocity: f32,
) -> (Vec3, f32) {
    let rel_pos = target_pos - shooter_pos;
    let range = rel_pos.length().max(1.0);
    let speed = muzzle_velocity.max(200.0);
    let mut t = (range / speed).clamp(0.03, 2.2);
    for _ in 0..4 {
        let drag_scale = (1.0 - 0.5 * COMBAT_DRAG * speed * t).clamp(0.55, 1.0);
        let eff_speed = speed * drag_scale;
        let future_target = target_pos
            + target_vel * t
            + target_accel * (0.5 * accel_lead_gain * t * t)
            + Vec3::Y * (0.5 * GRAVITY * t * t);
        let bullet_travel = future_target - (shooter_pos + shooter_vel * t);
        t = (bullet_travel.length() / eff_speed).clamp(0.03, 2.2);
    }
    let aim_point = target_pos
        + target_vel * t
        + target_accel * (0.5 * accel_lead_gain * t * t)
        + Vec3::Y * (0.5 * GRAVITY * t * t)
        - shooter_vel * t;
    let dir = (aim_point - shooter_pos).normalize_or_zero();
    (dir, t)
}

/// 1st-order ballistic lead helper (kept for compatibility & unit tests).
#[cfg(test)]
pub fn solve_ballistic_lead(
    shooter_pos: Vec3,
    shooter_vel: Vec3,
    target_pos: Vec3,
    target_vel: Vec3,
    muzzle_velocity: f32,
) -> (Vec3, f32) {
    solve_curved_ballistic_lead(
        shooter_pos,
        shooter_vel,
        target_pos,
        target_vel,
        Vec3::ZERO,
        0.0,
        muzzle_velocity,
    )
}

/// War Thunder `offline_air_control_policy_common` + BFM throttle/WEP/flaps
/// arbitration (including overshoot-trap throttle chop and lag-pursuit closure
/// matching!).
fn apply_wt_control_policy(
    ai: &mut FighterAi,
    aircraft: &mut Aircraft,
    range: f32,
    closing_speed: f32,
    aspect: f32,
) {
    let spec = &aircraft.spec;
    let p = ai.params;
    let ias = aircraft.ias;

    // Overspeed hysteresis: cut throttle to 35% near Vne to avoid ripping wings.
    let speed_thr = if ai.was_fast { 0.90 } else { 0.95 };
    let fast = ias >= spec.max_ias * speed_thr;
    ai.was_fast = fast;

    // Textbook defensive overshoot trap: brief throttle chop during close BarrelRoll
    // or RollingScissors forces an overtaking attacker out in front of our 3/9 line!
    let overshoot_trap = matches!(ai.current, AiAction::BarrelRoll | AiAction::RollingScissors)
        && range < p.overshoot_trap_range
        && closing_speed < -10.0
        && ias > p.min_fight_ias + 8.0;

    // Offensive closure control: ease throttle in LagPursuit/GunAttack when
    // already close behind the bandit's 6 o'clock and overtaking rapidly.
    let tail_overshoot = matches!(ai.current, AiAction::GunAttack | AiAction::LagPursuit)
        && range < 300.0
        && closing_speed > 26.0
        && aspect < 65.0_f32.to_radians()
        && ias > p.min_fight_ias + 12.0;

    if fast {
        aircraft.throttle = 0.35;
        aircraft.wep = false;
    } else if overshoot_trap {
        aircraft.throttle = p.overshoot_throttle;
        aircraft.wep = false;
    } else if tail_overshoot {
        aircraft.throttle = 0.55;
        aircraft.wep = false;
    } else {
        aircraft.throttle = 1.0;
        let hot = aircraft.wep_heat > 0.88;
        aircraft.wep = spec.has_wep && !hot;
    }

    // Combat flaps hysteresis (WT `offline_air_control_policy` + Boyd E-M discipline):
    // deploy only during tight defensive/scissors turns when we have enough IAS
    // (> 80 m/s) so we don't bleed into a low-speed brick!
    let combat_limit = spec.flap_speed_limits[0];
    let flap_ratio = if ai.flaps_deployed { 0.90 } else { 0.80 };
    let want_flaps = ai.current.wants_combat_flaps()
        && ias < combat_limit * flap_ratio
        && ias > 80.0;
    ai.flaps_deployed = want_flaps;
    aircraft.flaps = if want_flaps {
        FlapSetting::Combat
    } else {
        FlapSetting::Up
    };
}

/// Choose the better lateral break side (`+1` right, `-1` left) for **rear defense**:
/// break INTO the attacker's beam to maximize crossing angle & LOS rate (Shaw Ch. 3).
fn choose_evasion_side(ai: &mut FighterAi, ai_rot: Quat, to_threat_dir: Vec3) -> i8 {
    let right = ai_rot * Vec3::X;
    let side_dot = to_threat_dir.dot(right);
    if side_dot.abs() > 0.12 {
        if side_dot >= 0.0 { 1 } else { -1 }
    } else if ai.next_rand() % 2 == 0 {
        1
    } else {
        -1
    }
}

/// Choose lateral pass side (`+1` right, `-1` left) for **head-on merges**:
/// always step AWAY from the oncoming nose (and default RIGHT per FAR 91.113
/// right-of-way when dead-center) so two head-on fighters separate cleanly with
/// zero mid-air collision risk!
fn choose_headon_side(ai_rot: Quat, to_target_dir: Vec3) -> i8 {
    let right = ai_rot * Vec3::X;
    let side_dot = to_target_dir.dot(right);
    if side_dot > 0.06 {
        -1 // bandit is to our right -> step left (port-to-port separation)
    } else if side_dot < -0.06 {
        1 // bandit is to our left -> step right
    } else {
        1 // dead head-on -> both aircraft break right (zero collision!)
    }
}

/// Choose textbook defensive maneuver based on range, closure, aspect, altitude & speed.
#[allow(clippy::too_many_arguments)]
fn pick_defensive_maneuver(
    ai: &mut FighterAi,
    ai_rot: Quat,
    dir_to_target: Vec3,
    range: f32,
    closing_speed: f32,
    aspect: f32,
    off_nose: f32,
    agl: f32,
    ias: f32,
) -> (AiAction, i8) {
    let p = ai.params;
    let side = choose_evasion_side(ai, ai_rot, dir_to_target);
    let roll = ai.next_rand() % 100;

    // 1. Close-in high-closure attacker on six -> Overshoot Trap Barrel Roll!
    if range < p.overshoot_trap_range
        && (closing_speed < -12.0 || roll < 45)
        && ias > p.min_fight_ias
        && agl > 280.0
    {
        return (AiAction::BarrelRoll, side);
    }
    // 2. Close high-aspect neutral/defensive crossing -> Rolling Scissors!
    if range < p.scissors_range
        && aspect > p.scissors_aspect_deg.to_radians()
        && off_nose < 140.0_f32.to_radians()
        && ias < p.corner_ias * 1.18
        && agl > 260.0
    {
        return (AiAction::RollingScissors, side);
    }
    // 3. High altitude & medium range -> Split-S reversal!
    if agl > p.split_s_min_agl && range > 380.0 && ias < p.corner_ias * 1.12 && roll < 38 {
        return (AiAction::SplitS, side);
    }
    // 4. Default textbook High-G Break Turn INTO the attacker!
    if side >= 0 {
        (AiAction::BreakTurnRight, 1)
    } else {
        (AiAction::BreakTurnLeft, -1)
    }
}

/// Compute the desired 3D world flight direction (and optional roll override)
/// for the AI's currently executing textbook BFM maneuver.
#[allow(clippy::too_many_arguments)]
fn compute_maneuver_guidance(
    ai: &FighterAi,
    ai_pos: Vec3,
    ai_rot: Quat,
    _ai_vel: Vec3,
    ias: f32,
    target: TargetSnapshot,
    lead_dir: Vec3,
    agl: f32,
) -> (Vec3, Option<f32>) {
    let p = ai.params;
    let to_target = target.pos - ai_pos;
    let range = to_target.length().max(1.0);
    let dir_to_target = to_target / range;
    let fwd = ai_rot * Vec3::NEG_Z;
    let horiz_fwd = Vec3::new(fwd.x, 0.0, fwd.z)
        .try_normalize()
        .unwrap_or(Vec3::NEG_Z);
    let horiz_right = horiz_fwd.cross(Vec3::Y).normalize_or_zero();
    let s = if ai.side >= 0 { 1.0_f32 } else { -1.0_f32 };
    let target_dir_vel = target.vel.try_normalize().unwrap_or(target.fwd);

    match ai.current {
        AiAction::TerrainPullUp => ((horiz_fwd + Vec3::Y * 0.68).normalize_or_zero(), None),

        AiAction::GunAttack => {
            let mut dir = lead_dir;
            if agl < 240.0 {
                dir.y = dir.y.max(0.05);
            }
            (dir.normalize_or_zero(), None)
        }

        AiAction::DiveAttack => {
            let mut dir = lead_dir;
            if agl < 360.0 {
                dir.y = dir.y.max(-0.06);
            }
            (dir.normalize_or_zero(), None)
        }

        AiAction::Pursuit => {
            // Adaptive Shaw Lead/Pure/Lag blend:
            // When nose is coming inside ~42 deg and inside 850m, pull crisp
            // curved lead pursuit (`lead_dir`) to bring guns onto the bandit;
            // at wide off-nose angles, blend tail-cut + lead to tighten the circle.
            let target_tail = target.pos - target_dir_vel * (p.lag_tail_offset * 0.55);
            let tail_dir = (target_tail - ai_pos).normalize_or_zero();
            let off_to_lead = fwd.angle_between(lead_dir);
            let gun_align_boost = if off_to_lead < 42.0_f32.to_radians() && range < 850.0 {
                0.88
            } else {
                ((range - 200.0) / 600.0).clamp(0.35, 0.92) * p.lead_pursuit_gain
            };
            let lead_w = gun_align_boost.clamp(0.30, 0.96);
            let mut dir = (tail_dir * (1.0 - lead_w) + lead_dir * lead_w).normalize_or_zero();

            // Reversing >110 deg at moderate/low speed: keep turning in a clean
            // level/slightly-climbing plane (never spiral downward below 700m AGL!).
            if off_to_lead > 110.0_f32.to_radians() && ias < p.corner_ias * 1.12 {
                let horiz = Vec3::new(dir.x, 0.0, dir.z)
                    .try_normalize()
                    .unwrap_or(horiz_right * s);
                let vert = if agl < 650.0 {
                    0.08
                } else if ias < p.corner_ias * 0.85 && agl > 950.0 {
                    -0.08
                } else {
                    dir.y.clamp(-0.04, 0.24)
                };
                dir = (horiz + Vec3::Y * vert).normalize_or_zero();
            }
            if agl < 420.0 {
                dir.y = dir.y.max(0.14);
            }
            (dir.normalize_or_zero(), None)
        }

        AiAction::LagPursuit => {
            // Textbook Shaw Lag Pursuit: place nose behind bandit's tail to
            // bleed closure and stabilize in the 6 o'clock control zone!
            let lag_point = target.pos - target_dir_vel * p.lag_tail_offset;
            let mut dir = (lag_point - ai_pos).normalize_or_zero();
            if agl < 260.0 {
                dir.y = dir.y.max(0.12);
            }
            (dir.normalize_or_zero(), None)
        }

        AiAction::HighYoYo => {
            // Textbook Shaw High Yo-Yo: pull lift vector up & inside bandit's
            // turn to convert surplus speed/closure into altitude & angle-off,
            // then drop back onto the bandit's 6 o'clock!
            let target_tail = target.pos - target_dir_vel * (p.lag_tail_offset * 0.65);
            let tail_dir = (target_tail - ai_pos).normalize_or_zero();
            let climb_bias = if ai.state_time < ai.min_commit * 0.55 {
                p.high_yoyo_climb
            } else {
                0.06
            };
            let dir = (tail_dir + Vec3::Y * climb_bias).normalize_or_zero();
            (dir, None)
        }

        AiAction::LowYoYo => {
            // Textbook Shaw Low Yo-Yo: brief dip below bandit's turn plane ONLY
            // when high enough (> 680m AGL) to accelerate back toward corner speed,
            // then pull cleanly back UP onto curved lead!
            let dive_bias = if ai.state_time < ai.min_commit * 0.45 && agl > 680.0 {
                -p.low_yoyo_dive
            } else {
                0.14
            };
            let mut dir = (lead_dir + Vec3::Y * dive_bias).normalize_or_zero();
            if agl < 520.0 {
                dir.y = dir.y.max(0.12);
            }
            (dir.normalize_or_zero(), None)
        }

        AiAction::ZoomClimb => {
            let away_horiz = Vec3::new(-dir_to_target.x, 0.0, -dir_to_target.z)
                .try_normalize()
                .unwrap_or(horiz_fwd);
            let climb = if ias > p.corner_ias * 0.90 { 0.60 } else { 0.24 };
            ((away_horiz + Vec3::Y * climb).normalize_or_zero(), None)
        }

        AiAction::Disengage => {
            // Exit along the tangent rather than steering toward the pursuer.
            // Keep the outbound heading fixed until the pass or escape is over.
            let heading = Vec3::new(ai.anchor_dir.x, 0., ai.anchor_dir.z)
                .try_normalize().unwrap_or(horiz_fwd);
            let slope = if agl < 480. { 0.18 }
                else if agl > 900. && ias < p.corner_ias * 1.4 { -0.15 }
                else { 0.02 };
            // Dodge distant bursts without turning back into a slower pursuer.
            let jink = if ai.order == FlightOrder::BreakAway && ai.under_fire_timer > 0. {
                heading.cross(Vec3::Y) * (s * 0.24)
            } else {
                Vec3::ZERO
            };
            ((heading + jink + Vec3::Y * slope).normalize_or_zero(), None)
        }

        AiAction::Extend => {
            // Textbook Boyd E-M Unload & Accelerate: keep wings unloaded
            // (`max_aoa_frac = 0.45`) on a curving 55-deg lateral offset so we
            // rebuild corner speed fast at WEP WITHOUT fleeing 1.5 km away!
            let to_horiz = Vec3::new(dir_to_target.x, 0.0, dir_to_target.z)
                .try_normalize()
                .unwrap_or(horiz_fwd);
            let to_right = to_horiz.cross(Vec3::Y).normalize_or_zero();
            let dive = if agl > 820.0 { -0.10 } else { 0.05 };
            let dir = (to_horiz * 0.48 + to_right * (s * 0.86) + Vec3::Y * dive).normalize_or_zero();
            (dir, None)
        }

        AiAction::LeadTurnMerge => {
            // Textbook Shaw Ch.4 3D Oblique Lead Turn Merge:
            // Step cleanly right-of-way off the enemy's gun axis (FAR 91.113)
            // while using an out-of-plane vertical oblique offset to break 2D
            // mirror stalemates, then whip hard across the bandit's 3/9 line!
            let anchor = Vec3::new(ai.anchor_dir.x, 0.0, ai.anchor_dir.z)
                .try_normalize()
                .unwrap_or(horiz_fwd);
            let anchor_right = anchor.cross(Vec3::Y).normalize_or_zero();
            // Positive side -> high oblique, negative/alt -> low-to-level oblique
            // (or climb if below 700m AGL) so two fighters break into a true 3D dogfight!
            let vert_oblique = if agl < 700.0 {
                p.merge_vertical_bias.abs().max(0.16)
            } else if ai.side >= 0 {
                (p.merge_vertical_bias + 0.14).clamp(-0.05, 0.48)
            } else {
                (p.merge_vertical_bias - 0.14).clamp(-0.18, 0.25)
            };
            let dir = if range > 340.0 && ai.state_time < 0.60 {
                (anchor * 0.40 + anchor_right * (s * 0.88) + Vec3::Y * vert_oblique)
                    .normalize_or_zero()
            } else {
                let behind_bandit = target.pos - target_dir_vel * 105.0;
                let mut turn_dir = (behind_bandit - ai_pos).normalize_or_zero();
                turn_dir.y = (turn_dir.y + vert_oblique * 0.55).clamp(-0.12, 0.48);
                if agl < 480.0 {
                    turn_dir.y = turn_dir.y.max(0.12);
                }
                turn_dir.normalize_or_zero()
            };
            (dir, None)
        }

        AiAction::HeadonBreakLeft | AiAction::HeadonBreakRight => {
            let anchor = Vec3::new(ai.anchor_dir.x, 0.0, ai.anchor_dir.z)
                .try_normalize()
                .unwrap_or(horiz_fwd);
            let anchor_right = anchor.cross(Vec3::Y).normalize_or_zero();
            let dir = (anchor * 0.18 + anchor_right * (s * 0.94) + Vec3::Y * 0.28)
                .normalize_or_zero();
            (dir, None)
        }

        AiAction::BreakTurnLeft | AiAction::BreakTurnRight => {
            // Max sustained-G out-of-plane defensive break INTO attacker's beam
            // with vertical weave to shatter the attacker's gun tracking plane!
            let jink = (ai.state_time * 2.4).sin() * 0.18;
            let vert = if agl < 520.0 {
                0.16 + jink.max(0.0)
            } else if ias < p.corner_ias * 0.92 && agl > 850.0 {
                p.def_break_dive_bias + jink
            } else {
                jink + 0.04
            };
            let dir = (horiz_right * s + horiz_fwd * 0.10 + Vec3::Y * vert).normalize_or_zero();
            (dir, None)
        }

        AiAction::BarrelRoll => {
            // Textbook defensive Barrel Roll / Overshoot Trap: helical weave
            // + continuous roll across the attacker's flight path.
            let phase = ai.state_time * 3.3;
            let weave_r = phase.cos() * 0.36 * s;
            let weave_u = phase.sin() * 0.30 + if agl < 360.0 { 0.22 } else { 0.0 };
            let base = if ai.anchor_dir.length_squared() > 0.5 {
                ai.anchor_dir
            } else {
                horiz_fwd
            };
            let base_r = Vec3::new(base.x, 0.0, base.z)
                .try_normalize()
                .unwrap_or(horiz_fwd)
                .cross(Vec3::Y)
                .normalize_or_zero();
            let dir = (base + base_r * weave_r + Vec3::Y * weave_u).normalize_or_zero();
            (dir, Some(s * 0.92))
        }

        AiAction::RollingScissors => {
            // Textbook Rolling Scissors: pull obliquely behind the bandit's
            // passing tail with out-of-plane vertical weave so we force the
            // bandit ahead of our 3/9 line!
            let behind_tail = target.pos - target_dir_vel * 110.0;
            let to_tail = (behind_tail - ai_pos).normalize_or_zero();
            let wave = (ai.state_time * 2.8).sin() * 0.32;
            let mut dir = (to_tail + Vec3::Y * wave).normalize_or_zero();
            if agl < 300.0 {
                dir.y = dir.y.max(0.14);
            }
            // Brief roll reversal accent on crossing phase, then pure Instructor pull.
            let roll_cmd = if (ai.state_time % 1.2) < 0.30 {
                Some(s * 0.72)
            } else {
                None
            };
            (dir.normalize_or_zero(), roll_cmd)
        }

        AiAction::SplitS => {
            // Split-S (`roll180Man`): roll inverted & pull down 180 deg into
            // high-speed dive reversal; auto-level if altitude drops low.
            let back = Vec3::new(-ai.anchor_dir.x, 0.0, -ai.anchor_dir.z)
                .try_normalize()
                .unwrap_or(-horiz_fwd);
            let dir = if agl < 400.0 || ai.state_time > 1.65 {
                (back + Vec3::Y * 0.12).normalize_or_zero()
            } else {
                (back * 0.60 + Vec3::NEG_Y * 0.80).normalize_or_zero()
            };
            (dir, None)
        }
    }
}

/// Pure single-aircraft AI tactical decision + War Thunder Instructor control
/// step. Shared identically by the live game (`fighter_ai_step`) and the
/// headless multi-threaded self-play training arena (`ai_arena.rs`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_fighter_ai(
    ai: &mut FighterAi,
    tf: &Transform,
    aircraft: &mut Aircraft,
    damage: &DamageModel,
    target: TargetSnapshot,
    incoming_fire: bool,
    agl: f32,
    now: f32,
    dt: f32,
) {
    let speed = aircraft.velocity.length();

    // --- 0. Check if out of action (Pilot dead / Bailed out / Fuselage destroyed / Grounded) ---
    if damage.is_out_of_action() || (aircraft.on_ground && speed < 15.0 && agl < 5.0) {
        if !ai.downed {
            ai.downed = true;
            ai.planned = None;
            if ai.log_p0 {
                println!(
                    "[P0] AI_DOWNED t_ms={:.1} seq={} callsign={}",
                    crate::p0_probe::elapsed_ms_public(),
                    ai.seq,
                    ai.callsign
                );
            }
        }
        aircraft.trigger = false;
        aircraft.controls = Default::default();
        aircraft.throttle = 0.0;
        aircraft.wep = false;
        return;
    }

    ai.state_time += dt;
    ai.under_fire_timer = (ai.under_fire_timer - dt).max(0.0);

    // --- 1. Fresh damage or near-miss detection (WT `almostBeenHit`) ---
    let integrity = damage.overall_integrity();
    if integrity < ai.last_integrity - 0.005 {
        ai.under_fire_timer = 2.6;
    }
    ai.last_integrity = integrity;
    if incoming_fire {
        ai.under_fire_timer = ai.under_fire_timer.max(2.0);
    }

    // --- 2. Smoothed opponent turn acceleration (for curved ballistic lead) ---
    if ai.has_target_vel && dt > 1e-4 {
        let raw_accel = ((target.vel - ai.last_target_vel) / dt).clamp_length_max(110.0);
        let alpha = (1.0 - (-8.0 * dt).exp()).clamp(0.0, 1.0);
        ai.target_accel_smooth = ai.target_accel_smooth.lerp(raw_accel, alpha);
    } else {
        ai.target_accel_smooth = Vec3::ZERO;
        ai.has_target_vel = true;
    }
    ai.last_target_vel = target.vel;

    // --- 3. BFM Geometry & Energy-Maneuverability State ---
    let p = ai.params;
    let ai_pos = tf.translation;
    let ai_vel = aircraft.velocity;
    let ai_fwd = tf.rotation * Vec3::NEG_Z;
    let to_target = target.pos - ai_pos;
    let range = to_target.length().max(1.0);
    let dir_to_target = to_target / range;

    // Antenna Train Angle (ATA): angle between our nose and bandit.
    let off_nose = ai_fwd.angle_between(dir_to_target);
    // Bandit's nose angle toward us.
    let target_aim_at_us = target.fwd.angle_between(-dir_to_target);
    // Shaw Aspect Angle (AA): 0 deg = dead 6 o'clock, 90 deg = beam, 180 deg = head-on.
    let aspect = target.fwd.angle_between(dir_to_target);
    let closing_speed = (ai_vel - target.vel).dot(dir_to_target);

    let muzzle_vel = aircraft
        .spec
        .guns
        .iter()
        .enumerate()
        .filter(|(i, _)| aircraft.ammo.get(*i).copied().unwrap_or(0) > 0)
        .max_by(|(_, a), (_, b)| {
            let da = a.muzzles.len() as f32 * a.rounds_per_second * a.damage;
            let db = b.muzzles.len() as f32 * b.rounds_per_second * b.damage;
            da.total_cmp(&db)
        })
        .or_else(|| aircraft.spec.guns.first().map(|g| (0, g)))
        .map_or(870.0, |(_, g)| g.muzzle_velocity);
    let (lead_dir, _) = solve_curved_ballistic_lead(
        ai_pos,
        ai_vel,
        target.pos,
        target.vel,
        ai.target_accel_smooth,
        p.accel_lead_gain,
        muzzle_vel,
    );
    // K-14 angular-rate feed-forward: estimate how fast the ballistic lead
    // direction is moving across the sky so the Instructor's servo lag cancels
    // out during high-deflection turning gun runs!
    if ai.has_lead_dir && dt > 1e-4 {
        let raw_rate = ((lead_dir - ai.last_lead_dir) / dt).clamp_length_max(1.4);
        let alpha = (1.0 - (-10.0 * dt).exp()).clamp(0.0, 1.0);
        ai.lead_dir_vel = ai.lead_dir_vel.lerp(raw_rate, alpha);
    } else {
        ai.lead_dir_vel = Vec3::ZERO;
        ai.has_lead_dir = true;
    }
    ai.last_lead_dir = lead_dir;
    let tracked_lead_dir = (lead_dir + ai.lead_dir_vel * p.lead_track_ff).normalize_or_zero();
    let lead_err = ai_fwd.angle_between(lead_dir);

    let ai_energy = ai_pos.y + speed * speed / (2.0 * GRAVITY);
    let target_speed = target.vel.length();
    let target_energy = target.pos.y + target_speed * target_speed / (2.0 * GRAVITY);
    let energy_adv = ai_energy - target_energy;

    // Physics-based pull-out altitude floor: accounts for vertical sink kinetic
    // recovery (`v_sink^2 / (2*a_pull)`) + reaction/roll-upright margin when inverted.
    let sink = (-ai_vel.y).max(0.0);
    let body_up_y = (tf.rotation * Vec3::Y).y;
    let inverted_margin = if body_up_y < 0.1 { sink * 0.8 + 55.0 } else { 0.0 };
    let pullout_drop = (sink * sink) / 56.0 + sink * 1.35 + inverted_margin;
    let terrain_urgent = agl < 155.0 || (sink > 10.0 && agl < 145.0 + pullout_drop);
    let terrain_caution = sink > 14.0 && agl < 260.0 + pullout_drop * 1.3;

    let headon_geometry = aspect > 130.0_f32.to_radians()
        && off_nose < 40.0_f32.to_radians()
        && closing_speed > 65.0;
    // Emergency mid-air collision avoidance: tighter inside LeadTurnMerge (which
    // already steps off-axis), generous outside so two fighters NEVER ram!
    let collision_range = if ai.current == AiAction::LeadTurnMerge {
        260.0
    } else {
        355.0
    };
    let headon_collision_imminent = headon_geometry
        && range < collision_range
        && off_nose < 32.0_f32.to_radians()
        && target_aim_at_us < 32.0_f32.to_radians();
    let threat_rear = range < p.def_threat_range
        && target_aim_at_us < p.def_threat_cone_deg.to_radians()
        && off_nose > 82.0_f32.to_radians();
    let under_threat =
        threat_rear || (ai.under_fire_timer > 0.0 && off_nose > 50.0_f32.to_radians());

    let cur_side = ai.side;
    let lead_s = p.plan_lead_secs;

    // --- 4. Priority 0: Terrain Pull-Up (WT `groundAhead`) ---
    if terrain_urgent && ai.current != AiAction::TerrainPullUp {
        if ai.planned.is_some() {
            ai.replan(
                AiAction::TerrainPullUp,
                0.0,
                cur_side,
                "GROUND_AHEAD_URGENT",
                now,
                range,
                off_nose,
            );
        }
        ai.execute_now(AiAction::TerrainPullUp, cur_side, ai_fwd, range, off_nose);
    } else if terrain_caution
        && ai.current != AiAction::TerrainPullUp
        && ai.planned.map(|pl| pl.action) != Some(AiAction::TerrainPullUp)
    {
        if ai.planned.is_some() {
            ai.replan(
                AiAction::TerrainPullUp,
                lead_s,
                cur_side,
                "GROUND_AHEAD_CAUTION",
                now,
                range,
                off_nose,
            );
        } else {
            ai.queue_plan(
                AiAction::TerrainPullUp,
                lead_s,
                cur_side,
                now,
                range,
                off_nose,
            );
        }
    }

    // --- 5. Emergency Mid-Air Collision Avoidance (FAR 91.113 separation) ---
    if headon_collision_imminent
        && !matches!(
            ai.current,
            AiAction::HeadonBreakLeft | AiAction::HeadonBreakRight | AiAction::TerrainPullUp
        )
    {
        let s = choose_headon_side(tf.rotation, dir_to_target);
        let act = if s >= 0 {
            AiAction::HeadonBreakRight
        } else {
            AiAction::HeadonBreakLeft
        };
        if ai.planned.is_some() {
            ai.replan(act, 0.0, s, "HEADON_COLLISION_EMERGENCY", now, range, off_nose);
        }
        ai.execute_now(act, s, ai_fwd, range, off_nose);
    }

    // The player can exit a Breakaway after scoring the first kill.
    let exiting = ai.order == FlightOrder::BreakAway;
    let urgent = terrain_urgent || terrain_caution || headon_collision_imminent
        || matches!(ai.current, AiAction::TerrainPullUp | AiAction::HeadonBreakLeft | AiAction::HeadonBreakRight)
        || ai.planned.is_some_and(|pl| pl.action == AiAction::TerrainPullUp);

    if exiting && ai.current != AiAction::Disengage && !urgent && !under_threat && !incoming_fire
        && off_nose > 82_f32.to_radians()
        && (target_aim_at_us > 20_f32.to_radians() || closing_speed < -20.)
    {
        ai.execute_now(AiAction::Disengage, cur_side, ai_fwd, range, off_nose);
    }

    // --- 6. Advance & Validate Active PlannedMove (Cancel/Replan if stale) ---
    if let Some(mut plan) = ai.planned {
        let invalidated_reason = match plan.action {
            AiAction::GunAttack
                if range > p.gun_enter_range + 220.0 || off_nose > 52.0_f32.to_radians() =>
            {
                Some("GUN_WINDOW_LOST")
            }
            AiAction::GunAttack if headon_geometry && range < p.merge_lead_turn_range * 0.72 => {
                Some("HEADON_MERGE_SWITCH")
            }
            AiAction::ZoomClimb | AiAction::Pursuit | AiAction::DiveAttack | AiAction::LagPursuit
                if incoming_fire && off_nose > 65.0_f32.to_radians() =>
            {
                Some("UNDER_FIRE_DEFENSIVE_REPLAN")
            }
            AiAction::SplitS if agl < p.split_s_min_agl * 0.78 => {
                Some("ALTITUDE_TOO_LOW_FOR_SPLIT_S")
            }
            AiAction::LowYoYo if agl < 620.0 => Some("ALTITUDE_TOO_LOW_FOR_LOW_YOYO"),
            _ => None,
        };

        if let Some(reason) = invalidated_reason {
            if reason == "HEADON_MERGE_SWITCH" {
                let s = choose_headon_side(tf.rotation, dir_to_target);
                ai.replan(AiAction::LeadTurnMerge, 0.0, s, reason, now, range, off_nose);
                ai.execute_now(AiAction::LeadTurnMerge, s, ai_fwd, range, off_nose);
            } else if reason == "UNDER_FIRE_DEFENSIVE_REPLAN"
                || reason == "ALTITUDE_TOO_LOW_FOR_SPLIT_S"
            {
                let (act, s) = pick_defensive_maneuver(
                    ai,
                    tf.rotation,
                    dir_to_target,
                    range,
                    closing_speed,
                    aspect,
                    off_nose,
                    agl,
                    aircraft.ias,
                );
                ai.replan(act, lead_s, s, reason, now, range, off_nose);
            } else {
                ai.replan(AiAction::Pursuit, lead_s, cur_side, reason, now, range, off_nose);
            }
        } else {
            plan.execute_in -= dt;
            if plan.execute_in <= 0.0 {
                ai.execute_now(plan.action, plan.side, ai_fwd, range, off_nose);
            } else {
                ai.planned = Some(plan);
            }
        }
    }

    // --- 7. Queue Next Textbook BFM Plan When Ready ---
    if ai.planned.is_none() {
        let committed_done = ai.state_time >= ai.min_commit;

        if ai.current == AiAction::Disengage {
            // Avoid turning back while the player is opening the gap.
            let pass_done = !exiting || (ai.state_time > 20. && closing_speed > -4.);
            let pulling_clear = exiting && range > 600. && closing_speed < -4.;
            if pass_done || (under_threat && !pulling_clear && ai.state_time > 1.5) {
                ai.queue_plan(AiAction::Pursuit, lead_s, cur_side, now, range, off_nose);
            }
        } else if ai.current == AiAction::TerrainPullUp {
            // 7a. Exit TerrainPullUp once safely climbing.
            if agl > 290.0 && ai_vel.y > 8.0 && committed_done {
                ai.queue_plan(AiAction::Pursuit, lead_s, cur_side, now, range, off_nose);
            }
        }
        // 7b. Textbook Neutral Head-On Lead Turn Merge (Shaw Ch.4, safe right-of-way).
        else if headon_geometry
            && range < p.merge_lead_turn_range
            && !matches!(
                ai.current,
                AiAction::LeadTurnMerge | AiAction::HeadonBreakLeft | AiAction::HeadonBreakRight
            )
        {
            let s = choose_headon_side(tf.rotation, dir_to_target);
            ai.queue_plan(AiAction::LeadTurnMerge, lead_s, s, now, range, off_nose);
        }
        // 7c. Defensive BFM when bandit is on six or firing (Shaw Ch.3).
        else if under_threat && (!ai.current.is_defensive() || committed_done) {
            let (act, s) = pick_defensive_maneuver(
                ai,
                tf.rotation,
                dir_to_target,
                range,
                closing_speed,
                aspect,
                off_nose,
                agl,
                aircraft.ias,
            );
            if act != ai.current || ai.state_time >= ai.min_commit + 0.55 {
                ai.queue_plan(act, lead_s, s, now, range, off_nose);
            }
        }
        // 7d. Close-in Rolling Scissors when crossing at high aspect (Shaw Ch.3/4).
        else if range < p.scissors_range
            && aspect > p.scissors_aspect_deg.to_radians()
            && aspect < 142.0_f32.to_radians()
            && off_nose > 42.0_f32.to_radians()
            && off_nose < 138.0_f32.to_radians()
            && aircraft.ias < p.corner_ias * 1.15
            && agl > 300.0
            && ai.current != AiAction::RollingScissors
            && committed_done
        {
            let s = choose_evasion_side(ai, tf.rotation, dir_to_target);
            ai.queue_plan(AiAction::RollingScissors, lead_s, s, now, range, off_nose);
        }
        // 7e. Critically low airspeed -> Low Yo-Yo (ONLY when high > 760m AGL) or Extend.
        else if aircraft.ias < p.min_fight_ias
            && !matches!(ai.current, AiAction::Extend | AiAction::LowYoYo)
            && committed_done
        {
            let recovery = if agl > 760.0 && range < 950.0 {
                AiAction::LowYoYo
            } else {
                AiAction::Extend
            };
            ai.queue_plan(recovery, lead_s, cur_side, now, range, off_nose);
        }
        // 7f. Instant defensive-to-offensive REVERSAL counter-attack!
        // If we are in a defensive maneuver and successfully forced the bandit
        // ahead of our 3/9 line (off_nose < 62 deg & bandit not aiming at us),
        // snap straight onto the offensive without wasting remaining commit time!
        else if ai.current.is_defensive()
            && !matches!(ai.current, AiAction::LeadTurnMerge)
            && off_nose < 62.0_f32.to_radians()
            && target_aim_at_us > 48.0_f32.to_radians()
            && range < 950.0
            && ai.state_time > 0.65
        {
            let counter = if off_nose < 36.0_f32.to_radians() && range < p.gun_enter_range {
                AiAction::GunAttack
            } else {
                AiAction::Pursuit
            };
            ai.queue_plan(counter, lead_s, cur_side, now, range, off_nose);
        }
        // 7g. Offensive Gun Attack anticipation: queue IMMEDIATELY when nose
        // swings inside 38 deg on an offensive maneuver (never miss a snapshot
        // waiting for min_commit to expire!).
        else if range < p.gun_enter_range
            && range > 95.0
            && off_nose < 38.0_f32.to_radians()
            && !(headon_geometry && range < p.merge_lead_turn_range)
            && ai.current != AiAction::GunAttack
            && (!ai.current.is_defensive() || committed_done)
        {
            ai.queue_plan(AiAction::GunAttack, lead_s, cur_side, now, range, off_nose);
        }
        // 7g. Overshoot prevention inside close rear quarter -> High Yo-Yo or Lag Pursuit!
        else if range < p.lag_range_max
            && range > 140.0
            && closing_speed > p.lag_closure_min
            && aspect < 95.0_f32.to_radians()
            && !matches!(ai.current, AiAction::LagPursuit | AiAction::HighYoYo | AiAction::GunAttack)
            && committed_done
        {
            let next = if aircraft.ias > p.corner_ias * 0.94 && agl > 360.0 {
                AiAction::HighYoYo
            } else {
                AiAction::LagPursuit
            };
            ai.queue_plan(next, lead_s, cur_side, now, range, off_nose);
        }
        // 7h. Inside GunAttack: handle imminent overshoot or lost window cleanly.
        else if ai.current == AiAction::GunAttack && committed_done {
            if range < 230.0 && closing_speed > 30.0 {
                let next = if energy_adv > 100.0 || aircraft.ias > p.zoom_exit_ias {
                    AiAction::ZoomClimb
                } else if agl > 360.0 {
                    AiAction::HighYoYo
                } else {
                    AiAction::LagPursuit
                };
                ai.queue_plan(next, lead_s, cur_side, now, range, off_nose);
            } else if range > p.gun_enter_range + 150.0 || off_nose > 42.0_f32.to_radians() {
                ai.queue_plan(AiAction::Pursuit, lead_s, cur_side, now, range, off_nose);
            }
        }
        // 7i. Energy superiority Boom & Zoom (`DiveAttack`).
        else if energy_adv > p.bnz_energy_adv
            && ai_pos.y > target.pos.y + p.bnz_alt_adv
            && range > 550.0
            && ai.current != AiAction::DiveAttack
            && committed_done
        {
            ai.queue_plan(AiAction::DiveAttack, lead_s, cur_side, now, range, off_nose);
        }
        // 7j. Turning fight vertical BFM: High Yo-Yo (fast) vs Low Yo-Yo (slow & high)!
        else if matches!(ai.current, AiAction::Pursuit | AiAction::LagPursuit)
            && ai.state_time > 1.4
            && range < 850.0
            && agl > 380.0
        {
            if aircraft.ias > p.corner_ias * 0.98
                && off_nose > p.high_yoyo_off_nose_deg.to_radians()
            {
                ai.queue_plan(AiAction::HighYoYo, lead_s, cur_side, now, range, off_nose);
            } else if aircraft.ias < p.corner_ias * 0.84
                && off_nose > p.low_yoyo_off_nose_deg.to_radians()
                && agl > 780.0
            {
                ai.queue_plan(AiAction::LowYoYo, lead_s, cur_side, now, range, off_nose);
            }
        }
        // 7k. Finish committed maneuver -> transition to next textbook phase.
        else if ai.current != AiAction::Pursuit && committed_done {
            let done = match ai.current {
                AiAction::Extend => aircraft.ias > p.min_fight_ias + 16.0 || ai.state_time > 2.2,
                AiAction::DiveAttack => range < 300.0 || ai_pos.y < target.pos.y + 35.0,
                AiAction::ZoomClimb => {
                    ai.state_time > 2.4 || aircraft.ias < p.corner_ias * 0.80
                }
                AiAction::LagPursuit => {
                    range > p.lag_range_max + 80.0
                        || closing_speed < 12.0
                        || ai.state_time > 2.2
                }
                _ => true,
            };
            if done {
                let next = if ai.current == AiAction::DiveAttack && aircraft.ias > p.zoom_exit_ias
                {
                    AiAction::ZoomClimb
                } else {
                    AiAction::Pursuit
                };
                ai.queue_plan(next, lead_s, cur_side, now, range, off_nose);
            }
        }
    }

    // --- 8. Execute Through Shared War Thunder Instructor ---
    apply_wt_control_policy(ai, aircraft, range, closing_speed, aspect);

    let (desired_dir, roll_override) = compute_maneuver_guidance(
        ai,
        ai_pos,
        tf.rotation,
        ai_vel,
        aircraft.ias,
        target,
        tracked_lead_dir,
        agl,
    );

    // Boyd E-M AoA Governor:
    // - Gun attacks, emergency defense, and terrain pull-up unlock full 0.95
    //   instantaneous AoA to snap onto gun solutions or dodge bullets.
    // - Sustained turning maneuvers (`Pursuit`, `LagPursuit`, `HighYoYo`,
    //   `LowYoYo`, `LeadTurnMerge`, `ZoomClimb`) modulate AoA by airspeed so
    //   the fighter holds Corner Velocity (`Ps >= 0`) instead of bleeding all
    //   energy into max-AoA induced drag!
    let max_aoa_frac = match ai.current {
        AiAction::Extend | AiAction::Disengage => 0.45, // Truly unloaded low-drag WEP acceleration!
        AiAction::GunAttack
        | AiAction::DiveAttack
        | AiAction::BreakTurnLeft
        | AiAction::BreakTurnRight
        | AiAction::BarrelRoll
        | AiAction::RollingScissors
        | AiAction::SplitS
        | AiAction::HeadonBreakLeft
        | AiAction::HeadonBreakRight
        | AiAction::TerrainPullUp => 0.95,
        _ => {
            let speed_excess = ((aircraft.ias - p.corner_ias * 0.85)
                / (p.corner_ias * 0.25).max(10.0))
                .clamp(0.0, 1.0);
            p.sustained_aoa_frac + (0.94 - p.sustained_aoa_frac) * speed_excess
        }
    };
    aircraft.controls =
        instructor_fly_toward(tf, aircraft, desired_dir, roll_override, max_aoa_frac, dt);

    // Disciplined curved-lead gunnery with physical miss-distance gate:
    // 1. Sustained rhythmic bursts in GunAttack / DiveAttack inside gun_fire_err_deg
    //    (and physical offset <= 15m so long-range shots stay accurate!).
    // 2. Crisp close-in snapshots when an offensive turn sweeps dead across the
    //    bandit's curved lead point (`< 75%` err cone inside 580m).
    let lead_miss_m = range * lead_err.sin();
    let burst_cycle = ai.state_time % 1.30;
    let burst_gate = burst_cycle < 1.08;
    let sustained_fire = matches!(ai.current, AiAction::GunAttack | AiAction::DiveAttack)
        && burst_gate
        && range < p.gun_fire_range
        && range > 75.0
        && lead_err < p.gun_fire_err_deg.to_radians()
        && lead_miss_m < 15.0;
    let snap_fire = matches!(
        ai.current,
        AiAction::Pursuit
            | AiAction::LagPursuit
            | AiAction::HighYoYo
            | AiAction::LowYoYo
            | AiAction::RollingScissors
            | AiAction::LeadTurnMerge
    ) && range < p.gun_fire_range.min(760.0)
        && range > 75.0
        && lead_err < (p.gun_fire_err_deg * 0.78).to_radians()
        && lead_miss_m < 12.0;
    aircraft.trigger = sustained_fire || snap_fire;

    // --- 9. Periodic P0 Telemetry State Log ---
    if ai.log_p0 && now - ai.last_log >= 0.5 {
        ai.last_log = now;
        let (next_code, exec_ms) = match ai.planned {
            Some(pl) => (pl.action.code(), pl.execute_in * 1000.0),
            None => ("HOLD", 0.0),
        };
        println!(
            "[P0] AI_STATE t_ms={:.1} seq={} phase={} current={} next={} execute_in_ms={:.0} range_m={:.0} off_nose_deg={:.1}",
            crate::p0_probe::elapsed_ms_public(),
            ai.seq,
            ai.current.phase_label(),
            ai.current.code(),
            next_code,
            exec_ms,
            range,
            off_nose.to_degrees()
        );
    }
}

/// Bevy Update system driving all local `AiControlled` fighters against the player.
#[allow(clippy::type_complexity)]
pub(crate) fn fighter_ai_step(
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    time: Res<Time>,
    ground: Option<Res<Ground>>,
    player_q: Query<(Entity, &Transform, &Aircraft), (With<PlayerControlled>, Without<AiControlled>)>,
    projectiles: Query<(&Transform, &Projectile)>,
    mut bots: Query<
        (&Transform, &mut Aircraft, &DamageModel, &mut FighterAi),
        (With<AiControlled>, Without<PlayerControlled>),
    >,
) {
    let dt = time.delta_secs().min(0.05);
    if dt <= 0.0 {
        return;
    }
    if run.as_deref().is_some_and(|r| r.time_stopped()) { return; }
    let Ok((player_entity, player_tf, player_ac)) = player_q.single() else {
        return;
    };
    let target = TargetSnapshot {
        pos: player_tf.translation,
        vel: player_ac.velocity,
        fwd: player_tf.rotation * Vec3::NEG_Z,
    };
    let now = time.elapsed_secs();

    let chaff_active = run
        .as_deref()
        .is_some_and(|r| r.active && r.inventory.chaff_blind > 0.0);

    for (tf, mut aircraft, damage, mut ai) in &mut bots {
        let terrain_h = ground
            .as_deref()
            .map(|g| g.height_at(tf.translation.x, tf.translation.z))
            .unwrap_or(0.0);
        let agl = (tf.translation.y - terrain_h).max(0.0);

        // Flare & Chaff countermeasure pod: blind nearby enemies so they break off & stop firing!
        if chaff_active
            && !ai.downed
            && !damage.is_out_of_action()
            && tf.translation.distance_squared(player_tf.translation) <= 950.0 * 950.0
        {
            let away = (tf.translation - player_tf.translation).normalize_or(Vec3::Y);
            let evade_pos = tf.translation + (away + Vec3::Y * 0.55).normalize_or(Vec3::Y) * 1400.0;
            let decoy = TargetSnapshot {
                pos: evade_pos,
                vel: Vec3::ZERO,
                fwd: away,
            };
            step_fighter_ai(&mut ai, tf, &mut aircraft, damage, decoy, true, agl, now, dt);
            aircraft.trigger = false;
            ai.planned = None;
            continue;
        }

        let mut incoming_fire = false;
        for (proj_tf, proj) in &projectiles {
            if proj.owner == player_entity
                && proj_tf.translation.distance_squared(tf.translation) < 65.0 * 65.0
            {
                incoming_fire = true;
                break;
            }
        }

        step_fighter_ai(
            &mut ai,
            tf,
            &mut aircraft,
            damage,
            target,
            incoming_fire,
            agl,
            now,
            dt,
        );
    }
}

/// Keep one reusable contact ribbon per enemy aircraft.
fn sync_ai_nameplates(
    mut commands: Commands,
    font: Res<NameplateFont>,
    mut plates: ResMut<AiNameplates>,
    paper: Option<Res<crate::roguelike_ui::air_art::Stationery>>,
    bots: Query<Entity, With<FighterAi>>,
) {
    let live: HashSet<Entity> = bots.iter().collect();

    for entity in &live {
        if !plates.0.contains_key(entity) {
            let mut dot_id = Entity::PLACEHOLDER;
            let mut title_id = Entity::PLACEHOLDER;
            let mut intent_id = Entity::PLACEHOLDER;
            let root = commands
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        display: Display::None,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    ImageNode {
                        image_mode: bevy::ui::widget::NodeImageMode::Stretch,
                        ..default()
                    },
                    GlobalZIndex(4),
                    AiNameplateRoot,
                ))
                .with_children(|col| {
                    title_id = col
                        .spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                top: percent(0.),
                                left: percent(0.),
                                width: percent(100.),
                                height: percent(68.),
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            Text::new(""),
                            TextLayout::justify(Justify::Center),
                            TextFont {
                                font: paper
                                    .as_deref()
                                    .and_then(|p| p.bold.clone())
                                    .unwrap_or_else(|| font.source.clone()),
                                font_size: FontSize::Px(15.0),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.36, 0.36)),
                            crate::hud::instruments::ink_shadow(),
                            AiNameplateTitle,
                        ))
                        .id();
                    dot_id = col.spawn(ContactDot::bundle()).id();
                    intent_id = col
                        .spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                bottom: percent(102.),
                                padding: UiRect::axes(px(5.), px(2.)),
                                ..default()
                            },
                            Text::new(""),
                            TextLayout::no_wrap(),
                            BackgroundColor(crate::ui_theme::HUD_PANEL_BG),
                            crate::hud::instruments::ink_shadow(),
                            TextFont {
                                font: font.source.clone(),
                                font_size: FontSize::Px(14.0),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.88, 0.36)),
                            AiNameplateIntent,
                        ))
                        .id();
                })
                .id();
            plates
                .0
                .insert(*entity, (root, title_id, intent_id, dot_id));
        }
    }

    plates.0.retain(|entity, (root, _, _, _)| {
        if live.contains(entity) {
            true
        } else {
            commands.entity(*root).despawn();
            false
        }
    });
}

/// Cross-fade overlapping labels by attention without sorting or moving
/// them. The aircraft closer to the middle of the view stays legible.
fn label_opacity(
    id: Entity,
    contact: Contact,
    view: Vec2,
    scale: f32,
    contacts: &[(Entity, Contact)],
) -> f32 {
    let focus = view * 0.5;
    let radius = contact.center.distance(focus);
    let mut fade: f32 = 0.;
    for &(other_id, other) in contacts {
        if id == other_id {
            continue;
        }
        let delta = (contact.above(scale) - other.above(scale)).abs() / scale;
        // Fade most of the secondary ribbon while its text crosses the
        // primary one. A stable tie-break keeps coincident names readable.
        let overlap =
            (1. - (delta.x / 175.).powi(4)).max(0.) * (1. - (delta.y / 38.).powi(4)).max(0.);
        let margin = (radius - other.center.distance(focus)) / scale;
        let tie = if id < other_id { -1. } else { 1. };
        let behind = margin / 12. + tie * (1. - margin.abs() / 12.).max(0.);
        fade = fade.max(overlap * behind.clamp(0., 1.));
    }
    contact.opacity(view) * (1. - 0.97 * fade)
}

/// Project each enemy AI fighter's nameplate directly above the aircraft using
/// the **same-frame** camera transform (zero lag), displaying its name, distance,
/// damage state, and real-time predicted next maneuver.
#[allow(clippy::type_complexity)]
fn update_ai_nameplates(
    font: Res<NameplateFont>,
    plates: Res<AiNameplates>,
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    player_q: Query<
        &Transform,
        (
            With<PlayerControlled>,
            Without<ChaseCamera>,
            Without<FighterAi>,
        ),
    >,
    camera_q: Query<(&Camera, Option<&Transform>, &GlobalTransform), With<ChaseCamera>>,
    bots: Query<(Entity, &Transform, &DamageModel, &FighterAi)>,
    art: Option<Res<crate::hud::instruments::Instruments>>,
    planes: Query<&Aircraft>,
    mut roots: Query<(&mut Node, &mut ImageNode), With<AiNameplateRoot>>,
    mut dots: Query<&mut Node, (With<ContactDot>, Without<AiNameplateRoot>)>,
    mut titles: Query<
        (
            &mut Text,
            &mut TextColor,
            &mut TextFont,
            &mut Node,
            &mut TextShadow,
        ),
        (
            With<AiNameplateTitle>,
            Without<AiNameplateIntent>,
            Without<AiNameplateRoot>,
            Without<ContactDot>,
        ),
    >,
    mut intents: Query<
        (
            &mut Text,
            &mut TextColor,
            &mut Node,
            &mut TextFont,
            &mut TextShadow,
            &mut BackgroundColor,
        ),
        (
            With<AiNameplateIntent>,
            Without<AiNameplateRoot>,
            Without<AiNameplateTitle>,
            Without<ContactDot>,
        ),
    >,
) {
    let ui_open = run.as_deref().is_some_and(|r| r.is_ui_open());
    if ui_open {
        for (mut r, _) in &mut roots {
            r.display = Display::None;
        }
        return;
    }
    let Ok((camera, cam_tf, cam_global_fallback)) = camera_q.single() else {
        return;
    };
    let cam_global = cam_tf
        .map(|t| GlobalTransform::from(*t))
        .unwrap_or(*cam_global_fallback);
    let cam_pos = cam_global.translation();
    let cam_right = cam_global.right().as_vec3();
    let cam_up = cam_global.up().as_vec3();
    let Some(size) = camera.logical_viewport_size() else {
        return;
    };
    if size.min_element() <= 0. {
        return;
    }
    let player_pos = player_q.single().map(|t| t.translation).unwrap_or(cam_pos);
    let cjk = font.supports_cjk;

    let scale = crate::hud::instruments::scale(size);
    let contacts: Vec<_> = bots
        .iter()
        .filter_map(|(id, tf, _, ai)| {
            if ai.downed {
                return None;
            }
            let dimensions = planes.get(id).ok().map(|ac| AirframeSize::from(&ac.spec));
            Contact::project(camera, &cam_global, tf, dimensions).map(|contact| (id, contact))
        })
        .collect();

    for (entity, bot_tf, damage, ai) in &bots {
        let Some(&(root_e, title_e, intent_e, dot_e)) = plates.0.get(&entity) else {
            continue;
        };
        let Ok((mut root_node, mut plate)) = roots.get_mut(root_e) else {
            continue;
        };
        let Ok((mut title_text, mut title_color, mut title_font, mut title_node, mut title_shadow)) =
            titles.get_mut(title_e)
        else {
            continue;
        };
        let Ok((
            mut intent_text,
            mut intent_color,
            mut intent_node,
            mut intent_font,
            mut intent_shadow,
            mut intent_bg,
        )) = intents.get_mut(intent_e)
        else {
            continue;
        };

        let distance = bot_tf.translation.distance(player_pos);
        let dist_str = if distance >= 1000.0 {
            format!("{:.2} km", distance / 1000.0)
        } else {
            format!("{:.0} m", distance)
        };
        let hp_pct = (damage.overall_integrity() * 100.0).round() as i32;

        use crate::ui_theme::{ACCENT_GOLD, PAPER};
        let leader = ai.callsign.contains('★')
            || ai.callsign.contains("LEAD")
            || ai.callsign.contains("ACE")
            || ai.callsign.contains("BOSS")
            || ai.callsign.contains("旗舰");
        let model = planes
            .get(entity)
            .map_or(ai.callsign.as_str(), |ac| ac.spec.name.as_str());
        let model = openthunder::planes::display_name(model, cjk);
        let star = if leader && !model.starts_with('★') {
            if cjk { "★ " } else { "* " }
        } else {
            ""
        };
        let model_width: f32 = model.chars().map(|c| if c.is_ascii() { 4.5 } else { 8. }).sum();
        let width = (126. + model_width + if leader { 10. } else { 0. }).min(208.) * scale;
        root_node.width = px(width);
        root_node.height = px(38. * scale);
        if let Some(art) = &art {
            plate.image = if leader {
                art.leader.clone()
            } else {
                art.tag.clone()
            };
        }
        let contact = if ai.downed {
            Contact::project(camera, &cam_global, bot_tf, None)
        } else {
            contacts
                .iter()
                .find(|(id, _)| *id == entity)
                .map(|(_, c)| *c)
        };
        let (origin, opacity, arrow) = if let Some(c) = contact {
            let origin = c.above(scale) - Vec2::new(width * 0.5, 38. * scale);
            (origin, label_opacity(entity, c, size, scale, &contacts), "")
        } else if !ai.downed {
            let to_anchor = bot_tf.translation - cam_pos;
            let dx = to_anchor.dot(cam_right);
            let dy = -to_anchor.dot(cam_up);
            let dir2 = Vec2::new(dx, dy).try_normalize().unwrap_or(Vec2::Y);
            let half = size * 0.5 - Vec2::new(width * 0.5 + 6., 43. * scale);
            let tx = if dir2.x.abs() > 1e-4 {
                half.x / dir2.x.abs()
            } else {
                f32::INFINITY
            };
            let ty = if dir2.y.abs() > 1e-4 {
                half.y / dir2.y.abs()
            } else {
                f32::INFINITY
            };
            let pos = size * 0.5 + dir2 * tx.min(ty);
            let arrow = if dir2.x.abs() > dir2.y.abs() {
                if dir2.x > 0.0 {
                    if cjk { "→" } else { ">" }
                } else if cjk {
                    "←"
                } else {
                    "<"
                }
            } else if dir2.y > 0.0 {
                if cjk { "↓" } else { "v" }
            } else if cjk {
                "↑"
            } else {
                "^"
            };
            (pos - Vec2::new(width * 0.5, 19. * scale), 0.48, arrow)
        } else {
            root_node.display = Display::None;
            continue;
        };
        root_node.left = px(origin.x);
        root_node.top = px(origin.y);
        root_node.display = Display::Flex;
        if let Ok(mut dot) = dots.get_mut(dot_e) {
            ContactDot::place(&mut dot, contact, origin);
        }
        plate.color = Color::WHITE.with_alpha(opacity * if ai.downed { 0.58 } else { 0.88 });
        title_shadow.color.set_alpha(0.85 * opacity);
        if ai.downed {
            let reason = if damage.bailout_reason != crate::damage::BailoutReason::None {
                if cjk {
                    damage.bailout_reason.label_zh()
                } else {
                    damage.bailout_reason.label_ascii()
                }
            } else if cjk {
                "已击落"
            } else {
                "DOWN"
            };
            **title_text = if cjk {
                format!("× {star}{model}  {reason} ({dist_str})")
            } else {
                format!("X {}  {reason} ({dist_str})", ai.callsign)
            };
            *title_color = TextColor(if damage.bailed_out {
                Color::srgb(0.95, 0.78, 0.34)
            } else {
                Color::srgb(0.68, 0.70, 0.74)
            });
        } else {
            let hp = if hp_pct < 99 {
                format!("  {hp_pct}%")
            } else {
                String::new()
            };
            let prefix = if arrow.is_empty() { "" } else { " " };
            **title_text = format!("{arrow}{prefix}{star}{model}  {dist_str}{hp}");
            *title_color = TextColor(if leader { ACCENT_GOLD } else { PAPER });
        }
        title_color.0.set_alpha(opacity);

        // The optional maneuver line grows upwards, leaving the name in place.
        intent_font.font_size = FontSize::Px(12. * scale);
        if (distance < 1350. || ai.planned.is_some() && distance < 2400.)
            && let Some((line, color)) = ai.intent_line(cjk)
        {
            **intent_text = line;
            *intent_color = TextColor(color.with_alpha(opacity));
            intent_shadow.color.set_alpha(0.85 * opacity);
            intent_bg.0 = crate::ui_theme::HUD_PANEL_BG.with_alpha(0.74 * opacity);
            intent_node.display = Display::Flex;
        } else {
            intent_node.display = Display::None;
            intent_text.0.clear();
        }

        let units = title_text
            .0
            .chars()
            .map(|c| {
                if c == ' ' {
                    0.3
                } else if c.is_ascii() {
                    0.56
                } else {
                    1.
                }
            })
            .sum::<f32>();
        let size = (width * 0.81 / units.max(1.)).min(16. * scale);
        title_font.font_size = FontSize::Px(size);
        title_node.top = px((26. * scale - size * 1.24) * 0.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aircraft::AircraftSpec;
    use bevy::camera::{CameraProjection, PerspectiveProjection, RenderTargetInfo};

    #[test]
    fn overlapping_contacts_keep_their_anchors_and_follow_the_view_center() {
        let view = Vec2::new(1280., 720.);
        let mut camera = Camera::default();
        camera.computed.clip_from_view = PerspectiveProjection {
            fov: std::f32::consts::FRAC_PI_2,
            aspect_ratio: view.x / view.y,
            ..default()
        }
        .get_clip_from_view();
        camera.computed.target_info = Some(RenderTargetInfo {
            physical_size: view.as_uvec2(),
            scale_factor: 1.,
        });
        let [a, b] = [Entity::from_bits(1), Entity::from_bits(2)];
        let scale = crate::hud::instruments::scale(view);
        for dx in [0., -36.] {
            let project = |x| {
                Contact::project(
                    &camera,
                    &GlobalTransform::IDENTITY,
                    &Transform::from_xyz(x, 0., -360.),
                    None,
                )
                .unwrap()
            };
            let first = project(dx);
            let second = project(dx + 36.);
            let contacts = [(a, first), (b, second)];
            let alpha_a = label_opacity(a, first, view, scale, &contacts);
            let alpha_b = label_opacity(b, second, view, scale, &contacts);
            assert_eq!(alpha_a > alpha_b, dx == 0.);
            assert!(alpha_a.max(alpha_b) > 0.95 && alpha_a.min(alpha_b) < 0.1);
            for (_, contact) in contacts {
                let label = contact.above(scale);
                assert_eq!(label.x, contact.center.x);
                assert!((0.0..10.).contains(&(contact.center.y - label.y)));
            }
        }
    }

    fn p40e_spec() -> AircraftSpec {
        AircraftSpec::from_config(
            &openthunder::plane_config::default_planes()
                .into_iter()
                .find(|c| c.name == "P-40E Warhawk")
                .unwrap(),
        )
    }

    fn step_abeam(brain: &mut FighterAi, agl: f32, incoming: bool) -> bool {
        let mut ac = Aircraft::new(p40e_spec());
        ac.velocity = Vec3::NEG_Z * 100.;
        ac.ias = 100.;
        let target = TargetSnapshot {
            pos: Vec3::new(450., 1200., 0.),
            vel: ac.velocity,
            fwd: Vec3::NEG_Z,
        };
        step_fighter_ai(
            brain, &Transform::from_xyz(0., 1200., 0.), &mut ac, &DamageModel::new(100.),
            target, incoming, agl, 0., 0.02,
        );
        ac.trigger
    }

    #[test]
    fn escape_needs_a_breakaway_kill_and_yields_to_safety() {
        use crate::roguelike::Objective;
        for (goal, kill, should_exit) in [
            (Objective::Breakaway, false, false),
            (Objective::Breakaway, true, true),
            (Objective::Sweep, true, false),
            (Objective::Intercept, true, false),
        ] {
            let mut brain = FighterAi::new("Test", 42, false);
            brain.order = FlightOrder::for_player(goal, kill);
            assert!(!step_abeam(&mut brain, 1200., false));
            assert_eq!(brain.current == AiAction::Disengage, should_exit);
            step_abeam(&mut brain, 90., false);
            assert_eq!(brain.current, AiAction::TerrainPullUp);
        }
    }

    #[test]
    fn copilot_keeps_opening_the_gap_under_distant_fire() {
        let mut brain = FighterAi::new("Test", 42, false);
        brain.order = FlightOrder::BreakAway;
        step_abeam(&mut brain, 1200., false);
        brain.state_time = 21.;
        let mut ac = Aircraft::new(p40e_spec());
        ac.velocity = Vec3::NEG_Z * 100.;
        ac.ias = 100.;
        let target = TargetSnapshot {
            pos: Vec3::new(0., 1200., 900.),
            vel: Vec3::NEG_Z * 80.,
            fwd: Vec3::NEG_Z,
        };
        step_fighter_ai(
            &mut brain, &Transform::from_xyz(0., 1200., 0.), &mut ac,
            &DamageModel::new(100.), target, true, 1200., 21., 0.02,
        );
        assert_eq!(brain.current, AiAction::Disengage);
        assert!(brain.planned.is_none());
        assert!(!ac.trigger);
    }

    #[test]
    fn unassigned_fighters_keep_their_dogfight_policy() {
        let mut enemy = FighterAi::new("Enemy", 42, false);
        assert_eq!(enemy.order, FlightOrder::Engage);
        for _ in 0..3000 {
            step_abeam(&mut enemy, 1200., false);
            assert_ne!(enemy.current, AiAction::Disengage);
            assert_ne!(enemy.planned.map(|p| p.action), Some(AiAction::Disengage));
        }
    }

    #[test]
    fn ballistic_lead_aims_ahead_of_crossing_target_and_compensates_gravity() {
        let shooter_pos = Vec3::new(0.0, 1000.0, 0.0);
        let shooter_vel = Vec3::new(0.0, 0.0, -120.0);
        let target_pos = Vec3::new(0.0, 1000.0, -500.0);
        let target_vel = Vec3::new(120.0, 0.0, 0.0);

        let (lead_dir, tof) =
            solve_ballistic_lead(shooter_pos, shooter_vel, target_pos, target_vel, 870.0);
        assert!(tof > 0.4 && tof < 0.85, "unexpected tof {tof}");
        assert!(lead_dir.x > 0.08, "must lead crossing target: {lead_dir:?}");
        assert!(lead_dir.y > 0.001, "must compensate drop: {lead_dir:?}");

        // Curved 2nd-order lead pulls further inside a turning target!
        let (curved_dir, _) = solve_curved_ballistic_lead(
            shooter_pos,
            shooter_vel,
            target_pos,
            target_vel,
            Vec3::new(0.0, 50.0, 0.0), // target pulling 5G upward
            0.75,
            870.0,
        );
        assert!(
            curved_dir.y > lead_dir.y + 0.008,
            "curved lead should pull above linear lead for upward-turning target"
        );
    }

    #[test]
    fn terrain_danger_forces_immediate_pull_up_and_cancels_attack_plan() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .add_systems(Update, fighter_ai_step);

        let mut player = Aircraft::new(p40e_spec());
        player.velocity = Vec3::NEG_Z * 120.0;
        app.world_mut().spawn((
            Transform::from_translation(Vec3::new(0.0, 1200.0, -500.0)),
            player,
            PlayerControlled,
        ));

        let dive_rot = Quat::from_rotation_x(-30.0_f32.to_radians());
        let mut enemy = Aircraft::new(p40e_spec());
        enemy.velocity = (dive_rot * Vec3::NEG_Z) * 130.0;
        let mut ai = FighterAi::new("P-40E", 42, false);
        ai.planned = Some(PlannedMove {
            action: AiAction::GunAttack,
            execute_in: 0.6,
            side: 1,
        });
        let bot = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, 90.0, 0.0)).with_rotation(dive_rot),
                enemy,
                DamageModel::new(100.0),
                AiControlled,
                ai,
            ))
            .id();

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.02));
        app.update();

        let ai = app.world().get::<FighterAi>(bot).unwrap();
        let ac = app.world().get::<Aircraft>(bot).unwrap();
        assert_eq!(ai.current, AiAction::TerrainPullUp);
        assert!(ac.controls.pitch > 0.3, "got pitch={}", ac.controls.pitch);
    }

    #[test]
    fn threat_on_six_plans_and_executes_defensive_maneuver() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .add_systems(Update, fighter_ai_step);

        let mut player = Aircraft::new(p40e_spec());
        player.velocity = Vec3::NEG_Z * 130.0;
        app.world_mut().spawn((
            Transform::from_translation(Vec3::new(0.0, 1200.0, 450.0)),
            player,
            PlayerControlled,
        ));

        let mut enemy = Aircraft::new(p40e_spec());
        enemy.velocity = Vec3::NEG_Z * 115.0;
        let bot = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, 1200.0, 0.0)),
                enemy,
                DamageModel::new(100.0),
                AiControlled,
                FighterAi::new("P-40E", 7, false),
            ))
            .id();

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.02));
        app.update();

        let plan = app
            .world()
            .get::<FighterAi>(bot)
            .unwrap()
            .planned
            .expect("AI should plan a defensive maneuver when player is on its six");
        assert!(plan.action.is_defensive(), "got {:?}", plan.action);
        assert!(plan.execute_in >= 0.60, "got {}", plan.execute_in);

        for _ in 0..55 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(0.02));
            app.update();
        }
        let ai = app.world().get::<FighterAi>(bot).unwrap();
        assert_eq!(ai.current, plan.action);
    }

    #[test]
    fn nameplate_displays_enemy_name_distance_and_predicted_action_then_clears_when_downed() {
        let mut app = App::new();
        app.init_resource::<NameplateFont>()
            .init_resource::<AiNameplates>()
            .add_systems(Update, (sync_ai_nameplates, update_ai_nameplates).chain());

        app.world_mut().resource_mut::<NameplateFont>().supports_cjk = true;

        let proj = PerspectiveProjection {
            fov: std::f32::consts::FRAC_PI_4,
            aspect_ratio: 1280.0 / 720.0,
            ..default()
        };
        let mut cam = Camera::default();
        cam.computed.clip_from_view = proj.get_clip_from_view();
        cam.computed.target_info = Some(RenderTargetInfo {
            physical_size: UVec2::new(1280, 720),
            scale_factor: 1.0,
        });
        let cam_tf = Transform::from_translation(Vec3::new(0.0, 1000.0, 18.0));
        app.world_mut()
            .spawn((cam, cam_tf, GlobalTransform::from(cam_tf), ChaseCamera));
        app.world_mut().spawn((
            Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0)),
            PlayerControlled,
        ));

        let mut ai = FighterAi::new("P-40E 敌机", 9, false);
        ai.planned = Some(PlannedMove {
            action: AiAction::BreakTurnRight,
            execute_in: 0.9,
            side: 1,
        });
        let bot = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, 1000.0, -600.0)),
                DamageModel::new(100.0),
                AiControlled,
                ai,
            ))
            .id();

        app.update();

        let (root_e, title_e, intent_e, _) = app.world().resource::<AiNameplates>().0[&bot];
        assert_eq!(app.world().get::<Node>(root_e).unwrap().display, Display::Flex);
        let title = &app.world().get::<Text>(title_e).unwrap().0;
        let intent = &app.world().get::<Text>(intent_e).unwrap().0;
        assert!(title.contains("P-40E 敌机") && title.contains("600 m"), "title={title}");
        assert!(intent.contains("右急转防卫") && intent.contains("0.9s"), "intent={intent}");

        app.world_mut().get_mut::<FighterAi>(bot).unwrap().downed = true;
        app.world_mut().get_mut::<FighterAi>(bot).unwrap().planned = None;
        app.update();
        assert_eq!(
            app.world().get::<Node>(intent_e).unwrap().display,
            Display::None
        );
    }

    #[test]
    fn dogfight_simulation_stays_airborne_executes_plans_and_tracks_player() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default()).add_systems(
            Update,
            (fighter_ai_step, crate::flight::flight_dynamics).chain(),
        );

        let mut player = Aircraft::new(p40e_spec());
        player.velocity = Vec3::NEG_Z * 118.0;
        player.throttle = 0.9;
        player.gear_down = false;
        app.world_mut().spawn((
            Transform::from_translation(Vec3::new(0.0, 1000.0, 900.0)),
            player,
            DamageModel::new(100.0),
            PlayerControlled,
        ));

        let enemy_rot = Quat::from_rotation_y(std::f32::consts::PI - 0.04);
        let mut enemy = Aircraft::new(p40e_spec());
        enemy.velocity = (enemy_rot * Vec3::NEG_Z) * 118.0;
        enemy.throttle = 0.9;
        enemy.gear_down = false;
        let bot = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(80.0, 1050.0, -900.0))
                    .with_rotation(enemy_rot),
                enemy,
                DamageModel::new(100.0),
                AiControlled,
                FighterAi::new("P-40E", 0xCAFE, false),
            ))
            .id();

        let mut min_alt = f32::INFINITY;
        let mut saw_plan = false;
        let mut saw_fire = false;
        let mut saw_maneuver_switch = false;
        let dt = std::time::Duration::from_secs_f32(0.02);

        for _ in 0..700 {
            app.world_mut().resource_mut::<Time>().advance_by(dt);
            app.update();
            let tf = app.world().get::<Transform>(bot).unwrap();
            let ac = app.world().get::<Aircraft>(bot).unwrap();
            let ai = app.world().get::<FighterAi>(bot).unwrap();
            min_alt = min_alt.min(tf.translation.y);
            if ai.planned.is_some() {
                saw_plan = true;
            }
            if ac.trigger {
                saw_fire = true;
            }
            if ai.current != AiAction::Pursuit {
                saw_maneuver_switch = true;
            }
            assert!(tf.translation.is_finite() && ac.velocity.is_finite());
        }

        let final_ai = app.world().get::<FighterAi>(bot).unwrap();
        let final_ac = app.world().get::<Aircraft>(bot).unwrap();
        assert!(min_alt > 180.0 && !final_ac.on_ground, "min_alt={min_alt:.1}m");
        assert!(saw_plan, "AI should queue visible planned maneuvers");
        assert!(saw_maneuver_switch, "AI should execute tactical maneuvers");
        assert!(saw_fire, "AI should achieve a ballistic lead firing solution");
        assert!(final_ai.seq >= 3, "got seq={}", final_ai.seq);
    }

    #[test]
    fn each_aircraft_loads_its_dedicated_trained_champion_profile() {
        let f4u = AiPolicyParams::for_plane("F4U-4 Corsair");
        let bf109 = AiPolicyParams::for_plane("Bf 109 G-6");
        let spit = AiPolicyParams::for_plane("Spitfire F Mk IXc");
        let p40 = AiPolicyParams::for_plane("P-40E Warhawk");
        let zero = AiPolicyParams::for_plane("A6M3 Zero");

        assert!(
            f4u.corner_ias > zero.corner_ias + 30.0,
            "Corsair BnZ corner speed should far exceed Zero"
        );
        assert!(
            zero.sustained_aoa_frac > bf109.sustained_aoa_frac + 0.25,
            "Zero turnfighter should pull much higher sustained AoA than Bf 109 energy fighter"
        );
        assert!(
            p40.gun_fire_range > spit.gun_fire_range + 100.0,
            "P-40E should carry its evolved long-range .50 cal reach"
        );
    }
}
