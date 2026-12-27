//! Slay-the-Spire × WWII Air-Combat Roguelike Core Engine:
//!
//! * **Squadron Collection (`OwnedAircraft`)**: Collect nation-locked WWII fighters
//!   across BR 1.3–6.7 into your personal Squadron Hangar instead of overwriting
//!   your plane. Battle damage persists across sorties (NO post-combat free repair!).
//! * **WWII Europe Theater Map (`SectorMap`)**: Slay-the-Spire multi-path DAG over
//!   real European geography — choose starting bases in **Ireland**, **Corsica**,
//!   or **North Africa**, fighting through **uniform 10-POI routes** toward
//!   **Berlin (Final Boss)** against an early jet flight (BR 7.0–8.0).
//! * **Pre-combat briefing**: Choose an aircraft in the squadron list, inspect
//!   the opposing formation and select an entry on the approach chart. Higher
//!   entries trade speed and closing distance for altitude.
//! * **Nation-Locked Post-Combat Drops & Gold (`PostCombatReward`)**: Every combat
//!   awards random Gold + 3 same-nation aircraft choices (`±1.0 BR` after Skirmish,
//!   guaranteed `+2.0+ BR` slot after Mini-Boss).
//! * **Repair Hangar (`RepairHangar`)**: Pick one plane in your squadron to either
//!   **Repair to 100%** OR **Max out an entire Mod Tier (all 3 mods at once)**!
//! * **Black Market (`BlackMarket`)**: Three aircraft and three perks per visit,
//!   plus paid tier upgrades and permanent aircraft removal.
//! * **Death Replay (`DeathReplay`)**: 2s Killer Cam -> looping God's-Eye 10s
//!   slow-mo replay with instant next-run interrupt!

use bevy::prelude::*;
use openthunder::planes::{self, PlaneRarity};

use crate::aircraft::{Aircraft, AircraftSpec};
use crate::damage::{AircraftPart, DamageModel};
use crate::pilot::CrewSkills;
use crate::rewards::Award;

/// Uniform route depth: Layer 0 (3 starting theaters) -> Layers 1..=9 -> Layer 10 (Berlin Big Boss).
pub const MAP_COLUMNS: usize = 11;
#[derive(Clone, Debug)]
pub struct GoldEntry {
    pub reason: [&'static str; 2],
    pub change: i64,
    pub balance: u32,
}

pub const HANGAR_CAPACITY: usize = 6;
pub const MARKET_SLOTS: usize = 3;

/// 5 Rank I Starter Props (1 per playable nation) selectable in the Hangar Ready Room.
pub const STARTER_PLANES: [&str; 5] = [
    "P-36A Hawk",
    "He 112 B-0",
    "Ki-27 otsu",
    "Hurricane Mk I/L",
    "I-153 M-62",
];

/// Look up War Thunder Air RB Battle Rating for any aircraft name.
pub fn plane_br(name: &str) -> f32 {
    planes::find(name).map_or(2.7, |p| p.battle_rating)
}

/// Look up Nation (`USA`, `Germany`, `Great Britain`, `USSR`, `Japan`) for any aircraft name.
pub fn plane_nation(name: &str) -> &'static str {
    planes::find(name).map_or("USA", |p| p.nation)
}

/// Look up Rarity / Era tier (`Common I` .. `Legendary IV`) for any aircraft name.
pub fn plane_rarity(name: &str) -> PlaneRarity {
    planes::find(name).map_or(PlaneRarity::Common, |p| p.rarity)
}

/// Visible POI category on the WWII Europe Route Map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoomTier {
    /// 小怪 · 常规敌机编队
    Skirmish,
    /// 随机事件 · 未知有利/风险/负面奇遇
    Event,
    /// 小Boss · 战区王牌中队（击破解锁科技树下一级并直通本线下一架）
    MiniBoss,
    /// 维修机库 · 选一架飞机修满 100% 或整级升满改装件
    RepairHangar,
    /// 黑市商店 · 购机、奖励、整级改装和付费拆解
    BlackMarket,
    /// 大Boss · 德国柏林终局决战
    BigBoss,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Objective {
    Intercept,
    Breakaway,
    Sweep,
}

impl Objective {
    pub const EXIT_DISTANCE: f32 = 1200.0;

    pub fn complete(self, kills: usize, total: usize, leader_down: bool, nearest: f32) -> bool {
        total > 0 && (kills == total || match self {
            Self::Intercept => leader_down,
            Self::Breakaway => kills > 0 && nearest >= Self::EXIT_DISTANCE,
            Self::Sweep => false,
        })
    }

    pub fn label(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (Self::Intercept, true) => "截击长机",
            (Self::Breakaway, true) => "突围脱离",
            (Self::Sweep, true) => "夺取制空权",
            (Self::Intercept, false) => "Intercept",
            (Self::Breakaway, false) => "Break away",
            (Self::Sweep, false) => "Air superiority",
        }
    }

    pub fn orders(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (Self::Intercept, true) => "击落标记的长机即可返航",
            (Self::Breakaway, true) => "击落一架后与其余敌机拉开 1.2 km，或全歼",
            (Self::Sweep, true) => "击落所有敌机",
            (Self::Intercept, false) => "Destroy the marked leader",
            (Self::Breakaway, false) => "Score one kill and open 1.2 km, or clear the sky",
            (Self::Sweep, false) => "Eliminate all enemy aircraft",
        }
    }
}

impl RoomTier {
    pub fn label(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (RoomTier::Skirmish, true) => "巡逻编队",
            (RoomTier::Skirmish, false) => "SKIRMISH",
            (RoomTier::Event, true) => "随机事件 · 未知空域",
            (RoomTier::Event, false) => "MYSTERY EVENT",
            (RoomTier::MiniBoss, true) => "王牌截击",
            (RoomTier::MiniBoss, false) => "MINI-BOSS",
            (RoomTier::RepairHangar, true) => "维修机库 · 整备升级",
            (RoomTier::RepairHangar, false) => "REPAIR HANGAR",
            (RoomTier::BlackMarket, true) => "黑市商店 · 军火交易",
            (RoomTier::BlackMarket, false) => "BLACK MARKET",
            (RoomTier::BigBoss, true) => "柏林决战",
            (RoomTier::BigBoss, false) => "BERLIN FINAL BOSS",
        }
    }

    pub fn short_badge(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (RoomTier::Skirmish, true) => "空战",
            (RoomTier::Skirmish, false) => "MOB",
            (RoomTier::Event, true) => "事件",
            (RoomTier::Event, false) => "EVT",
            (RoomTier::MiniBoss, true) => "王牌",
            (RoomTier::MiniBoss, false) => "ACE",
            (RoomTier::RepairHangar, true) => "机库",
            (RoomTier::RepairHangar, false) => "FIX",
            (RoomTier::BlackMarket, true) => "黑市",
            (RoomTier::BlackMarket, false) => "SHOP",
            (RoomTier::BigBoss, true) => "柏林",
            (RoomTier::BigBoss, false) => "BERLIN",
        }
    }

    pub fn briefing_intel(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (RoomTier::Skirmish, true) => {
                "敌情  常规巡逻或拦截编队\n在出击简报的地图上点选进场方案，比较双方高度和接敌距离。\n战利品  随机金币和同线下一架或平行线同级战机（不可跨级，战后不自动维修）"
            }
            (RoomTier::Skirmish, false) => {
                "Standard hostile flight\nChoose an aircraft and mark your approach on the briefing chart.\nEarn gold and the next aircraft in line or a parallel aircraft of the same rank."
            }
            (RoomTier::Event, true) => {
                "雷达特征: 未知无线电/气象异常信号\n事件性质: ??? (可能为有利奇遇、军费空投、风雪风暴或敌军伏击)\n提示: 进入后可根据中队耐久与金币灵活抉择！"
            }
            (RoomTier::Event, false) => {
                "Radar: Unknown radio / weather anomaly\nOutcome: ??? (Windfall, gold cache, hazard, or ambush)"
            }
            (RoomTier::MiniBoss, true) => {
                "雷达特征: 战区王牌高能编队（高危）\n击破后直接解锁科技树下一级（I→II→III），并【直接获得当前出击战机连线上的下一架战机，不抽奖！】"
            }
            (RoomTier::MiniBoss, false) => {
                "Radar: High-energy Ace Squadron\nSpoils: Unlocks next Tech Tree Rank & directly grants next plane on your active line!"
            }
            (RoomTier::RepairHangar, true) => {
                "前线维修机库，免费整备一次\n选择全面修复或升级飞机，再进入机库选定一架战机。"
            }
            (RoomTier::RepairHangar, false) => {
                "Forward repair hangar (1 free service)\nChoose full repair or a tier upgrade, then select an aircraft."
            }
            (RoomTier::BlackMarket, true) => {
                "随机上架 3 架本国战机和 3 项奖励\n可付费整级改装或拆解战机，腾出机库位置"
            }
            (RoomTier::BlackMarket, false) => {
                "Three aircraft and three perks per visit\nSpend gold to upgrade or dismantle an aircraft."
            }
            (RoomTier::BigBoss, true) => {
                "柏林决战 · 早期喷气机编队（BR 7.0–8.0）\n击落旗舰和两架护航机，夺取柏林制空权。"
            }
            (RoomTier::BigBoss, false) => {
                "Berlin finale - Early jets (BR 7.0-8.0)\nDestroy the flagship and both escorts to secure Berlin."
            }
        }
    }
}

/// Visual livery accent for distinguishing regular bandits vs Mini-Boss / Big Boss.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EnemyRank {
    #[default]
    Regular,
    MiniBoss,
    BigBoss,
}

/// One aircraft owned inside the player's Squadron Hangar collection.
#[derive(Clone, Debug)]
pub struct OwnedAircraft {
    pub uid: u64,
    pub plane_name: String,
    /// Full War Thunder modification tier unlocked (`0` = Stock, `1..=4` = Tier I..IV full!).
    pub mod_tier: u8,
    pub loadout: crate::rewards::Loadout,
    /// Individual installed `WtMod`s (upgrading a full tier installs all 3 mods of that tier).
    pub installed_mods: Vec<WtMod>,
    /// Persistent per-section normalized integrity `[0.0..=1.0]` (`None` = pristine 100%).
    /// Shares the exact same `DamageModel` / `spec.max_health` HP model as AI aircraft!
    pub part_integrity: Option<[f32; AircraftPart::ALL.len()]>,
    pub sorties: u32,
    pub kills: u32,
}

impl OwnedAircraft {
    pub fn new(uid: u64, plane_name: String) -> Self {
        Self {
            uid,
            plane_name,
            mod_tier: 0,
            loadout: Default::default(),
            installed_mods: Vec::new(),
            part_integrity: None,
            sorties: 0,
            kills: 0,
        }
    }

    pub fn br(&self) -> f32 {
        plane_br(&self.plane_name)
    }

    pub fn tech_rank(&self) -> u8 {
        planes::tech_rank(&self.plane_name)
    }

    #[allow(dead_code)]
    pub fn rarity(&self) -> PlaneRarity {
        plane_rarity(&self.plane_name)
    }

    pub fn is_spaded(&self) -> bool {
        self.mod_tier >= 4 || self.installed_mods.len() >= 10
    }

    pub fn has_mod(&self, m: WtMod) -> bool {
        self.installed_mods.contains(&m)
    }

    pub fn can_upgrade_tier(&self) -> bool {
        self.mod_tier < 4
    }

    /// Upgrade an ENTIRE War Thunder modification tier at once (installs all 3 mods of that tier!).
    pub fn upgrade_full_tier(&mut self) -> Option<u8> {
        if self.mod_tier >= 4 {
            return None;
        }
        self.mod_tier += 1;
        for m in WtMod::tier_mods(self.mod_tier) {
            if !self.installed_mods.contains(&m) {
                self.installed_mods.push(m);
            }
        }
        Some(self.mod_tier)
    }

    /// Fully restore all 6 parts (airframe + engine + pilot) to 100% HP.
    pub fn repair_full(&mut self) {
        self.part_integrity = None;
    }

    pub fn is_damaged(&self, _buffs: &CampaignBuffs) -> bool {
        self.part_integrity.is_some_and(|parts| parts.iter().any(|&hp| hp < 1.0))
    }

    /// Unified HP multiplier: base `1.00` — IDENTICAL to AI aircraft's `spec.max_health`!
    /// Earned structural mods & campaign events add modest, realistic durability gains.
    pub fn max_hp_multiplier(&self, buffs: &CampaignBuffs) -> f32 {
        let mut m = 1.00 * buffs.hp_mult;
        if self.has_mod(WtMod::FuselageRepair) { m *= 1.08; }
        if self.has_mod(WtMod::Cover) { m *= 1.08; }
        if self.has_mod(WtMod::Airframe) { m *= 1.12; }
        if self.is_spaded() { m *= 1.06; }
        m
    }

    pub fn hull_percent(&self, _buffs: &CampaignBuffs) -> i32 {
        match self.part_integrity {
            None => 100,
            Some(arr) => {
                let sum: f32 = AircraftPart::AIRFRAME.iter().map(|p| arr[p.index()]).sum();
                ((sum / (AircraftPart::AIRFRAME.len() as f32)) * 100.0)
                    .clamp(0.0, 100.0)
                    .round() as i32
            }
        }
    }

    pub fn pilot_percent(&self, _buffs: &CampaignBuffs) -> i32 {
        match self.part_integrity {
            None => 100,
            Some(arr) => (arr[AircraftPart::Pilot.index()] * 100.0)
                .clamp(0.0, 100.0)
                .round() as i32,
        }
    }

    pub fn tier_label(&self, cjk: bool) -> &'static str {
        match (self.mod_tier, cjk) {
            (0, true) => "原装 (0/4级)",
            (1, true) => "I级全满 (1/4级)",
            (2, true) => "II级全满 (2/4级)",
            (3, true) => "III级全满 (3/4级)",
            (_, true) => "★完全体 (4/4级)",
            (0, false) => "Stock (0/4)",
            (1, false) => "Tier I (1/4)",
            (2, false) => "Tier II (2/4)",
            (3, false) => "Tier III (3/4)",
            (_, false) => "* SPADED (4/4)",
        }
    }

    /// Apply this aircraft's installed WT mods + squadron campaign buffs to a fresh `AircraftSpec`.
    pub fn apply_upgrades_to_spec(&self, buffs: &CampaignBuffs, spec: &mut AircraftSpec) {
        let mut p = 0.96 * buffs.power_mult * buffs.next_room_power_mult;
        if self.has_mod(WtMod::Compressor) { p *= 1.08; }
        if self.has_mod(WtMod::Engine) { p *= 1.11; }
        if self.has_mod(WtMod::EngineInjection) { p *= 1.09; }
        if self.is_spaded() { p *= 1.06; }

        let mut cd_m = 1.03 * buffs.drag_mult;
        if self.has_mod(WtMod::FuselageRepair) { cd_m *= 0.95; }
        if self.has_mod(WtMod::Cover) { cd_m *= 0.92; }
        if self.is_spaded() { cd_m *= 0.96; }

        let mut roll_m = 0.97 * buffs.roll_mult;
        if self.has_mod(WtMod::WingsRepair) { roll_m *= 1.10; }
        if self.has_mod(WtMod::Airframe) { roll_m *= 1.08; }
        if self.is_spaded() { roll_m *= 1.06; }

        let mut dmg_m = 1.00 * buffs.damage_mult;
        if self.has_mod(WtMod::OffensiveBelts) { dmg_m *= 1.18; }
        if self.has_mod(WtMod::AceArmament) { dmg_m *= 1.22; }
        if self.is_spaded() { dmg_m *= 1.08; }

        let mut spd_m = 1.00 * buffs.spread_mult;
        if self.has_mod(WtMod::NewGuns) { spd_m *= 0.65; }
        if self.has_mod(WtMod::AceArmament) { spd_m *= 0.75; }

        let ammo_m = (if self.has_mod(WtMod::AceArmament) { 2.15 } else { 1.75 })
            * buffs.ammo_mult
            * buffs.next_room_ammo_mult;

        spec.max_power *= p;
        spec.static_thrust *= p;
        if self.has_mod(WtMod::EngineInjection) {
            spec.wep_multiplier *= 1.14;
        }
        spec.cd0 *= cd_m;
        if self.has_mod(WtMod::WingsRepair) {
            spec.oswald = (spec.oswald * 1.06).min(0.98);
        }
        spec.roll_rate *= roll_m;
        spec.max_health *= self.max_hp_multiplier(buffs);
        if self.has_mod(WtMod::Compressor) {
            spec.critical_altitude += 700.0;
        }

        let raw_dps: f32 = spec
            .guns
            .iter()
            .map(|g| g.muzzles.len() as f32 * g.rounds_per_second * g.damage)
            .sum();
        let starter_floor_boost = if raw_dps > 1.0 && raw_dps < 165.0 {
            (165.0 / raw_dps).clamp(1.0, 1.95)
        } else {
            1.0
        };
        let eff_dmg = dmg_m * starter_floor_boost;
        for gun in &mut spec.guns {
            gun.damage *= eff_dmg;
            gun.spread *= spd_m;
            gun.ammo = ((gun.ammo as f32) * ammo_m).round() as u32;
        }
        self.loadout.apply(spec);
    }

    pub fn apply_carryover(&self, buffs: &CampaignBuffs, ac: &mut Aircraft, dmg: &mut DamageModel) {
        let mut cool = buffs.cooling_mult;
        if self.has_mod(WtMod::Radiator) { cool *= 1.28; }
        if self.has_mod(WtMod::NewGuns) { cool *= 1.28; }
        ac.gun_cooling_mult = cool;

        let mut p_dmg_m = buffs.pilot_damage_mult;
        if self.has_mod(WtMod::GSuit) { p_dmg_m *= 0.72; }
        dmg.pilot_damage_mult = p_dmg_m.clamp(0.35, 1.0);

        if let Some(fracs) = self.part_integrity {
            for (i, part) in AircraftPart::ALL.iter().enumerate() {
                let max_h = dmg.part(*part).max_health;
                let floor = if *part == AircraftPart::Pilot { 0.25 } else { 0.14 };
                dmg.parts[part.index()].health = (fracs[i].clamp(floor, 1.0)) * max_h;
            }
        }
    }

    pub fn apply_to_crew(&self, buffs: &CampaignBuffs, crew: &mut CrewSkills) {
        let base_g = if self.has_mod(WtMod::GSuit) { 8.3 } else { 6.2 };
        crew.g_tolerance = base_g + buffs.g_tol_bonus;
        crew.negative_g_tolerance = if self.has_mod(WtMod::GSuit) { -3.8 } else { -3.0 };
        crew.stamina_drain = if self.has_mod(WtMod::GSuit) { 0.0075 } else { 0.012 };
    }
}

/// One enemy aircraft spawned inside an encounter.
#[derive(Clone, Debug)]
pub struct EncounterEnemy {
    pub plane_name: &'static str,
    pub callsign_zh: String,
    pub callsign_ascii: String,
    pub rank: EnemyRank,
    pub alt_offset_m: f32,
    pub stagger_m: f32,
    pub lateral_m: f32,
    pub hp_mult: f32,
    pub power_mult: f32,
    pub roll_mult: f32,
    pub gun_damage_mult: f32,
    pub ai_skill: f32,
}

impl EncounterEnemy {
    pub fn ai_params(&self, plane_name: &str) -> crate::ai::AiPolicyParams {
        let mut p = crate::ai::AiPolicyParams::for_plane(plane_name);
        let s = self.ai_skill.clamp(0.0, 1.0);
        if (1.0 - s).abs() < 1e-5 {
            return p;
        }
        p.accel_lead_gain *= 0.14 + 0.86 * s;
        p.lead_track_ff *= 0.14 + 0.86 * s;
        p.gun_fire_range *= 0.50 + 0.50 * s;
        p.gun_fire_err_deg *= 0.72 + 0.28 * s;
        p.sustained_aoa_frac *= 0.48 + 0.52 * s;
        p.high_yoyo_off_nose_deg += (1.0 - s) * 46.0;
        p.low_yoyo_off_nose_deg += (1.0 - s) * 42.0;
        p.def_threat_range *= 0.28 + 0.72 * s;
        p.def_threat_cone_deg *= 0.45 + 0.55 * s;
        p.overshoot_trap_range *= 0.30 + 0.70 * s;
        p.bnz_energy_adv += (1.0 - s) * 340.0;
        p.plan_lead_secs = (p.plan_lead_secs + (1.0 - s) * 0.70).min(1.80);
        p
    }

    /// Stock weapon dispersion (1.00x unmodified AircraftSpec gun spread).
    pub fn gun_spread_mult(&self) -> f32 {
        1.0
    }

    /// Stock weapon lethality (1.00x unmodified AircraftSpec gun damage, no DPS cap).
    pub fn effective_gun_damage_mult(&self, _spec: &AircraftSpec) -> f32 {
        self.gun_damage_mult
    }
}

/// Encounter rolled upon entering a combat node and shown on the briefing chart.
#[derive(Clone, Debug)]
pub struct ActiveEncounter {
    pub variant_id: u32,
    pub tier: RoomTier,
    pub title_zh: String,
    pub title_ascii: String,
    pub subtitle_zh: String,
    pub subtitle_ascii: String,
    pub enemies: Vec<EncounterEnemy>,
    #[allow(dead_code)]
    pub bonus_dmg_on_win: f32,
    pub bonus_gold_on_win: u32,
}

// ============================================================================
// Pre-combat briefing, opposing airfields and forward climb ellipsoid
// ============================================================================

/// Maximum forward-facing side-climb azimuth (degrees): only the forward sector
/// `[-50°, +50°]` toward the enemy airfield is computed (nobody flies away from combat!).
pub const BRIEFING_MAX_AZIMUTH_DEG: f32 = 50.0;

/// Simultaneous climb-out horizon scale (seconds) & vertical climb integration window (seconds)
/// from opposing virtual airfields before merge.
const BRIEFING_HORIZ_SECS: f32 = 24.0;
const BRIEFING_CLIMB_SECS: f32 = 82.0;
const AIRFIELD_CLIMB_BASE_ALT_M: f32 = 820.0;

/// ISA air density & static pressure (matches `flight.rs::isa_atmosphere`).
#[inline]
fn briefing_isa(alt_m: f32) -> (f32, f32) {
    let h = alt_m.clamp(0.0, 11_000.0);
    let t_ratio = 1.0 - 2.25577e-5 * h;
    let rho = 1.225 * t_ratio.powf(4.2561);
    let p = 101_325.0 * t_ratio.powf(5.2561);
    (rho, p)
}

/// Supercharged WEP power factor at `(alt_m, tas)` (matches `flight.rs::engine_power_factor_at`).
#[inline]
fn briefing_engine_factor(alt_m: f32, tas: f32, spec: &AircraftSpec) -> f32 {
    let (rho, pressure) = briefing_isa(alt_m);
    let (rho_crit_mil, _) = briefing_isa(spec.critical_altitude);
    let q = 0.5 * rho * tas * tas;
    let rho_intake = rho * (1.0 + spec.ram_air_factor * q / pressure.max(1.0));
    let rho_crit = rho_crit_mil * if spec.has_wep { spec.wep_manifold_ratio } else { 1.0 };
    if rho_intake >= rho_crit {
        1.0
    } else {
        let fric = spec.engine_friction.clamp(0.0, 0.5);
        (((rho_intake / rho_crit) - fric) / (1.0 - fric)).clamp(0.0, 1.0)
    }
}

/// Compute real aerodynamic average climb rate (`vy_avg_mps`), max level dash speed
/// (`v_dash_mps`), and steep-climb airspeed (`v_high_mps`) by integrating War Thunder
/// supercharged WEP thrust minus drag directly from `AircraftSpec`!
pub fn aircraft_climb_and_dash(spec: &AircraftSpec) -> (f32, f32, f32) {
    let area = spec.wing_area.max(8.0);
    let span = spec.wing_span.max(6.0);
    let ar = (span * span) / area;
    let oswald = spec.oswald.clamp(0.65, 0.98);
    let mass = spec.mass.max(1000.0);
    let weight = mass * 9.81;
    let wep_mult = if spec.has_wep { spec.wep_multiplier } else { 1.0 };

    // Helper: Specific Excess Power climb rate `Vy = (T - D) * v / W` at `(alt, v)`.
    let sep_vy = |alt: f32, v: f32| -> f32 {
        let (rho, _) = briefing_isa(alt);
        let thrust = if spec.is_jet {
            spec.static_thrust * (rho / 1.225).powf(0.70) * wep_mult
        } else {
            let pf = briefing_engine_factor(alt, v, spec);
            let p_shaft = spec.max_power * wep_mult * pf;
            (spec.prop_efficiency * p_shaft / v.max(30.0)).min(spec.static_thrust)
        };
        let q = 0.5 * rho * v * v;
        let cl = (weight / (q * area)).min(spec.cl_max);
        let cd_i = (cl * cl) / (std::f32::consts::PI * ar * oswald);
        let drag = q * area * (spec.cd0 + cd_i);
        (thrust - drag) * v / weight
    };

    // 1. Solve true WEP level dash speed at airfield altitude (T == D via binary search).
    let mut lo = 65.0_f32;
    let mut hi = if spec.is_jet { 400.0 } else { 235.0 };
    for _ in 0..12 {
        let mid = 0.5 * (lo + hi);
        if sep_vy(AIRFIELD_CLIMB_BASE_ALT_M + 200.0, mid) >= 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let v_dash = (0.5 * (lo + hi)).clamp(94.0, if spec.is_jet { 360.0 } else { 210.0 });

    // 2. Integrate real optimal-speed climb from airfield altitude over `BRIEFING_CLIMB_SECS`!
    //    Captures supercharger critical altitude, ram-air intake boost, and drag polar.
    let steps = 8usize;
    let dt = BRIEFING_CLIMB_SECS / (steps as f32);
    let mut alt = AIRFIELD_CLIMB_BASE_ALT_M;
    let mut best_climb_v = (v_dash * 0.58).clamp(58.0, 108.0);
    for _ in 0..steps {
        let mut step_best_vy = 4.0_f32;
        for k in 0..=6 {
            let frac = 0.44 + (k as f32) * 0.055; // 44% .. 77% of dash speed
            let v_try = (v_dash * frac).clamp(52.0, 128.0);
            let vy = sep_vy(alt, v_try);
            if vy > step_best_vy {
                step_best_vy = vy;
                best_climb_v = v_try;
            }
        }
        alt += step_best_vy.clamp(4.0, 36.0) * dt;
    }
    let vy_avg = ((alt - AIRFIELD_CLIMB_BASE_ALT_M) / BRIEFING_CLIMB_SECS).clamp(8.5, 34.0);
    let v_high = best_climb_v.clamp(62.0, v_dash * 0.80);
    (vy_avg, v_dash, v_high)
}

/// Predict how steeply an enemy aircraft climbs from its virtual airfield based on
/// its actual trained **Champion AI genome** (`AiPolicyParams::for_plane`) + rank/skill!
pub fn champion_ai_climb_preference(
    plane_name: &str,
    rank: EnemyRank,
    ai_skill: f32,
) -> (f32, &'static str, &'static str) {
    let p = crate::ai::AiPolicyParams::for_plane(plane_name);
    // Low sustained_aoa_frac + high zoom_exit_ias + positive merge_vertical_bias => BnZ/Energy climber!
    let energy_bias = ((p.zoom_exit_ias - 95.0) / 70.0).clamp(0.0, 1.0) * 0.45
        + ((0.92 - p.sustained_aoa_frac) / 0.35).clamp(0.0, 1.0) * 0.35
        + ((p.merge_vertical_bias + 0.05) / 0.35).clamp(0.0, 1.0) * 0.20;
    let rank_bonus = match rank {
        EnemyRank::Regular => 0.0,
        EnemyRank::MiniBoss => 0.08,
        EnemyRank::BigBoss => 0.12,
    };
    let skill_adj = (ai_skill - 0.45) * 0.14;
    let climb_frac = (0.24 + energy_bias * 0.54 + rank_bonus + skill_adj).clamp(0.22, 0.84);

    if climb_frac >= 0.62 {
        (climb_frac, "高空BZ抢能爬升", "High-Alt BnZ Climb")
    } else if climb_frac >= 0.44 {
        (climb_frac, "均衡能量截击爬升", "Balanced Energy Climb")
    } else {
        (climb_frac, "中低空快攻近战", "Low-Alt Fast Knife-Fight")
    }
}

/// Player-configurable tactical climb & side-climb parameters chosen during `RunPhase::Briefing`.
#[derive(Clone, Copy, Debug)]
pub struct BriefingPlan {
    /// Climb steepness along the forward ellipsoid (`0.0` deck dash .. `1.0` maximum climb).
    pub alt_frac: f32,
    /// Forward side-climb heading offset (`-50°` port side-climb .. `0°` straight .. `+50°` starboard).
    pub azimuth_deg: f32,
    /// Base airfield climb-out altitude (m).
    pub base_alt_m: f32,
    /// Encounter battlefield world heading (radians, from Friendly Airfield -> Enemy Airfield).
    pub arena_yaw_rad: f32,
}

impl Default for BriefingPlan {
    fn default() -> Self {
        Self {
            alt_frac: 0.50,
            azimuth_deg: 0.0,
            base_alt_m: AIRFIELD_CLIMB_BASE_ALT_M,
            arena_yaw_rad: 0.0,
        }
    }
}

/// Predicted intercept state for one enemy taking off simultaneously from the opposing airfield.
#[derive(Clone, Debug)]
pub struct BriefingEnemyEstimate {
    pub pos: Vec3,
    pub rot: Quat,
    pub speed_mps: f32,
    pub vy_max_mps: f32,
    #[allow(dead_code)]
    pub climb_frac: f32,
    pub specific_energy_m: f32,
    pub ai_intent_zh: &'static str,
    pub ai_intent_ascii: &'static str,
}

/// Climb and energy predictions shared by the briefing chart and combat.
#[derive(Clone, Debug)]
pub struct BriefingEnvelope {
    /// Friendly virtual airfield position (center of the player's forward climb ellipsoid!).
    pub friendly_airfield: Vec3,
    /// Opposing enemy virtual airfield position.
    pub enemy_airfield: Vec3,
    /// Horizontal semi-axis of player's forward climb ellipsoid (m), driven by dash speed.
    pub player_r_horiz: f32,
    /// Vertical semi-axis of player's forward climb ellipsoid (m), driven by real climb rate Vy!
    pub player_r_vert: f32,
    /// Player's estimated peak climb rate (m/s).
    pub player_vy_max_mps: f32,
    /// Chosen player spawn position on the forward ellipsoid sector.
    pub player_pos: Vec3,
    /// Chosen player initial orientation facing the enemy lead formation.
    pub player_rot: Quat,
    /// Energy-coupled entry airspeed (m/s): steeper climb -> slower speed & shorter forward advance!
    pub entry_speed_mps: f32,
    /// 3D standoff distance from player spawn to enemy lead intercept point (m).
    pub standoff_dist_m: f32,
    /// Player specific energy `E_s = h + v^2 / (2g)` (m).
    #[allow(dead_code)]
    pub specific_energy_m: f32,
    /// Altitude / speed / total specific-energy advantage vs enemy lead (`player - enemy_lead`).
    pub alt_advantage_m: f32,
    pub speed_advantage_mps: f32,
    pub energy_advantage_m: f32,
    /// Battlefield forward (Friendly -> Enemy) and starboard unit axes.
    pub base_fwd: Vec3,
    pub base_right: Vec3,
    /// Predicted simultaneous-takeoff intercept state for EVERY enemy in the encounter!
    pub enemies: Vec<BriefingEnemyEstimate>,
}

impl BriefingPlan {
    /// Evaluate simultaneous face-to-face takeoff from opposing virtual airfields:
    /// - Friendly Virtual Airfield sits at the center of the player's **forward climb ellipsoid**
    ///   (`azimuth ∈ [-50°, +50°]`, `elevation ∈ [0°, 68°]`), sized by the selected aircraft's
    ///   real climb rate & dash speed!
    /// - Enemy Virtual Airfield launches every enemy simultaneously along their own climb
    ///   profile predicted from each enemy's `AircraftSpec` + trained **Champion AI** preferences!
    pub fn evaluate_encounter<F>(
        &self,
        player_spec: &AircraftSpec,
        alt_bonus_m: f32,
        encounter_enemies: &[EncounterEnemy],
        mut lookup_spec: F,
    ) -> BriefingEnvelope
    where
        F: FnMut(&str) -> Option<AircraftSpec>,
    {
        let base_fwd = Vec3::new(self.arena_yaw_rad.sin(), 0.0, -self.arena_yaw_rad.cos())
            .normalize_or_zero();
        let base_right = base_fwd.cross(Vec3::Y).normalize_or_zero();

        // 1. Player aircraft real climb & dash semi-axes centered at Friendly Virtual Airfield
        let (p_vy, p_dash, p_high_spd) = aircraft_climb_and_dash(player_spec);
        let player_r_horiz = p_dash * BRIEFING_HORIZ_SECS;
        let player_r_vert = (p_vy * BRIEFING_CLIMB_SECS + alt_bonus_m).clamp(650.0, 3200.0);

        // 2. Lead enemy real climb & dash performance to position the opposing Enemy Virtual Airfield
        let mut enemy_perf: Vec<(f32, f32, f32, f32, &'static str, &'static str)> =
            Vec::with_capacity(encounter_enemies.len());
        for slot in encounter_enemies {
            let mut espec = lookup_spec(slot.plane_name).unwrap_or_else(|| player_spec.clone());
            espec.max_power *= slot.power_mult;
            espec.static_thrust *= slot.power_mult;
            let (e_vy, e_dash, e_high) = aircraft_climb_and_dash(&espec);
            let (c_frac, zh, en) = champion_ai_climb_preference(slot.plane_name, slot.rank, slot.ai_skill);
            enemy_perf.push((e_vy, e_dash, e_high, c_frac, zh, en));
        }

        let lead_e_dash = enemy_perf.first().map_or(p_dash, |x| x.1);
        let enemy_r_horiz_lead = lead_e_dash * BRIEFING_HORIZ_SECS;

        // Pin Friendly & Enemy Virtual Airfields symmetrically for this encounter (independent of
        // which plane the player picks in the top bar!) so switching to a faster/higher-climbing
        // aircraft visibly stretches the forward climb ellipsoid farther toward the enemy!
        let half_theater = (enemy_r_horiz_lead * 1.05 + 1100.0).max(4200.0);
        let friendly_airfield = -base_fwd * half_theater + Vec3::Y * self.base_alt_m;
        let enemy_airfield = base_fwd * half_theater + Vec3::Y * self.base_alt_m;

        // 3. Player point on the FORWARD SECTOR of the ellipsoid centered at Friendly Virtual Airfield!
        //    Low alt_frac -> cos(elev) ≈ 1.0 (reaches closest to enemy, max speed, low alt)
        //    High alt_frac -> sin(elev) high (max altitude gain, slower speed, farther back!)
        let af = self.alt_frac.clamp(0.0, 1.0);
        let elev = af * 68.0_f32.to_radians();
        let az = self
            .azimuth_deg
            .clamp(-BRIEFING_MAX_AZIMUTH_DEG, BRIEFING_MAX_AZIMUTH_DEG)
            .to_radians();
        let dir_horiz = (base_fwd * az.cos() + base_right * az.sin()).normalize_or_zero();
        let player_pos = friendly_airfield
            + dir_horiz * (player_r_horiz * elev.cos())
            + Vec3::Y * (player_r_vert * elev.sin());
        let entry_speed_mps = p_dash + (p_high_spd - p_dash) * af;
        let specific_energy_m = player_pos.y + (entry_speed_mps * entry_speed_mps) / (2.0 * 9.81);

        // 4. Every enemy climbs simultaneously from the opposing Enemy Virtual Airfield
        //    according to its flight performance + Champion AI climb preference + wave stagger!
        let mut enemies = Vec::with_capacity(encounter_enemies.len());
        for (idx, slot) in encounter_enemies.iter().enumerate() {
            let (e_vy, e_dash, e_high, c_frac, zh, en) = enemy_perf[idx];
            let e_r_horiz = e_dash * BRIEFING_HORIZ_SECS;
            let e_r_vert = (e_vy * BRIEFING_CLIMB_SECS + slot.alt_offset_m * 0.45).clamp(600.0, 2900.0);
            let e_elev = c_frac * 68.0_f32.to_radians();

            // Wave 2/3/4 launch staggered behind lead wave from Enemy Airfield!
            let wave_delay_m = slot.stagger_m * 0.85;
            let e_pos = enemy_airfield
                - base_fwd * (e_r_horiz * e_elev.cos() - wave_delay_m)
                + base_right * slot.lateral_m
                + Vec3::Y * (e_r_vert * e_elev.sin());
            let e_spd = (e_dash + (e_high - e_dash) * c_frac).clamp(72.0, 175.0);
            let e_es = e_pos.y + (e_spd * e_spd) / (2.0 * 9.81);
            let e_rot = Transform::from_translation(e_pos)
                .looking_at(player_pos + base_right * (35.0 * (idx as f32 + 1.0)), Vec3::Y)
                .rotation;
            enemies.push(BriefingEnemyEstimate {
                pos: e_pos,
                rot: e_rot,
                speed_mps: e_spd,
                vy_max_mps: e_vy,
                climb_frac: c_frac,
                specific_energy_m: e_es,
                ai_intent_zh: zh,
                ai_intent_ascii: en,
            });
        }

        let lead_enemy_pos = enemies
            .first()
            .map_or(base_fwd * 900.0 + Vec3::Y * (self.base_alt_m + 600.0), |e| e.pos);
        let lead_enemy_spd = enemies.first().map_or(p_dash * 0.9, |e| e.speed_mps);
        let lead_enemy_es = enemies.first().map_or(specific_energy_m, |e| e.specific_energy_m);

        let player_rot = Transform::from_translation(player_pos)
            .looking_at(lead_enemy_pos, Vec3::Y)
            .rotation;
        let standoff_dist_m = player_pos.distance(lead_enemy_pos);

        BriefingEnvelope {
            friendly_airfield,
            enemy_airfield,
            player_r_horiz,
            player_r_vert,
            player_vy_max_mps: p_vy,
            player_pos,
            player_rot,
            entry_speed_mps,
            standoff_dist_m,
            specific_energy_m,
            alt_advantage_m: player_pos.y - lead_enemy_pos.y,
            speed_advantage_mps: entry_speed_mps - lead_enemy_spd,
            energy_advantage_m: specific_energy_m - lead_enemy_es,
            base_fwd,
            base_right,
            enemies,
        }
    }
}

/// Where an aircraft drop came from along the Nation's 3-Rank Tech Tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropOrigin {
    /// Immediate next unowned aircraft on the SAME tech-tree research line.
    SameLineNext,
    /// Aircraft on a PARALLEL research line within the unlocked Tech Rank.
    ParallelLine,
}

#[derive(Clone, Debug)]
pub struct PlaneDropOffer {
    pub plane_name: &'static str,
    pub br: f32,
    #[allow(dead_code)]
    pub br_delta: f32,
    pub tech_rank: u8,
    pub line_idx: usize,
    pub origin: DropOrigin,
    #[allow(dead_code)]
    pub is_super_leap: bool,
}

/// Direct non-lottery tech-tree promotion awarded upon defeating a Mini-Boss!
#[derive(Clone, Debug)]
pub struct MiniBossDirectGrant {
    pub from_plane: String,
    pub granted_plane: &'static str,
    pub granted_rank: u8,
    pub line_name_zh: &'static str,
    pub line_name_ascii: &'static str,
    pub newly_unlocked_rank: Option<u8>,
    pub fallback_upgraded_tier: Option<u8>,
    pub salvage_gold: u32,
}

#[derive(Clone, Debug)]
pub struct ShopPlaneOffer {
    pub plane_name: &'static str,
    pub br: f32,
    pub price: u32,
    pub purchased: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ShopRewardOffer {
    pub perk: crate::rewards::Perk,
    pub price: u32,
    pub purchased: bool,
}

#[derive(Clone, Debug, Default)]
pub struct BlackMarketStock {
    pub plane_offers: Vec<ShopPlaneOffer>,
    pub reward_offers: Vec<ShopRewardOffer>,
}

// ============================================================================
// WWII Europe Slay-the-Spire Multi-Path Route Map (Req #4)
// ============================================================================

/// One Point of Interest (POI) on the WWII Europe Theater Map.
#[derive(Clone, Debug)]
pub struct MapNode {
    pub id: usize,
    /// Depth layer (`0` = Starting Base [Ireland/Corsica/North Africa], `1..=9` = Europe POIs, `10` = Berlin Boss).
    pub col: usize,
    /// Geographic normalized coordinates `(0.0..1.0)` on our WWII Europe map texture!
    pub map_x: f32,
    pub map_y: f32,
    #[allow(dead_code)]
    pub code: String,
    pub region_zh: String,
    pub region_ascii: String,
    pub tier: RoomTier,
    pub next: Vec<usize>,
    pub visited: bool,
    pub cleared: bool,
}

/// Procedural WWII Europe DAG spanning `MAP_COLUMNS = 11` uniform-depth layers.
/// Every route from Ireland, Corsica, or North Africa passes through the EXACT
/// same number of POIs (10 POIs + Berlin Boss = 11 stops)!
#[derive(Clone, Debug)]
pub struct SectorMap {
    pub nodes: Vec<MapNode>,
    pub columns: [Vec<usize>; MAP_COLUMNS],
}

/// Geographic waypoint templates along 3 roughly equal-width, gently curving
/// WWII European attack corridors sweeping monotonically northeast to Berlin:
/// Longitude, latitude in degrees, Chinese name and English name.
const FRONT_WAYPOINTS: [[(f32, f32, &str, &str); MAP_COLUMNS]; 3] = [
    // Front 0 (North): Brittany -> Normandy -> Picardy -> Belgium -> Ruhr -> Hanover -> Berlin
    [
        (-4.45, 47.70, "布列塔尼", "Brittany Base"),
        (-2.72, 48.08, "圣马洛湾", "St-Malo"),
        (-0.98, 48.50, "诺曼底", "Normandy"),
        (0.75, 48.98, "鲁昂空域", "Rouen"),
        (2.48, 49.54, "皮卡第", "Picardy"),
        (4.20, 50.18, "布鲁塞尔", "Brussels"),
        (5.92, 50.88, "阿登走廊", "Ardennes"),
        (7.62, 51.55, "鲁尔工业区", "Ruhr Valley"),
        (9.22, 52.04, "汉诺威", "Hanover"),
        (10.82, 52.36, "易北河前哨", "Elbe Strip"),
        (13.40, 52.52, "德国柏林", "BERLIN"),
    ],
    // Front 1 (Center): Biscay -> Bordeaux -> Massif Central -> Burgundy -> Alsace -> Stuttgart -> Berlin
    [
        (-3.30, 44.15, "比斯开湾", "Biscay Base"),
        (-1.62, 44.58, "波尔多", "Bordeaux"),
        (0.06, 45.06, "阿基坦", "Aquitaine"),
        (1.74, 45.60, "中央高原", "Massif Central"),
        (3.42, 46.20, "卢瓦尔河谷", "Loire Valley"),
        (5.10, 46.88, "勃艮第", "Burgundy"),
        (6.76, 47.64, "阿尔萨斯", "Alsace"),
        (8.40, 48.52, "黑森林", "Black Forest"),
        (9.92, 49.46, "斯图加特", "Stuttgart"),
        (11.42, 50.56, "莱比锡前哨", "Leipzig Strip"),
        (13.40, 52.52, "德国柏林", "BERLIN"),
    ],
    // Front 2 (South): Iberia -> Catalonia -> Provence -> Piedmont -> Lombardy -> Alps -> Bavaria -> Berlin
    [
        (-2.15, 40.60, "伊比利亚", "Iberia Base"),
        (-0.52, 41.08, "埃布罗河谷", "Ebro Valley"),
        (1.10, 41.60, "加泰罗尼亚", "Catalonia"),
        (2.72, 42.18, "狮湾空域", "Gulf of Lion"),
        (4.35, 42.82, "朗格多克", "Languedoc"),
        (5.98, 43.54, "普罗旺斯", "Provence"),
        (7.60, 44.36, "皮埃蒙特", "Piedmont"),
        (9.18, 45.38, "伦巴第", "Lombardy"),
        (10.65, 46.66, "阿尔卑斯", "Alps Pass"),
        (12.06, 48.42, "巴伐利亚", "Bavaria"),
        (13.40, 52.52, "德国柏林", "BERLIN"),
    ],
];

impl SectorMap {
    /// Slay-the-Spire style randomized Europe route generator:
    /// - Layer 0 has the 3 western launch corridors (`布列塔尼`, `比斯开湾`, `伊比利亚`).
    /// - Layers 1..=9 form 3 smooth, equal-width parallel arcs sweeping northeast
    ///   toward Berlin with planar (zero-crossing), adjacent-lane cross-links.
    /// - Layer 10 is **德国柏林** (`BigBoss`).
    /// - Every possible path has the **EXACT same length (11 nodes)**!
    pub fn generate(seed: u64) -> Self {
        let mut rng = Lcg::new(seed ^ 0xE040_BE21_1945_u64);
        let mut nodes = Vec::new();
        let mut columns: [Vec<usize>; MAP_COLUMNS] = Default::default();

        // 1. Create POIs for each uniform depth layer 0..=10
        for col in 0..MAP_COLUMNS {
            if col == MAP_COLUMNS - 1 {
                let (lon, lat, zh, en) = FRONT_WAYPOINTS[0][col];
                let uv = crate::europe_briefing::chart_uv(lon, lat);
                let id = nodes.len();
                nodes.push(MapNode {
                    id,
                    col,
                    map_x: uv.x,
                    map_y: uv.y,
                    code: "BERLIN".into(),
                    region_zh: zh.into(),
                    region_ascii: en.into(),
                    tier: RoomTier::BigBoss,
                    next: Vec::new(),
                    visited: false,
                    cleared: false,
                });
                columns[col].push(id);
                continue;
            }

            // Pick randomized tier assignments for the 3 fronts at this layer (STS pacing rules!)
            let tiers = assign_layer_tiers(col, &mut rng);

            for front in 0..3 {
                let (lon, lat, zh, en) = FRONT_WAYPOINTS[front][col];
                let uv = crate::europe_briefing::chart_uv(lon, lat);
                // Reserve the two former jitter draws so existing seeds keep their stops and forks.
                if col != 0 {
                    rng.next_f32();
                    rng.next_f32();
                }
                let id = nodes.len();
                let prefix = match front {
                    0 => "W",
                    1 => "M",
                    _ => "S",
                };
                nodes.push(MapNode {
                    id,
                    col,
                    map_x: uv.x,
                    map_y: uv.y,
                    code: format!("{prefix}{}", col + 1),
                    region_zh: zh.into(),
                    region_ascii: en.into(),
                    tier: tiers[front],
                    next: Vec::new(),
                    visited: false,
                    cleared: false,
                });
                columns[col].push(id);
            }
        }

        // 2. Wire Slay-the-Spire forward edges (`col -> col + 1`) as strictly planar,
        //    non-crossing adjacent-lane links between the 3 equal-width corridors.
        //    Each gap (0<->1) and (1<->2) emits at most ONE diagonal direction, so no two
        //    legs ever cross and no long cross-continent jump ever occurs.
        let mut prev_forked = [false; 3];
        for col in 0..(MAP_COLUMNS - 1) {
            let cur = &columns[col];
            let nxt = &columns[col + 1];

            if nxt.len() == 1 {
                let boss_id = nxt[0];
                for &src in cur {
                    nodes[src].next.push(boss_id);
                }
                continue;
            }

            // Primary geographic progression along each of the 3 equal-width corridors
            for f in 0..cur.len().min(nxt.len()) {
                nodes[cur[f]].next.push(nxt[f]);
            }

            let key_fork_col = matches!(col, 0 | 1 | 4 | 7);
            let mut forked_now = [false; 3];
            let mut used_src = [false; 3];

            for (a, b) in [(0usize, 1usize), (1usize, 2usize)] {
                let tier_a_src = nodes[cur[a]].tier;
                let tier_b_src = nodes[cur[b]].tier;
                let tier_a_dst = nodes[nxt[a]].tier;
                let tier_b_dst = nodes[nxt[b]].tier;

                let repeat_stop = |s: RoomTier, d: RoomTier| {
                    matches!(s, RoomTier::RepairHangar | RoomTier::BlackMarket) && s == d
                };
                let ok_ab = !repeat_stop(tier_a_src, tier_b_dst);
                let ok_ba = !repeat_stop(tier_b_src, tier_a_dst);
                let diff_tiers = tier_a_dst != tier_b_dst;

                let roll = rng.next_f32();
                let dir_roll = rng.next_f32();
                let want_bridge = if key_fork_col && diff_tiers {
                    true
                } else {
                    let starved = !prev_forked[a] || !prev_forked[b];
                    roll < if starved { 0.68 } else { 0.42 }
                };

                if !want_bridge || (!ok_ab && !ok_ba) {
                    continue;
                }

                // Prefer giving a distinct source lane a fork (avoid stacking both gaps onto
                // lane 1 when an outer lane can fork), and rotate forks across lanes each step.
                let pick_ab = if !ok_ba {
                    true
                } else if !ok_ab {
                    false
                } else if used_src[a] != used_src[b] {
                    !used_src[a]
                } else if prev_forked[a] != prev_forked[b] {
                    !prev_forked[a]
                } else {
                    dir_roll < 0.5
                };

                let (src_lane, dst_lane) = if pick_ab { (a, b) } else { (b, a) };
                let dst = nxt[dst_lane];
                if !nodes[cur[src_lane]].next.contains(&dst) {
                    nodes[cur[src_lane]].next.push(dst);
                    forked_now[src_lane] = true;
                    used_src[src_lane] = true;
                }
            }
            prev_forked = forked_now;

            // Enforce Slay-the-Spire rule: never connect two RepairHangars or two BlackMarkets back-to-back!
            for &src_id in cur {
                let src_tier = nodes[src_id].tier;
                if matches!(src_tier, RoomTier::RepairHangar | RoomTier::BlackMarket) {
                    let next_ids = nodes[src_id].next.clone();
                    for dst_id in next_ids {
                        if nodes[dst_id].tier == src_tier {
                            nodes[dst_id].tier = RoomTier::Skirmish;
                        }
                    }
                }
            }
        }

        Self { nodes, columns }
    }

    pub fn reachable_nodes(&self, current_node: Option<usize>) -> Vec<usize> {
        match current_node {
            None => self.columns[0].clone(),
            Some(id) => self
                .nodes
                .get(id)
                .map(|n| n.next.clone())
                .unwrap_or_default(),
        }
    }
}

/// Assign balanced Slay-the-Spire POI types per depth layer (`0..=9`).
fn assign_layer_tiers(col: usize, rng: &mut Lcg) -> [RoomTier; 3] {
    let mut arr = match col {
        // Layer 0: 3 Starting Bases (opening combat intercept)
        0 => [RoomTier::Skirmish, RoomTier::Skirmish, RoomTier::Skirmish],
        // Layer 1: Skirmish + Event mix
        1 => [RoomTier::Skirmish, RoomTier::Event, RoomTier::Skirmish],
        // Layer 2: First Repair Hangar option + Skirmish + Event
        2 => [RoomTier::Skirmish, RoomTier::RepairHangar, RoomTier::Event],
        // Layer 3: First Black Market + Skirmish + Event
        3 => [RoomTier::BlackMarket, RoomTier::Skirmish, RoomTier::Event],
        // Layer 4: Act I Mini-Bosses (guaranteed +2.0+ BR plane drop!)
        4 => [RoomTier::MiniBoss, RoomTier::MiniBoss, RoomTier::MiniBoss],
        // Layer 5: Post-MiniBoss Repair Hangar / Black Market / Event
        5 => [RoomTier::RepairHangar, RoomTier::Event, RoomTier::BlackMarket],
        // Layer 6: Mid-campaign Skirmish / Black Market / Repair Hangar
        6 => [RoomTier::Skirmish, RoomTier::BlackMarket, RoomTier::Skirmish],
        // Layer 7: Act II Elite Mini-Bosses (+2.0+ BR leap toward Superprops!)
        7 => [RoomTier::MiniBoss, RoomTier::MiniBoss, RoomTier::MiniBoss],
        // Layer 8: Pre-final Black Market + Event + Skirmish
        8 => [RoomTier::BlackMarket, RoomTier::Event, RoomTier::Skirmish],
        // Layer 9: Slay-the-Spire guaranteed Pre-Boss Repair Hangar right before Berlin!
        _ => [
            RoomTier::RepairHangar,
            RoomTier::RepairHangar,
            RoomTier::RepairHangar,
        ],
    };
    // Shuffle across the 3 geographic corridors on non-uniform layers!
    if !matches!(col, 0 | 4 | 7 | 9) {
        for i in (1..3).rev() {
            let j = rng.usize_below(i + 1);
            arr.swap(i, j);
        }
    }
    arr
}

// ============================================================================
// Random Events & Opening Positive Blessing System
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventTone {
    Positive,
    Mixed,
    Negative,
}

impl EventTone {
    pub fn badge(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (EventTone::Positive, true) => "★ 有利奇遇",
            (EventTone::Mixed, true) => "◆ 风险博弈",
            (EventTone::Negative, true) => "▲ 突发危机",
            (EventTone::Positive, false) => "* POSITIVE EVENT",
            (EventTone::Mixed, false) => "* RISK & REWARD",
            (EventTone::Negative, false) => "! HAZARD / AMBUSH",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecialCombatKind {
    ConvoyRaid,
    RadioAmbush,
    BomberRescue,
}

#[derive(Clone, Debug)]
pub struct SpecialCombatSpoils {
    #[allow(dead_code)]
    pub kind: SpecialCombatKind,
    pub reward_perk: Option<crate::rewards::Perk>,
    pub random_pod: bool,
    pub full_repair_squad: bool,
    pub jam_escort: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum EventEffect {
    /// Acquire a specific perk (optionally costing gold, active hull wear, or scrapping lowest-BR reserve plane).
    AcquirePerk {
        perk: crate::rewards::Perk,
        gold_cost: u32,
        hull_cost: f32,
        scrap_lowest_plane: bool,
    },
    /// Top up all depleted/partial pods and re-issue the last spent consumable pod for gold.
    RefillPods { gold_cost: u32 },
    /// Grant a random unowned pod (for gold or active hull risk; falls back to gold if all pods owned).
    GrantRandomPod { gold_cost: u32, hull_cost: f32, fallback_gold: u32 },
    /// Grant gold (optionally with hull damage on active or lowest-BR reserve aircraft, and optional healing).
    GrantGold { amount: u32, hull_cost: f32, target_reserve: bool, repair_frac: f32 },
    /// Pay gold (up to balance if `cap_to_balance`) to safely bypass a hazard with optional repair.
    PayGoldSafe { gold_cost: u32, cap_to_balance: bool, repair_frac: f32 },
    /// Repair active plane or entire squadron (optionally costing gold).
    RepairSquadron { frac: f32, whole_squadron: bool, gold_cost: u32 },
    /// Upgrade active aircraft +1 full WT mod tier (with optional hull wear or bonus full squadron repair).
    UpgradeActiveTier { hull_cost: f32, full_repair_squad: bool },
    /// Dismantle lowest-BR reserve aircraft to fully repair active aircraft AND upgrade +1 full WT tier!
    OrganTransplant,
    /// Install a featured unowned Airframe perk directly onto the lowest-BR aircraft in the squadron.
    SuperchargeLowestPlane { perk: crate::rewards::Perk },
    /// Open a same-nation tech-tree draft (optionally trading in lowest-BR reserve plane or paying gold).
    AircraftDraft { gold_cost: u32, trade_lowest_plane: bool, bonus_gold: u32 },
    /// Transparent 70/30 smuggler crate gamble: 70% get `perk`, 30% refund + 25% repair.
    MysteryCrate { perk: crate::rewards::Perk, gold_cost: u32, refund_gold: u32 },
    /// Suppress next ace escort by paying gold (and optional reserve scout wear).
    JamAceEscort { gold_cost: u32, reserve_wear: f32 },
    /// Spend owned Missile pod to scatter ambushers without combat -> full squadron repair + gold.
    MissileDeterrence { bonus_gold: u32 },
    /// Safe zero-cost bypass.
    LeaveQuietly,
    /// Launch a special high-stakes combat encounter with concrete asset spoils on victory.
    TriggerSpecialCombat {
        kind: SpecialCombatKind,
        bonus_gold: u32,
        reward_perk: Option<crate::rewards::Perk>,
        random_pod: bool,
        full_repair_squad: bool,
        jam_escort: bool,
    },
}

#[derive(Clone, Debug)]
pub struct EventChoice {
    pub title_zh: String,
    pub title_ascii: String,
    pub effect_zh: String,
    pub effect_ascii: String,
    pub flavor_zh: String,
    pub is_risky: bool,
    pub is_blue: bool,
    pub effect: EventEffect,
}

impl EventChoice {
    pub fn preview_perk(&self) -> Option<crate::rewards::Perk> {
        match self.effect {
            EventEffect::AcquirePerk { perk, .. }
            | EventEffect::SuperchargeLowestPlane { perk }
            | EventEffect::MysteryCrate { perk, .. } => Some(perk),
            EventEffect::TriggerSpecialCombat { reward_perk, .. } => reward_perk,
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ActiveEvent {
    pub event_id: u32,
    pub tone: EventTone,
    pub title_zh: String,
    pub title_ascii: String,
    pub narrative_zh: String,
    pub narrative_ascii: String,
    pub choices: Vec<EventChoice>,
}

/// Persistent squadron-wide buffs & temporary next-room modifiers from Opening & Random Events.
#[derive(Clone, Debug)]
pub struct CampaignBuffs {
    pub power_mult: f32,
    pub drag_mult: f32,
    pub roll_mult: f32,
    pub hp_mult: f32,
    pub damage_mult: f32,
    pub spread_mult: f32,
    pub cooling_mult: f32,
    pub ammo_mult: f32,
    pub pilot_damage_mult: f32,
    pub g_tol_bonus: f32,
    pub next_room_power_mult: f32,
    pub next_room_ammo_mult: f32,
    pub next_room_alt_bonus_m: f32,
    #[allow(dead_code)]
    pub badges: Vec<String>,
}

impl Default for CampaignBuffs {
    fn default() -> Self {
        Self {
            power_mult: 1.0,
            drag_mult: 1.0,
            roll_mult: 1.0,
            hp_mult: 1.0,
            damage_mult: 1.0,
            spread_mult: 1.0,
            cooling_mult: 1.0,
            ammo_mult: 1.0,
            pilot_damage_mult: 1.00,
            g_tol_bonus: 0.0,
            next_room_power_mult: 1.0,
            next_room_ammo_mult: 1.0,
            next_room_alt_bonus_m: 0.0,
            badges: Vec::new(),
        }
    }
}

impl CampaignBuffs {
    pub fn consume_one_room_modifiers(&mut self) {
        self.next_room_power_mult = 1.0;
        self.next_room_ammo_mult = 1.0;
        self.next_room_alt_bonus_m = 0.0;
    }
}

// ============================================================================
// War Thunder 4-Tier Aircraft Modifications (Upgraded 1 Full Tier at a Time!)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WtMod {
    // Tier I — 一级改装
    FuselageRepair,
    Radiator,
    OffensiveBelts,
    // Tier II — 二级改装
    Compressor,
    WingsRepair,
    NewGuns,
    // Tier III — 三级改装
    Engine,
    Cover,
    GSuit,
    // Tier IV — 四级改装 (完全体)
    EngineInjection,
    Airframe,
    AceArmament,
}

impl WtMod {
    #[allow(dead_code)]
    pub const ALL: [WtMod; 12] = [
        WtMod::FuselageRepair,
        WtMod::Radiator,
        WtMod::OffensiveBelts,
        WtMod::Compressor,
        WtMod::WingsRepair,
        WtMod::NewGuns,
        WtMod::Engine,
        WtMod::Cover,
        WtMod::GSuit,
        WtMod::EngineInjection,
        WtMod::Airframe,
        WtMod::AceArmament,
    ];

    pub fn tier_mods(tier: u8) -> [WtMod; 3] {
        match tier {
            1 => [WtMod::FuselageRepair, WtMod::Radiator, WtMod::OffensiveBelts],
            2 => [WtMod::Compressor, WtMod::WingsRepair, WtMod::NewGuns],
            3 => [WtMod::Engine, WtMod::Cover, WtMod::GSuit],
            _ => [WtMod::EngineInjection, WtMod::Airframe, WtMod::AceArmament],
        }
    }

    pub fn tier_summary_zh(tier: u8) -> &'static str {
        match tier {
            1 => "I级全满：机身修复 + 散热器 + 对空弹链（阻力-5% 耐久+8% 散热+28% 火力+18%）",
            2 => "II级全满：增压器 + 机翼修复 + 新型炮管（出力+8% 滚转+10% 散布-35% 散热+28%）",
            3 => "III级全满：新发动机 + 气动蒙皮 + 抗荷座舱（出力+11% 阻力-8% 耐久+8% 飞行员减伤28%）",
            _ => "IV级完全体：加力喷射 + 骨架强化 + 精校炮组（加力+14% 出力+9% 耐久+12% 火力+22% + 完全体光环!）",
        }
    }

    pub fn tier_summary_ascii(tier: u8) -> &'static str {
        match tier {
            1 => "Tier I Full: Fuselage + Radiator + Air Belts (-5% drag, +8% HP, +28% cool, +18% dmg)",
            2 => "Tier II Full: Compressor + Wings + New Guns (+8% pwr, +10% roll, -35% spread)",
            3 => "Tier III Full: Engine + Cover + G-Suit (+11% pwr, -8% drag, +8% HP, -28% pilot dmg)",
            _ => "Tier IV SPADED: Injection + Airframe + Ace Guns (+14% WEP, +12% HP, +22% dmg, Spaded bonus!)",
        }
    }

    #[allow(dead_code)]
    pub fn tier(self) -> u8 {
        match self {
            WtMod::FuselageRepair | WtMod::Radiator | WtMod::OffensiveBelts => 1,
            WtMod::Compressor | WtMod::WingsRepair | WtMod::NewGuns => 2,
            WtMod::Engine | WtMod::Cover | WtMod::GSuit => 3,
            WtMod::EngineInjection | WtMod::Airframe | WtMod::AceArmament => 4,
        }
    }

    #[allow(dead_code)]
    pub fn name(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (WtMod::FuselageRepair, true) => "机身修复",
            (WtMod::Radiator, true) => "散热器",
            (WtMod::OffensiveBelts, true) => "对空弹链",
            (WtMod::Compressor, true) => "增压压缩机",
            (WtMod::WingsRepair, true) => "机翼修复",
            (WtMod::NewGuns, true) => "新型机枪/机炮",
            (WtMod::Engine, true) => "新型发动机",
            (WtMod::Cover, true) => "气动蒙皮翻新",
            (WtMod::GSuit, true) => "抗荷服与防弹座舱",
            (WtMod::EngineInjection, true) => "发动机喷射",
            (WtMod::Airframe, true) => "全机骨架强化",
            (WtMod::AceArmament, true) => "精校炮组与自封油箱",
            (WtMod::FuselageRepair, false) => "Fuselage Repair",
            (WtMod::Radiator, false) => "Radiator",
            (WtMod::OffensiveBelts, false) => "Air Targets Belts",
            (WtMod::Compressor, false) => "Compressor",
            (WtMod::WingsRepair, false) => "Wings Repair",
            (WtMod::NewGuns, false) => "New Guns",
            (WtMod::Engine, false) => "Engine",
            (WtMod::Cover, false) => "Cover",
            (WtMod::GSuit, false) => "G-Suit & Armor",
            (WtMod::EngineInjection, false) => "Engine Injection",
            (WtMod::Airframe, false) => "Airframe",
            (WtMod::AceArmament, false) => "Ace Armament",
        }
    }
}

/// Complete Roguelike Client & Campaign Flow Phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RunPhase {
    /// Hangar Ready Room (pick Nation & Rank I starter prop).
    #[default]
    Hangar,
    /// Opening Positive Event (3 permanent squadron upgrades before Europe Route Map).
    OpeningEvent,
    /// Interactive WWII Europe Strategic Route Map (Ireland / Corsica / North Africa -> Berlin!).
    RouteMap,
    /// Mystery Random Event Room.
    RandomEvent,
    /// Squadron selection, interactive approach chart and enemy formation.
    Briefing,
    /// Boss close-up. Flight, weapons and damage stay paused until the chase camera takes over.
    BossIntro,
    /// Active 3D Air Combat.
    InCombat,
    /// Post-Combat Victory Reward (Gold + 3 same-nation aircraft to ADD to Hangar!).
    PostCombatReward,
    /// Forward Repair Hangar POI (Pick 1 plane: Repair to 100% OR Max 1 Full Mod Tier!).
    RepairHangar,
    /// European Black Market POI (Spend Gold: Buy 1 of 3 planes [-1..+2 BR] / Buy Full Mod Tier / Remove Plane!).
    BlackMarket,
    /// Cinematic Death Replay (2s Killer Cam -> looping God's-Eye 10s slow-mo with instant restart!).
    DeathReplay,
    /// Campaign Cleared (Berlin Final Boss defeated!).
    RunVictory,
    /// Campaign Failed (Timeout or post-replay debrief).
    RunDefeat,
}

/// A tentative UI choice. Only an explicit confirmation resolves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewardChoice {
    Event(usize),
    Aircraft(usize),
    Salvage,
    ShopAircraft(usize),
    ShopPilot(usize),
}

/// Complete persistent state for one WWII Europe Squadron Roguelike Run.
#[derive(Resource, Clone, Debug)]
pub struct RoguelikeRun {
    pub active: bool,
    pub phase: RunPhase,
    pub seed: u64,
    pub rng_state: u64,

    // --- Nation-Locked Squadron Hangar Collection & 3-Rank Tech Tree Gate ---
    pub nation: &'static str,
    pub squadron: Vec<OwnedAircraft>,
    pub inventory: crate::rewards::Inventory,
    pub active_aircraft_idx: usize,
    pub next_aircraft_uid: u64,
    pub preferred_uid: Option<u64>,
    /// A decoded radio signal blocks one escort at the next ace encounter.
    pub jammed_escort: bool,
    pub last_skirmish: Option<Objective>,
    /// Always synced with `squadron[active_aircraft_idx].plane_name`.
    pub player_plane: String,
    /// Unlocked War Thunder Tech Tree Rank (`1` = Rank I start, `2` after Mini-Boss 1, `3` after Mini-Boss 2).
    pub unlocked_tech_rank: u8,

    // --- Economy & Elapsed Campaign Time (no time limit!) ---
    pub gold: u32,
    pub ledger: Vec<GoldEntry>,
    pub last_gold_earned: u32,
    pub removals_purchased: u32,
    pub campaign_elapsed_secs: f32,

    // --- WWII Europe Route Map State ---
    pub map: SectorMap,
    pub current_node: Option<usize>,
    pub selected_node: Option<usize>,
    pub active_encounter: Option<ActiveEncounter>,
    pub active_event: Option<ActiveEvent>,
    pub pending_reward: Option<RewardChoice>,
    pub seen_variants: Vec<u32>,
    pub objective: Objective,
    pub seen_events: Vec<u32>,
    pub rooms_cleared: u32,
    pub events_visited: u32,
    pub kills: u32,
    pub mini_bosses_defeated: u32,
    pub defeat_cause: String,
    /// Tracks Repair Hangar service usage (Quartermaster allows 1 Repair + 1 Upgrade per visit).
    pub hangar_repaired: bool,
    pub hangar_upgraded: bool,
    /// Optional concrete spoils granted upon winning an event-triggered combat encounter.
    pub pending_combat_spoils: Option<SpecialCombatSpoils>,

    // --- Pre-combat briefing plan ---
    pub briefing: BriefingPlan,

    // --- Post-Combat Aircraft Drop / Mini-Boss Direct Grant, Repair Hangar & Black Market ---
    pub reward_choices: Vec<PlaneDropOffer>,
    pub pending_miniboss_grant: Option<MiniBossDirectGrant>,
    pub hangar_selected_uid: Option<u64>,
    pub shop: BlackMarketStock,

    // --- Persistent Squadron Buffs & UI Banner ---
    pub buffs: CampaignBuffs,
    pub status_banner: String,

    // --- Signals Consumed by Encounter Manager (`p0_probe.rs`) ---
    pub pending_launch_encounter: bool,
    /// Number of kills locked in while the final confirmation is still visible.
    pub pending_victory: Option<u32>,
    pub pending_hangar_refresh: bool,
}

impl Default for RoguelikeRun {
    fn default() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x2026_1225_9999)
            | 1;
        Self::new_campaign(false, "P-36A Hawk".to_string(), seed, RunPhase::InCombat)
    }
}

impl RoguelikeRun {
    pub fn new_campaign(
        active: bool,
        start_plane: String,
        seed: u64,
        initial_phase: RunPhase,
    ) -> Self {
        let map = SectorMap::generate(seed);
        let first_sel = map.columns[0].first().copied();
        let nation = plane_nation(&start_plane);
        let starter = OwnedAircraft::new(1, start_plane.clone());
        let mut run = Self {
            active,
            phase: initial_phase,
            seed: seed | 1,
            rng_state: (seed ^ 0x9E37_79B9_7F4A_7C15) | 1,
            nation,
            squadron: vec![starter],
            inventory: Default::default(),
            active_aircraft_idx: 0,
            next_aircraft_uid: 2,
            preferred_uid: None,
            jammed_escort: false,
            last_skirmish: None,
            player_plane: start_plane,
            unlocked_tech_rank: 1,
            gold: 30,
            ledger: vec![GoldEntry { reason: ["初始军费", "Starting funds"], change: 30, balance: 30 }],
            last_gold_earned: 0,
            removals_purchased: 0,
            campaign_elapsed_secs: 0.0,
            map,
            current_node: None,
            selected_node: first_sel,
            active_encounter: None,
            active_event: None,
            pending_reward: None,
            seen_variants: Vec::new(),
            objective: Objective::Sweep,
            seen_events: Vec::new(),
            rooms_cleared: 0,
            events_visited: 0,
            kills: 0,
            mini_bosses_defeated: 0,
            defeat_cause: String::new(),
            hangar_repaired: false,
            hangar_upgraded: false,
            pending_combat_spoils: None,
            briefing: BriefingPlan::default(),
            reward_choices: Vec::new(),
            pending_miniboss_grant: None,
            hangar_selected_uid: Some(1),
            shop: BlackMarketStock::default(),
            buffs: CampaignBuffs::default(),
            status_banner: String::new(),
            pending_launch_encounter: false,
            pending_victory: None,
            pending_hangar_refresh: false,
        };
        if initial_phase == RunPhase::OpeningEvent {
            run.roll_opening_event();
        }
        run
    }

    pub fn is_ui_open(&self) -> bool {
        self.active && self.phase != RunPhase::InCombat
    }

    pub fn is_hangar_camera(&self) -> bool {
        self.active
            && matches!(
                self.phase,
                RunPhase::Hangar
                    | RunPhase::OpeningEvent
                    | RunPhase::RouteMap
                    | RunPhase::RandomEvent
                    | RunPhase::PostCombatReward
                    | RunPhase::RepairHangar
                    | RunPhase::BlackMarket
                    | RunPhase::RunVictory
                    | RunPhase::RunDefeat
            )
    }

    pub fn is_briefing_camera(&self) -> bool {
        self.active && self.phase == RunPhase::Briefing
    }

    pub fn is_death_replay(&self) -> bool {
        self.active && self.phase == RunPhase::DeathReplay
    }

    pub fn active_aircraft(&self) -> &OwnedAircraft {
        let idx = self.active_aircraft_idx.min(self.squadron.len().saturating_sub(1));
        &self.squadron[idx]
    }

    pub fn active_aircraft_mut(&mut self) -> &mut OwnedAircraft {
        let idx = self.active_aircraft_idx.min(self.squadron.len().saturating_sub(1));
        &mut self.squadron[idx]
    }

    pub fn select_squadron_idx(&mut self, idx: usize) {
        if idx < self.squadron.len() {
            self.preferred_uid = Some(self.squadron[idx].uid);
            self.active_aircraft_idx = idx;
            self.player_plane = self.squadron[idx].plane_name.clone();
            self.pending_hangar_refresh = true;
        }
    }

    fn change_gold(&mut self, delta: i64, reason: [&'static str; 2]) {
        if delta == 0 { return; }
        self.gold = u32::try_from(i64::from(self.gold) + delta).expect("valid campaign balance");
        self.ledger.push(GoldEntry { reason, change: delta, balance: self.gold });
    }

    pub fn hangar_full(&self) -> bool {
        self.squadron.len() >= HANGAR_CAPACITY
    }

    pub fn add_plane_to_squadron(&mut self, plane_name: &str) -> Option<u64> {
        if self.hangar_full() {
            return None;
        }
        let uid = self.next_aircraft_uid;
        self.next_aircraft_uid += 1;
        self.squadron.push(OwnedAircraft::new(uid, plane_name.to_string()));
        // Auto-highlight newly collected higher-BR plane while keeping all previous planes!
        if plane_br(plane_name) > self.active_aircraft().br() {
            self.active_aircraft_idx = self.squadron.len() - 1;
            self.player_plane = plane_name.to_string();
        }
        self.pending_hangar_refresh = true;
        Some(uid)
    }

    /// Highest War Thunder BR among all aircraft currently in the Squadron Hangar.
    pub fn max_owned_br(&self) -> f32 {
        self.squadron
            .iter()
            .map(|a| a.br())
            .fold(1.3_f32, f32::max)
    }

    /// Highest Tech Tree Rank (`1..=3`) currently owned in the Squadron Hangar.
    pub fn max_owned_rank(&self) -> u8 {
        self.squadron
            .iter()
            .map(|a| a.tech_rank())
            .max()
            .unwrap_or(1)
    }

    /// True if the player's Squadron Hangar already contains at least one copy of `plane_id`.
    pub fn owns_plane(&self, plane_id: &str) -> bool {
        self.squadron.iter().any(|a| a.plane_name == plane_id)
    }

    /// Next unowned aircraft connected along `plane_id`'s vertical Tech Tree line
    /// (optional rank cap; pass `3` for Mini-Boss line promotion).
    pub fn next_unowned_on_line(&self, plane_id: &str, max_rank: u8) -> Option<planes::TechTreeNode> {
        let ahead = planes::ahead_in_tech_line(plane_id);
        ahead
            .into_iter()
            .find(|n| n.rank <= max_rank && !self.owns_plane(n.plane_id))
    }

    pub fn start_fresh_run(&mut self, start_plane: String, seed: u64, phase: RunPhase) {
        *self = Self::new_campaign(true, start_plane, seed, phase);
        self.pending_hangar_refresh = true;
    }

    pub fn current_col(&self) -> usize {
        self.current_node
            .and_then(|id| self.map.nodes.get(id))
            .map(|n| n.col)
            .unwrap_or(0)
    }

    #[allow(dead_code)]
    pub fn current_act(&self) -> u8 {
        match self.current_col() {
            0..=4 => 1,
            5..=7 => 2,
            _ => 3,
        }
    }

    pub fn hull_percent(&self) -> i32 {
        self.active_aircraft().hull_percent(&self.buffs)
    }

    pub fn completion_label(&self, cjk: bool) -> String {
        self.active_aircraft().tier_label(cjk).to_string()
    }

    pub fn is_spaded(&self) -> bool {
        self.active_aircraft().is_spaded()
    }

    pub fn reachable_nodes(&self) -> Vec<usize> {
        self.map.reachable_nodes(self.current_node)
    }

    fn next_rand(&mut self) -> u64 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.rng_state
    }

    fn rand_usize(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            0
        } else {
            ((self.next_rand() >> 24) as usize) % bound
        }
    }

    fn rand_f32(&mut self) -> f32 {
        ((self.next_rand() >> 40) as f32) / ((1u64 << 24) as f32)
    }

    pub fn red_baron_br_gap(&self) -> f32 {
        if self.inventory.pilot != Some(crate::rewards::Perk::RedBaron) {
            return 0.0;
        }
        let max_enemy_br = self
            .active_encounter
            .as_ref()
            .and_then(|e| {
                e.enemies
                    .iter()
                    .map(|foe| plane_br(foe.plane_name))
                    .reduce(f32::max)
            })
            .unwrap_or(0.0);
        (max_enemy_br - self.active_aircraft().br()).max(0.0)
    }

    pub fn apply_upgrades_to_spec(&self, spec: &mut AircraftSpec) {
        self.active_aircraft().apply_upgrades_to_spec(&self.buffs, spec);
        let gap = self.red_baron_br_gap();
        if gap > 0.01 {
            let pwr = (1.0 + 0.18 * gap).min(2.40);
            let dmg = (1.0 + 0.30 * gap).min(3.20);
            let roll = (1.0 + 0.12 * gap).min(2.00);
            spec.max_power *= pwr;
            spec.static_thrust *= pwr;
            spec.roll_rate *= roll;
            spec.max_ias *= (1.0 + 0.08 * gap).min(1.65);
            spec.g_limit += (0.65 * gap).min(4.5);
            for gun in &mut spec.guns {
                gun.damage *= dmg;
            }
        }
    }

    pub fn apply_to_crew(&self, crew: &mut CrewSkills) {
        self.active_aircraft().apply_to_crew(&self.buffs, crew);
    }

    pub fn apply_carryover_to_player(&self, ac: &mut Aircraft, dmg: &mut DamageModel) {
        use crate::rewards::Perk;
        self.active_aircraft().apply_carryover(&self.buffs, ac, dmg);
        let mods = &self.active_aircraft().loadout.mods;
        ac.kit.pilot = self.inventory.pilot;
        ac.kit.pod = self.active_aircraft().loadout.pod;
        ac.kit.running = ac.kit.pod.is_some_and(|s| s.perk == Perk::Booster && s.seconds < 60.);
        ac.kit.proximity = mods.contains(&Perk::Proximity);
        ac.kit.stalinium = mods.contains(&Perk::Stalinium);
        ac.kit.cryo = mods.contains(&Perk::Cryo);
        ac.kit.alloy = mods.contains(&Perk::Alloy);
        ac.kit.comet_saves = if self.inventory.pilot == Some(Perk::RedComet) { 2 } else { 0 };
        ac.kit.red_baron_gap = self.red_baron_br_gap();
        ac.kit.dodge_rng = (self.seed ^ (self.rooms_cleared as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03)) | 1;
        dmg.stalinium_guard = ac.kit.stalinium;
        dmg.stalinium_saved = false;
        dmg.stalinium_flash = 0.0;
        if self.inventory.pilot == Some(Perk::Star) {
            dmg.pilot_damage_mult = 0.;
        }
    }

    /// Martin-Baker mid-air ejection hot-swap: scrap the downed aircraft (rescuing any unspent
    /// ventral pod onto the hangar rack) and immediately switch to the best surviving reserve plane!
    pub fn martin_baker_hot_swap(&mut self, dying_ac: &Aircraft) -> Option<(String, String, usize)> {
        if self.inventory.pilot != Some(crate::rewards::Perk::MartinBaker) || self.squadron.len() <= 1 {
            return None;
        }
        self.finish_pod(dying_ac);
        let old_idx = self.active_aircraft_idx.min(self.squadron.len() - 1);
        let lost = self.squadron.remove(old_idx);
        if let Some(store) = lost.loadout.pod {
            self.inventory.rack.push(store);
        }
        if self.preferred_uid == Some(lost.uid) {
            self.preferred_uid = None;
        }
        // Pick the healthiest highest-BR reserve aircraft to deploy immediately!
        let next_idx = self
            .squadron
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| {
                let sa = (a.tech_rank() as f32) * 140.0
                    + a.br() * 80.0
                    + (a.mod_tier as f32) * 30.0
                    + a.hull_percent(&self.buffs) as f32 * 2.6;
                let sb = (b.tech_rank() as f32) * 140.0
                    + b.br() * 80.0
                    + (b.mod_tier as f32) * 30.0
                    + b.hull_percent(&self.buffs) as f32 * 2.6;
                sa.total_cmp(&sb)
            })
            .map(|(i, _)| i)
            .unwrap_or(0);
        self.active_aircraft_idx = next_idx;
        self.squadron[next_idx].sorties += 1;
        // If the arriving reserve has no pod mounted and we rescued one onto the rack, mount it!
        if self.squadron[next_idx].loadout.pod.is_none() && !self.inventory.rack.is_empty() {
            let rescued = self.inventory.rack.pop().unwrap();
            self.squadron[next_idx].loadout.pod = Some(rescued);
        }
        let next_name = self.squadron[next_idx].plane_name.clone();
        self.player_plane = next_name.clone();
        self.inventory.chaff_blind = 0.0;
        let remaining_reserves = self.squadron.len().saturating_sub(1);
        Some((lost.plane_name, next_name, remaining_reserves))
    }

    // ------------------------------------------------------------------------
    // Opening Positive Event (3 Upgrades Before Choosing European Theater!)
    // ------------------------------------------------------------------------

    fn sample_perks(&mut self, count: usize) -> Vec<crate::rewards::Perk> {
        let mut pool: Vec<_> = crate::rewards::BOOK.iter().map(|e| e.perk)
            .filter(|&p| self.can_take(p)).collect();
        (0..count.min(pool.len())).map(|_| {
            let index = self.rand_usize(pool.len());
            pool.swap_remove(index)
        }).collect()
    }

    fn draw_perks(&mut self, count: usize) -> Vec<EventChoice> {
        self.sample_perks(count).into_iter().map(|p| p.choice()).collect()
    }

    pub fn roll_opening_event(&mut self) {
        let choices = self.draw_perks(3);
        self.active_event = Some(ActiveEvent {
            event_id: 900,
            tone: EventTone::Positive,
            title_zh: "开局奖励".into(), title_ascii: "Opening rewards".into(),
            narrative_zh: "任选一项，带入本次战役。".into(),
            narrative_ascii: "Choose one reward for this campaign.".into(),
            choices,
        });
        self.pending_reward = None;
        self.phase = RunPhase::OpeningEvent;
    }

    // ------------------------------------------------------------------------
    // Entering Europe Route Map POIs (Combat -> Briefing | Event | Hangar | Shop)
    // ------------------------------------------------------------------------

    pub fn enter_map_node(&mut self, node_id: usize) -> bool {
        let reachable = self.reachable_nodes();
        if !reachable.contains(&node_id) {
            return false;
        }
        let Some(node) = self.map.nodes.get_mut(node_id) else {
            return false;
        };
        let tier = node.tier;
        let col = node.col;
        self.objective = Objective::Sweep;
        self.pending_combat_spoils = None;
        node.visited = true;

        self.current_node = Some(node_id);
        self.pending_reward = None;
        self.selected_node = None;
        self.status_banner.clear();

        match tier {
            RoomTier::Event => {
                self.events_visited += 1;
                let evt = self.roll_random_event(col);
                self.seen_events.push(evt.event_id);
                self.active_event = Some(evt);
                self.phase = RunPhase::RandomEvent;
                true
            }
            RoomTier::RepairHangar => {
                self.hangar_repaired = false;
                self.hangar_upgraded = false;
                self.hangar_selected_uid = self
                    .squadron
                    .iter()
                    .min_by_key(|a| a.hull_percent(&self.buffs))
                    .map(|a| a.uid);
                self.phase = RunPhase::RepairHangar;
                true
            }
            RoomTier::BlackMarket => {
                self.roll_black_market_stock();
                self.phase = RunPhase::BlackMarket;
                true
            }
            RoomTier::Skirmish | RoomTier::MiniBoss | RoomTier::BigBoss => {
                let (goal, encounter) = self.preview_sortie(node_id).expect("combat node");
                self.objective = goal;
                if tier == RoomTier::Skirmish {
                    self.last_skirmish = Some(goal);
                } else {
                    self.jammed_escort = false;
                }
                self.seen_variants.push(encounter.variant_id);
                self.enter_briefing_with_encounter(encounter);
                true
            }
        }
    }

    /// Enter the pre-combat briefing before launching the sortie.
    pub fn enter_briefing_with_encounter(&mut self, encounter: ActiveEncounter) {
        // Default to the healthiest highest-Rank/BR aircraft in the squadron (player can switch freely in top row!)
        if let Some((best_i, _)) = self.squadron.iter().enumerate().max_by(|(_, a), (_, b)| {
            let sa = (a.tech_rank() as f32) * 140.0
                + a.br() * 80.0
                + (a.mod_tier as f32) * 30.0
                + a.hull_percent(&self.buffs) as f32 * 2.4;
            let sb = (b.tech_rank() as f32) * 140.0
                + b.br() * 80.0
                + (b.mod_tier as f32) * 30.0
                + b.hull_percent(&self.buffs) as f32 * 2.4;
            sa.total_cmp(&sb)
        }) {
            let best_i = self.squadron.iter()
                .position(|a| Some(a.uid) == self.preferred_uid)
                .unwrap_or(best_i);
            self.active_aircraft_idx = best_i;
            self.player_plane = self.squadron[best_i].plane_name.clone();
        }
        let yaw = self.rand_f32() * std::f32::consts::TAU;
        self.briefing = BriefingPlan {
            alt_frac: 0.50,
            azimuth_deg: 0.0,
            base_alt_m: AIRFIELD_CLIMB_BASE_ALT_M,
            arena_yaw_rad: yaw,
        };
        self.active_encounter = Some(encounter);
        self.phase = RunPhase::Briefing;
    }

    /// Confirm selected squadron plane + energy hemisphere approach angle/altitude -> Launch 3D Combat!
    pub fn launch_from_briefing(&mut self) {
        if self.phase != RunPhase::Briefing {
            return;
        }
        self.inventory.stop = 0.;
        self.inventory.stop_used = false;
        self.inventory.chaff_blind = 0.;
        self.inventory.combat_toast_timer = 0.;
        self.pending_victory = None;
        self.active_aircraft_mut().sorties += 1;
        self.phase = if self.active_encounter.as_ref().is_some_and(|enc| {
            matches!(enc.tier, RoomTier::MiniBoss | RoomTier::BigBoss) && !enc.enemies.is_empty()
        }) {
            RunPhase::BossIntro
        } else {
            RunPhase::InCombat
        };
        self.pending_hangar_refresh = false;
        self.pending_launch_encounter = true;
    }

    // ------------------------------------------------------------------------
    // War Thunder 3-Rank Tech Tree Progression Drops & Mini-Boss Direct Grant
    // ------------------------------------------------------------------------

    /// Roll Skirmish post-combat Tech Tree choices (NEVER crosses above `unlocked_tech_rank`!):
    /// - Slot 0 (if available within `unlocked_tech_rank`): Immediate next unowned aircraft
    ///   on the currently flown aircraft's SAME research line (`DropOrigin::SameLineNext`).
    /// - Remaining slots (up to 3 total): Aircraft on PARALLEL research lines within
    ///   `unlocked_tech_rank` (`DropOrigin::ParallelLine`, preferring highest unlocked rank
    ///   and unowned aircraft first!).
    fn roll_skirmish_tech_drops(&mut self) {
        let max_rank = self.unlocked_tech_rank.clamp(1, 3);
        let max_br = self.max_owned_br();
        let active_name = self.player_plane.clone();
        let active_line = planes::tech_node(&active_name).map_or(0, |n| n.line_idx);

        let mut offers: Vec<PlaneDropOffer> = Vec::with_capacity(3);
        let mut used: Vec<&'static str> = Vec::new();

        // 1. Immediate next unowned aircraft on the SAME tech-tree line (strictly <= max_rank!)
        if let Some(next_node) = self.next_unowned_on_line(&active_name, max_rank) {
            let br = plane_br(next_node.plane_id);
            used.push(next_node.plane_id);
            offers.push(PlaneDropOffer {
                plane_name: next_node.plane_id,
                br,
                br_delta: br - max_br,
                tech_rank: next_node.rank,
                line_idx: next_node.line_idx,
                origin: DropOrigin::SameLineNext,
                is_super_leap: false,
            });
        }

        // 2. Parallel-line candidates strictly <= max_rank (unowned highest-rank first!)
        let parallels = planes::parallel_line_planes(self.nation, active_line, max_rank);
        let mut par_unowned_top: Vec<planes::TechTreeNode> = Vec::new();
        let mut par_unowned_low: Vec<planes::TechTreeNode> = Vec::new();
        let mut par_owned: Vec<planes::TechTreeNode> = Vec::new();
        for n in parallels {
            if used.contains(&n.plane_id) {
                continue;
            }
            if !self.owns_plane(n.plane_id) {
                if n.rank == max_rank {
                    par_unowned_top.push(n);
                } else {
                    par_unowned_low.push(n);
                }
            } else {
                par_owned.push(n);
            }
        }
        for bucket in [&mut par_unowned_top, &mut par_unowned_low, &mut par_owned] {
            for i in (1..bucket.len()).rev() {
                let j = self.rand_usize(i + 1);
                bucket.swap(i, j);
            }
        }

        // Fill up to 3 distinct cards from unowned parallel lines first!
        for n in par_unowned_top.into_iter().chain(par_unowned_low.into_iter()) {
            if offers.len() >= 3 {
                break;
            }
            let br = plane_br(n.plane_id);
            used.push(n.plane_id);
            offers.push(PlaneDropOffer {
                plane_name: n.plane_id,
                br,
                br_delta: br - max_br,
                tech_rank: n.rank,
                line_idx: n.line_idx,
                origin: DropOrigin::ParallelLine,
                is_super_leap: false,
            });
        }

        // Only if ZERO unowned candidates exist anywhere at `<= max_rank`, allow backup copies
        // from unlocked parallel lines or immediate same-line next (NEVER leaking rank > max_rank!).
        if offers.is_empty() {
            if let Some(next_n) = planes::next_in_tech_line(&active_name).filter(|n| n.rank <= max_rank) {
                let br = plane_br(next_n.plane_id);
                used.push(next_n.plane_id);
                offers.push(PlaneDropOffer {
                    plane_name: next_n.plane_id,
                    br,
                    br_delta: br - max_br,
                    tech_rank: next_n.rank,
                    line_idx: next_n.line_idx,
                    origin: DropOrigin::SameLineNext,
                    is_super_leap: false,
                });
            }
            for n in par_owned {
                if offers.len() >= 3 {
                    break;
                }
                if used.contains(&n.plane_id) {
                    continue;
                }
                let br = plane_br(n.plane_id);
                used.push(n.plane_id);
                offers.push(PlaneDropOffer {
                    plane_name: n.plane_id,
                    br,
                    br_delta: br - max_br,
                    tech_rank: n.rank,
                    line_idx: n.line_idx,
                    origin: DropOrigin::ParallelLine,
                    is_super_leap: false,
                });
            }
        }

        self.pending_miniboss_grant = None;
        self.reward_choices = offers;
        self.pending_reward = None;
    }

    /// Mini-Boss direct Tech-Tree promotion (NO 3-pick lottery!):
    /// 1. Unlocks the next Tech Tree Rank (`1 -> 2 -> 3`).
    /// 2. Directly awards the next connected aircraft along the CURRENTLY FLOWN aircraft's
    ///    vertical research line (skipping already-owned planes on that line so you never get
    ///    a duplicate from a Mini-Boss!).
    /// 3. If the player is already flying the Rank III pinnacle of their line, awards the
    ///    highest unowned plane on a parallel line (or upgrades +1 full Mod Tier if all owned!).
    fn grant_miniboss_tech_line_plane(&mut self) {
        let prev_rank = self.unlocked_tech_rank;
        let new_rank = (self.unlocked_tech_rank + 1).min(3);
        self.unlocked_tech_rank = new_rank;
        let newly_unlocked_rank = if new_rank > prev_rank {
            Some(new_rank)
        } else {
            None
        };

        let active_name = self.player_plane.clone();
        let active_node = planes::tech_node(&active_name);
        let active_line_idx = active_node.map_or(0, |n| n.line_idx);
        let nation_lines = planes::nation_tech_lines(self.nation);

        // Priority 1: Next connected unowned plane along the active aircraft's exact tech-tree line!
        let mut chosen = self.next_unowned_on_line(&active_name, self.unlocked_tech_rank);
        // Priority 2: If already owned on that line, check immediate next connected node anyway (within unlocked rank)
        // unless we can pick an unowned plane on a parallel line at the newly unlocked rank.
        if chosen.is_none() {
            let mut par = planes::parallel_line_planes(self.nation, active_line_idx, self.unlocked_tech_rank);
            par.retain(|n| !self.owns_plane(n.plane_id));
            par.sort_by(|a, b| {
                b.rank
                    .cmp(&a.rank)
                    .then_with(|| plane_br(b.plane_id).total_cmp(&plane_br(a.plane_id)))
            });
            chosen = par.into_iter().next();
        }
        if chosen.is_none() {
            chosen = planes::next_in_tech_line(&active_name)
                .filter(|n| n.rank <= self.unlocked_tech_rank);
        }

        self.reward_choices.clear();
        self.pending_reward = None;

        if let Some(target) = chosen.filter(|_| !self.hangar_full()) {
            let line_meta = nation_lines
                .iter()
                .find(|l| l.line_idx == target.line_idx)
                .copied();
            let uid = self.add_plane_to_squadron(target.plane_id).expect("free hangar slot");
            self.inventory.history.push(Award::Plane { uid, name: target.plane_id });
            self.pending_miniboss_grant = Some(MiniBossDirectGrant {
                from_plane: active_name,
                granted_plane: target.plane_id,
                granted_rank: target.rank,
                line_name_zh: line_meta.map_or("主研发线", |l| l.name_zh),
                line_name_ascii: line_meta.map_or("Research Line", |l| l.name_ascii),
                newly_unlocked_rank,
                fallback_upgraded_tier: None,
                salvage_gold: 0,
            });
        } else {
            // Never replace an owned plane. Keep the rank unlock even at capacity.
            let upg = self.active_aircraft_mut().upgrade_full_tier();
            let salvage_gold = if upg.is_none() { 20 } else { 0 };
            self.change_gold(i64::from(salvage_gold), ["王牌战备件回收", "Ace salvage"]);
            let line_meta = nation_lines
                .iter()
                .find(|l| l.line_idx == active_line_idx)
                .copied();
            let current_static = planes::find(&active_name).map_or(STARTER_PLANES[0], |p| p.id);
            if let Some(tier) = upg {
                self.inventory.history.push(Award::Upgrade {
                    uid: self.active_aircraft().uid, name: current_static, tier,
                });
            }
            self.pending_miniboss_grant = Some(MiniBossDirectGrant {
                from_plane: active_name,
                granted_plane: current_static,
                granted_rank: self.active_aircraft().tech_rank(),
                line_name_zh: line_meta.map_or("主研发线", |l| l.name_zh),
                line_name_ascii: line_meta.map_or("Research Line", |l| l.name_ascii),
                newly_unlocked_rank,
                fallback_upgraded_tier: upg,
                salvage_gold,
            });
        }
    }

    /// Preview the exact promotion for the aircraft selected in the briefing.
    pub fn ace_reward(&self) -> Option<MiniBossDirectGrant> {
        let mut preview = self.clone();
        preview.grant_miniboss_tech_line_plane();
        preview.pending_miniboss_grant
    }

    /// Acknowledge the direct Mini-Boss Tech-Tree promotion and return to the Europe Route Map!
    pub fn acknowledge_miniboss_grant(&mut self) {
        let banner = if let Some(grant) = self.pending_miniboss_grant.take() {
            let rank_msg = grant
                .newly_unlocked_rank
                .map(|r| format!("  |  科技树已解锁至 {}！", planes::rank_label(r, true)))
                .unwrap_or_default();
            if grant.salvage_gold > 0 {
                format!("战机已满改，回收备件 +{} G  {}", grant.salvage_gold, rank_msg)
            } else if let Some(t) = grant.fallback_upgraded_tier {
                format!(
                    "★ 王牌晋升：{} 免费升至 {} 级改装！{}",
                    planes::display_name(grant.granted_plane, true), t, rank_msg
                )
            } else {
                format!(
                    "★ 科技树直通晋升：{} → {} [{}] 已直接编入机库！{}",
                    planes::display_name(&grant.from_plane, true),
                    planes::display_name(grant.granted_plane, true),
                    planes::rank_label(grant.granted_rank, true),
                    rank_msg
                )
            }
        } else {
            "★ 王牌战区击破！继续向柏林推进！".into()
        };
        self.reward_choices.clear();
        self.return_to_route_map(banner);
    }

    /// Add chosen Skirmish post-combat aircraft to Squadron Hangar (does NOT replace existing planes!).
    pub fn claim_post_combat_plane(&mut self, idx: usize) {
        if self.pending_miniboss_grant.is_some() {
            self.acknowledge_miniboss_grant();
            return;
        }
        let Some(offer) = self.reward_choices.get(idx).cloned() else {
            return;
        };
        let Some(uid) = self.add_plane_to_squadron(offer.plane_name) else {
            return;
        };
        self.inventory.history.push(Award::Plane { uid, name: offer.plane_name });
        self.reward_choices.clear();
        let banner = format!(
            "★ 新机入库：{} [{} · BR {:.1}] 已编入你的中队机库（当前共 {} 架）！",
            planes::display_name(offer.plane_name, true),
            planes::rank_label(offer.tech_rank, true),
            offer.br,
            self.squadron.len()
        );
        self.return_to_route_map(banner);
    }

    /// Skip taking a plane after Skirmish in exchange for +20 bonus Gold.
    pub fn skip_post_combat_plane(&mut self) {
        if self.pending_miniboss_grant.is_some() {
            self.acknowledge_miniboss_grant();
            return;
        }
        self.change_gold(20, ["战后备件回收", "Salvage"]);
        self.reward_choices.clear();
        self.return_to_route_map("跳过收编新机，回收航空备件获得额外 +20 金币！".into());
    }

    // ------------------------------------------------------------------------
    // Forward Repair Hangar POI (Repair 100% OR Upgrade 1 Full Tier; Quartermaster gets BOTH!)
    // ------------------------------------------------------------------------

    pub fn has_quartermaster(&self) -> bool {
        self.inventory.pilot == Some(crate::rewards::Perk::Quartermaster)
    }

    pub fn hangar_can_repair(&self) -> bool {
        !self.hangar_repaired && self.squadron.iter().any(|a| a.is_damaged(&self.buffs))
    }

    pub fn hangar_can_upgrade(&self) -> bool {
        !self.hangar_upgraded && self.squadron.iter().any(|a| a.can_upgrade_tier())
    }

    pub fn hangar_repair_aircraft(&mut self, uid: u64) -> bool {
        if self.hangar_repaired {
            return false;
        }
        let Some(plane) = self.squadron.iter_mut().find(|a| a.uid == uid) else {
            return false;
        };
        if !plane.is_damaged(&self.buffs) {
            return false;
        }
        plane.repair_full();
        let name = plane.plane_name.clone();
        self.hangar_repaired = true;
        if self.has_quartermaster() && self.hangar_can_upgrade() {
            self.status_banner = format!(
                "★ 老地勤总管：{} 已修满 100%！还可再免费升级一架战机！",
                planes::display_name(&name, true)
            );
            return true;
        }
        self.mark_current_node_cleared();
        self.return_to_route_map(format!(
            "★ 维修机库整备完成：{} 已完全修复至 100% 耐久！",
            planes::display_name(&name, true)
        ));
        true
    }

    pub fn hangar_upgrade_aircraft(&mut self, uid: u64) -> bool {
        if self.hangar_upgraded {
            return false;
        }
        let Some(plane) = self.squadron.iter_mut().find(|a| a.uid == uid) else {
            return false;
        };
        let Some(new_tier) = plane.upgrade_full_tier() else {
            return false;
        };
        let name = plane.plane_name.clone();
        self.hangar_upgraded = true;
        let spaded = if new_tier >= 4 { "【★完全体达成!】" } else { "" };
        if self.has_quartermaster() && self.hangar_can_repair() {
            self.status_banner = format!(
                "★ 老地勤总管：{} 升至 {} 级全满{spaded}！还可再免费修满一架受损战机！",
                planes::display_name(&name, true),
                new_tier
            );
            return true;
        }
        self.mark_current_node_cleared();
        self.return_to_route_map(format!(
            "★ 机库整级改装完成：{} 晋升至 {} 级全满（3项改装同步装机）{spaded}！",
            planes::display_name(&name, true),
            new_tier
        ));
        true
    }

    pub fn leave_repair_hangar(&mut self) {
        self.mark_current_node_cleared();
        self.return_to_route_map("已离开维修机库，继续向柏林推进。".into());
    }

    // ------------------------------------------------------------------------
    // Black Market Shop POI (Req #6 & #7)
    // ------------------------------------------------------------------------

    pub fn shop_upgrade_cost(current_tier: u8) -> u32 {
        match current_tier {
            0 => 65,
            1 => 90,
            2 => 120,
            _ => 150,
        }
    }

    pub fn shop_remove_cost(&self) -> u32 {
        let base = 45 + self.removals_purchased * 15;
        if self.has_quartermaster() { base / 2 } else { base }
    }

    fn roll_black_market_stock(&mut self) {
        let max_br = self.max_owned_br();
        let max_rank = self.unlocked_tech_rank.clamp(1, 3);

        // Respect Tech Tree Rank lock: Black Market only stocks same-nation aircraft <= unlocked_tech_rank!
        let all = planes::planes_in_nation(self.nation);
        let mut unowned_top: Vec<&'static str> = Vec::new();
        let mut unowned_low: Vec<&'static str> = Vec::new();
        let mut owned_unlocked: Vec<&'static str> = Vec::new();
        for p in &all {
            let r = planes::tech_rank(p.id);
            if r > max_rank {
                continue;
            }
            if !self.owns_plane(p.id) {
                if r == max_rank {
                    unowned_top.push(p.id);
                } else {
                    unowned_low.push(p.id);
                }
            } else {
                owned_unlocked.push(p.id);
            }
        }
        for bucket in [&mut unowned_top, &mut unowned_low, &mut owned_unlocked] {
            for i in (1..bucket.len()).rev() {
                let j = self.rand_usize(i + 1);
                bucket.swap(i, j);
            }
        }
        let mut picks: Vec<&'static str> = Vec::with_capacity(MARKET_SLOTS);
        for p in unowned_top
            .into_iter()
            .chain(unowned_low.into_iter())
            .chain(owned_unlocked.into_iter())
        {
            if picks.len() >= MARKET_SLOTS {
                break;
            }
            if !picks.contains(&p) {
                picks.push(p);
            }
        }

        let plane_offers: Vec<ShopPlaneOffer> = picks
            .into_iter()
            .map(|p| {
                let br = plane_br(p);
                let delta = br - max_br;
                let price = (60.0 + (delta + 1.0).max(0.0) * 24.0 + br * 4.0)
                    .round()
                    .clamp(55.0, 140.0) as u32;
                ShopPlaneOffer {
                    plane_name: p,
                    br,
                    price,
                    purchased: false,
                }
            })
            .collect();

        use crate::rewards::{BOOK, Kind};
        let mut perks = self.sample_perks(MARKET_SLOTS);
        // A near-complete collection can exhaust the pool. Prefer mods for
        // another aircraft, then fill unavailable slots without duplicates.
        if perks.len() < MARKET_SLOTS {
            let mut rest: Vec<_> = BOOK.iter().map(|e| e.perk)
                .filter(|p| !perks.contains(p)).collect();
            for i in (1..rest.len()).rev() {
                let j = self.rand_usize(i + 1);
                rest.swap(i, j);
            }
            rest.sort_by_key(|p| !(p.entry().kind == Kind::Airframe
                && self.squadron.iter().any(|a| !a.loadout.mods.contains(p))));
            perks.extend(rest.into_iter().take(MARKET_SLOTS - perks.len()));
        }
        let reward_offers = perks.into_iter().map(|perk| ShopRewardOffer {
            perk,
            price: match perk.entry().kind {
                Kind::Pod => 65,
                Kind::Airframe => 85,
                Kind::Pilot => 105,
            },
            purchased: false,
        }).collect();
        self.shop = BlackMarketStock { plane_offers, reward_offers };
    }

    pub fn shop_buy_reward(&mut self, index: usize) -> bool {
        self.shop_buy_reward_for(index, self.active_aircraft_idx)
    }

    pub fn shop_buy_reward_for(&mut self, index: usize, aircraft: usize) -> bool {
        let Some(&offer) = self.shop.reward_offers.get(index) else { return false; };
        if self.phase != RunPhase::BlackMarket || offer.purchased || self.gold < offer.price
            || !self.grant_perk_to(aircraft, offer.perk)
        {
            return false;
        }
        self.change_gold(-i64::from(offer.price), ["购买奖励", "Perk purchase"]);
        self.shop.reward_offers[index].purchased = true;
        let entry = offer.perk.entry();
        let recipient = if entry.kind == crate::rewards::Kind::Pilot {
            "中队驾驶员"
        } else {
            planes::display_name(&self.squadron[aircraft].plane_name, true)
        };
        self.status_banner = format!("已购入 {}    /    {recipient}    /    支付 {} G", entry.name, offer.price);
        true
    }

    pub fn shop_buy_plane(&mut self, offer_idx: usize) -> bool {
        let Some(offer) = self.shop.plane_offers.get(offer_idx) else {
            return false;
        };
        if self.phase != RunPhase::BlackMarket || offer.purchased || self.gold < offer.price {
            return false;
        }
        let name = offer.plane_name;
        let price = offer.price;
        if self.add_plane_to_squadron(name).is_none() {
            return false;
        }
        self.change_gold(-i64::from(price), ["购入战机", "Aircraft purchase"]);
        self.shop.plane_offers[offer_idx].purchased = true;
        self.select_squadron_idx(self.squadron.len() - 1);
        self.status_banner = format!(
            "新机入库    /    {}    BR {:.1}    /    支付 {} G",
            planes::display_name(name, true), plane_br(name), price
        );
        true
    }

    pub fn shop_buy_upgrade(&mut self, uid: u64) -> bool {
        if self.phase != RunPhase::BlackMarket { return false; }
        let Some(idx) = self.squadron.iter().position(|a| a.uid == uid) else {
            return false;
        };
        let tier = self.squadron[idx].mod_tier;
        if tier >= 4 {
            return false;
        }
        let cost = Self::shop_upgrade_cost(tier);
        if self.gold < cost {
            return false;
        }
        self.change_gold(-i64::from(cost), ["整级改装", "Tier upgrade"]);
        let new_tier = self.squadron[idx].upgrade_full_tier().unwrap_or(4);
        let name = self.squadron[idx].plane_name.clone();
        self.status_banner = format!(
            "改装完成    /    {}    T{}    /    支付 {} G",
            planes::display_name(&name, true), new_tier, cost
        );
        true
    }

    pub fn can_shop_remove(&self, uid: u64) -> bool {
        self.phase == RunPhase::BlackMarket && self.squadron.len() > 1
            && self.gold >= self.shop_remove_cost() && self.squadron.iter().any(|a| a.uid == uid)
    }

    pub fn shop_remove_plane(&mut self, uid: u64) -> bool {
        if !self.can_shop_remove(uid) {
            return false;
        }
        let cost = self.shop_remove_cost();
        let Some(idx) = self.squadron.iter().position(|a| a.uid == uid) else {
            return false;
        };
        self.change_gold(-i64::from(cost), ["拆解战机", "Dismantle"]);
        self.removals_purchased += 1;
        let removed = self.squadron.remove(idx);
        if let Some(store) = removed.loadout.pod { self.inventory.rack.push(store); }
        if self.preferred_uid == Some(uid) { self.preferred_uid = None; }
        if idx < self.active_aircraft_idx { self.active_aircraft_idx -= 1; }
        if self.active_aircraft_idx >= self.squadron.len() {
            self.active_aircraft_idx = self.squadron.len() - 1;
        }
        self.player_plane = self.squadron[self.active_aircraft_idx].plane_name.clone();
        if self.hangar_selected_uid == Some(uid) {
            self.hangar_selected_uid = None;
        }
        self.pending_hangar_refresh = true;
        self.status_banner = format!(
            "已拆解 {}    /    支付 {} G    /    机库空位 {}",
            planes::display_name(&removed.plane_name, true), cost,
            HANGAR_CAPACITY.saturating_sub(self.squadron.len())
        );
        true
    }

    pub fn leave_black_market(&mut self) {
        self.mark_current_node_cleared();
        let msg = if self.status_banner.is_empty() {
            "离开黑市商店，继续向柏林空域推进。".into()
        } else {
            self.status_banner.clone()
        };
        self.return_to_route_map(msg);
    }

    // ------------------------------------------------------------------------
    // Random Events Resolution (12 Asset-Driven Events + FTL-Style Blue Options)
    // ------------------------------------------------------------------------

    /// One marked radio opportunity in the first act. Other events keep their
    /// own draw pool so this cannot be offered again once the route is chosen.
    pub fn radio_stop(&self, n: &MapNode) -> bool {
        let mut rng = Lcg::new(self.seed ^ 0x5A17_3011);
        n.tier == RoomTier::Event && n.col == 1 + rng.usize_below(3)
    }

    /// Index of the lowest-BR non-active reserve aircraft (used for scrap/trade/scout options).
    pub fn lowest_br_reserve_idx(&self) -> Option<usize> {
        if self.squadron.len() <= 1 {
            return None;
        }
        let active_uid = self.active_aircraft().uid;
        self.squadron
            .iter()
            .enumerate()
            .filter(|(_, a)| a.uid != active_uid)
            .min_by(|(_, a), (_, b)| {
                a.br()
                    .total_cmp(&b.br())
                    .then_with(|| a.mod_tier.cmp(&b.mod_tier))
            })
            .map(|(i, _)| i)
    }

    /// Index of the lowest-BR aircraft across the entire squadron (even if it is the only one).
    pub fn lowest_br_any_idx(&self) -> usize {
        self.squadron
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                a.br()
                    .total_cmp(&b.br())
                    .then_with(|| a.mod_tier.cmp(&b.mod_tier))
            })
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn sample_perk_of_kind(&mut self, kind: crate::rewards::Kind, target_idx: usize) -> Option<crate::rewards::Perk> {
        let target = self.squadron.get(target_idx)?;
        let mut pool: Vec<_> = crate::rewards::BOOK
            .iter()
            .filter(|e| e.kind == kind)
            .map(|e| e.perk)
            .filter(|&p| self.can_take_on(target, p))
            .collect();
        if pool.is_empty() {
            return None;
        }
        Some(pool.swap_remove(self.rand_usize(pool.len())))
    }

    fn sample_any_unowned_perk(&mut self) -> Option<crate::rewards::Perk> {
        self.sample_perks(1).into_iter().next()
    }

    pub fn event_choice_blocked_reason(&self, idx: usize, cjk: bool) -> Option<&'static str> {
        let l = |zh, en| if cjk { zh } else { en };
        let evt = self.active_event.as_ref()?;
        let choice = evt.choices.get(idx)?;
        match choice.effect {
            EventEffect::AcquirePerk {
                perk,
                gold_cost,
                scrap_lowest_plane,
                ..
            } => {
                if !self.can_take(perk) {
                    return Some(l("不可装备", "Unavailable"));
                }
                if self.gold < gold_cost {
                    return Some(l("金币不足", "Low funds"));
                }
                if scrap_lowest_plane && self.lowest_br_reserve_idx().is_none() {
                    return Some(l("缺少备用机", "No reserve"));
                }
            }
            EventEffect::RefillPods { gold_cost } => {
                if !self.can_refill_any_pod() {
                    return Some(l("无需充能", "All full"));
                }
                if self.gold < gold_cost {
                    return Some(l("金币不足", "Low funds"));
                }
            }
            EventEffect::GrantRandomPod { gold_cost, .. } => {
                if self.gold < gold_cost {
                    return Some(l("金币不足", "Low funds"));
                }
            }
            EventEffect::PayGoldSafe {
                gold_cost,
                cap_to_balance,
                ..
            } => {
                if !cap_to_balance && self.gold < gold_cost {
                    return Some(l("金币不足", "Low funds"));
                }
            }
            EventEffect::RepairSquadron { gold_cost, .. } => {
                if self.gold < gold_cost {
                    return Some(l("金币不足", "Low funds"));
                }
            }
            EventEffect::OrganTransplant => {
                if self.lowest_br_reserve_idx().is_none() {
                    return Some(l("缺少备用机", "No reserve"));
                }
            }
            EventEffect::AircraftDraft {
                gold_cost,
                trade_lowest_plane,
                ..
            } => {
                if self.gold < gold_cost {
                    return Some(l("金币不足", "Low funds"));
                }
                if trade_lowest_plane && self.lowest_br_reserve_idx().is_none() {
                    return Some(l("缺少备用机", "No reserve"));
                }
                if !trade_lowest_plane && self.hangar_full() {
                    return Some(l("机库已满", "Hangar full"));
                }
            }
            EventEffect::MysteryCrate { gold_cost, .. } => {
                if self.gold < gold_cost {
                    return Some(l("金币不足", "Low funds"));
                }
            }
            EventEffect::JamAceEscort {
                gold_cost,
                reserve_wear,
            } => {
                if self.gold < gold_cost {
                    return Some(l("金币不足", "Low funds"));
                }
                if reserve_wear > 0.0 && self.lowest_br_reserve_idx().is_none() {
                    return Some(l("缺少备用机", "No reserve"));
                }
            }
            EventEffect::MissileDeterrence { .. } => {
                if !self.has_pod(crate::rewards::Perk::Missile) {
                    return Some(l("需要超时空导弹", "Needs AIM-9M"));
                }
            }
            _ => {}
        }
        None
    }

    pub fn can_choose_event_option(&self, idx: usize) -> bool {
        self.event_choice_blocked_reason(idx, true).is_none()
    }

    fn roll_random_event(&mut self, col: usize) -> ActiveEvent {
        if self.current_node.is_some_and(|id| self.radio_stop(&self.map.nodes[id])) {
            return self.build_random_event(11, col);
        }
        let total = 11usize;
        let any_damaged = self.squadron.iter().any(|a| a.is_damaged(&self.buffs));
        let has_reserve = self.squadron.len() >= 2;
        let smart_ok = |i: usize| -> bool {
            match i {
                // Skip pure repair-centric bay if entire squadron is pristine and active is already spaded
                5 => any_damaged || self.active_aircraft().can_upgrade_tier(),
                // Prefer chop shop when we either have a reserve plane or damaged planes
                3 => has_reserve || any_damaged || self.active_aircraft().br() <= 2.5,
                _ => true,
            }
        };
        let mut unseen: Vec<usize> = (0..total)
            .filter(|&i| !self.seen_events.contains(&(500 + i as u32)) && smart_ok(i))
            .collect();
        if unseen.is_empty() {
            unseen = (0..total)
                .filter(|&i| !self.seen_events.contains(&(500 + i as u32)))
                .collect();
        }
        let pick = if !unseen.is_empty() {
            unseen[self.rand_usize(unseen.len())]
        } else {
            self.rand_usize(total)
        };
        self.build_random_event(pick, col)
    }

    fn remove_squadron_idx(&mut self, idx: usize) -> OwnedAircraft {
        let removed = self.squadron.remove(idx);
        if let Some(store) = removed.loadout.pod {
            self.inventory.rack.push(store);
        }
        if self.preferred_uid == Some(removed.uid) {
            self.preferred_uid = None;
        }
        if idx < self.active_aircraft_idx {
            self.active_aircraft_idx -= 1;
        }
        if self.active_aircraft_idx >= self.squadron.len() {
            self.active_aircraft_idx = self.squadron.len() - 1;
        }
        self.player_plane = self.squadron[self.active_aircraft_idx].plane_name.clone();
        if self.hangar_selected_uid == Some(removed.uid) {
            self.hangar_selected_uid = None;
        }
        self.pending_hangar_refresh = true;
        removed
    }

    fn consume_owned_pod(&mut self, perk: crate::rewards::Perk) -> bool {
        if let Some(i) = self.inventory.rack.iter().position(|s| s.perk == perk) {
            self.inventory.rack.remove(i);
            if perk.is_consumable_pod() {
                self.inventory.last_spent_pod = Some(perk);
            }
            return true;
        }
        for ac in &mut self.squadron {
            if ac.loadout.pod.is_some_and(|s| s.perk == perk) {
                ac.loadout.pod = None;
                if perk.is_consumable_pod() {
                    self.inventory.last_spent_pod = Some(perk);
                }
                return true;
            }
        }
        false
    }

    pub fn apply_event_choice(&mut self, idx: usize) {
        let Some(evt) = self.active_event.clone() else {
            self.return_to_route_map(String::new());
            return;
        };
        let Some(choice) = evt.choices.get(idx).cloned() else {
            return;
        };
        if !self.can_choose_event_option(idx) {
            return;
        }
        let is_opening = self.phase == RunPhase::OpeningEvent;
        self.active_event = None;
        if !is_opening {
            self.mark_current_node_cleared();
        }

        let record_event = |run: &mut Self, c: &EventChoice| {
            run.inventory.history.push(Award::Event {
                choice: Box::new(c.clone()),
                aces: run.mini_bosses_defeated,
            });
        };

        let banner = match choice.effect {
            EventEffect::AcquirePerk {
                perk,
                gold_cost,
                hull_cost,
                scrap_lowest_plane,
            } => {
                if gold_cost > 0 {
                    self.change_gold(-i64::from(gold_cost), ["事件购入道具", "Event perk"]);
                }
                let mut extra = String::new();
                if scrap_lowest_plane && let Some(ridx) = self.lowest_br_reserve_idx() {
                    let scrapped = self.remove_squadron_idx(ridx);
                    extra = format!("（拆解 {} 抵债）", planes::display_name(&scrapped.plane_name, true));
                }
                if hull_cost > 0.0 {
                    self.damage_active_hp(hull_cost);
                    extra = format!("（试飞战损 {:.0}%）", hull_cost * 100.0);
                }
                if !self.grant_perk(perk) {
                    return;
                }
                format!("★ 获得{}   /   {}{extra}", perk.entry().kind.name(), perk.entry().name)
            }
            EventEffect::RefillPods { gold_cost } => {
                if gold_cost > 0 {
                    self.change_gold(-i64::from(gold_cost), ["吊舱充能补货", "Pod refill"]);
                }
                let list = self.refill_all_pods();
                record_event(self, &choice);
                let names = list
                    .iter()
                    .map(|p| p.entry().name)
                    .collect::<Vec<_>>()
                    .join("、");
                format!("★ 外星地勤整备完成！已充满/补发：{names}")
            }
            EventEffect::GrantRandomPod {
                gold_cost,
                hull_cost,
                fallback_gold,
            } => {
                if gold_cost > 0 {
                    self.change_gold(-i64::from(gold_cost), ["购买神奇挂载", "Buy pod"]);
                }
                if hull_cost > 0.0 {
                    self.damage_active_hp(hull_cost);
                }
                if let Some(pod) = self.sample_perk_of_kind(crate::rewards::Kind::Pod, self.active_aircraft_idx) {
                    self.grant_perk(pod);
                    format!("★ 获得神奇挂载   /   {}！", pod.entry().name)
                } else {
                    self.change_gold(i64::from(fallback_gold), ["重复挂载折现", "Pod salvage"]);
                    format!("★ 挂载已集齐，折现军费 +{fallback_gold} G！")
                }
            }
            EventEffect::GrantGold {
                amount,
                hull_cost,
                target_reserve,
                repair_frac,
            } => {
                if hull_cost > 0.0 {
                    if target_reserve && let Some(ridx) = self.lowest_br_reserve_idx() {
                        self.damage_plane_idx(ridx, hull_cost);
                    } else {
                        self.damage_active_hp(hull_cost);
                    }
                }
                if repair_frac > 0.0 {
                    self.heal_active_hp(repair_frac);
                }
                if amount > 0 {
                    self.change_gold(i64::from(amount), ["事件赏金", "Event bounty"]);
                }
                record_event(self, &choice);
                if hull_cost > 0.0 && target_reserve {
                    "◆ 备用机探路承受擦伤，主力战机零损通过！".into()
                } else if hull_cost > 0.0 {
                    format!("◆ 险中突围：承受 {:.0}% 战损，缴获 +{amount} G！", hull_cost * 100.0)
                } else if repair_frac > 0.0 {
                    format!("★ 熟人关照：获得 +{amount} G 并修复主机 +{:.0}%！", repair_frac * 100.0)
                } else {
                    format!("★ 行动顺利：获得 +{amount} G 军费！")
                }
            }
            EventEffect::PayGoldSafe {
                gold_cost,
                cap_to_balance,
                repair_frac,
            } => {
                let paid = if cap_to_balance {
                    gold_cost.min(self.gold)
                } else {
                    gold_cost
                };
                if paid > 0 {
                    self.change_gold(-i64::from(paid), ["绕行与避风费用", "Detour fee"]);
                }
                if repair_frac > 0.0 {
                    self.heal_active_hp(repair_frac);
                }
                record_event(self, &choice);
                if repair_frac > 0.0 {
                    format!("★ 安全避险：支付 {paid} G，顺手修补主机 +{:.0}%！", repair_frac * 100.0)
                } else {
                    format!("★ 支付 {paid} G 走安全航路，全机零战损通过！")
                }
            }
            EventEffect::RepairSquadron {
                frac,
                whole_squadron,
                gold_cost,
            } => {
                if gold_cost > 0 {
                    self.change_gold(-i64::from(gold_cost), ["野战维修费用", "Field repair"]);
                }
                if whole_squadron {
                    for i in 0..self.squadron.len() {
                        if frac >= 0.99 {
                            self.squadron[i].repair_full();
                        } else {
                            self.heal_plane_idx(i, frac);
                        }
                    }
                } else if frac >= 0.99 {
                    self.active_aircraft_mut().repair_full();
                } else {
                    self.heal_active_hp(frac);
                }
                record_event(self, &choice);
                if whole_squadron {
                    format!("★ 全中队抢修完成：所有战机耐久恢复 +{:.0}%！", frac * 100.0)
                } else {
                    format!("★ 野战抢修完成：当前主机耐久恢复 +{:.0}%！", frac * 100.0)
                }
            }
            EventEffect::UpgradeActiveTier {
                hull_cost,
                full_repair_squad,
            } => {
                let tier = self.active_aircraft_mut().upgrade_full_tier();
                if full_repair_squad {
                    for ac in &mut self.squadron {
                        ac.repair_full();
                    }
                } else if hull_cost > 0.0 {
                    self.damage_active_hp(hull_cost);
                }
                record_event(self, &choice);
                let name = planes::display_name(&self.active_aircraft().plane_name, true);
                match (tier, full_repair_squad) {
                    (Some(t), true) => format!("★ 联动大修：{name} 零损晋升 T{t}，全中队耐久 100% 恢复！"),
                    (Some(t), false) => format!("◆ 仓促强改：{name} 晋升 T{t}，试车磨损 {:.0}%！", hull_cost * 100.0),
                    (None, true) => "★ 联动大修：全中队耐久 100% 恢复！".into(),
                    (None, false) => "★ 主机已满级，整备完成。".into(),
                }
            }
            EventEffect::OrganTransplant => {
                let Some(ridx) = self.lowest_br_reserve_idx() else {
                    return;
                };
                let donor = self.remove_squadron_idx(ridx);
                self.active_aircraft_mut().repair_full();
                let new_tier = self.active_aircraft_mut().upgrade_full_tier();
                record_event(self, &choice);
                let donor_zh = planes::display_name(&donor.plane_name, true);
                let main_zh = planes::display_name(&self.active_aircraft().plane_name, true);
                if let Some(t) = new_tier {
                    format!("★ 拆旧补新：拆解 {donor_zh} → {main_zh} 满血复活并免费晋升 T{t}！")
                } else {
                    format!("★ 拆旧补新：拆解 {donor_zh} → {main_zh} 满血复活至 100%！")
                }
            }
            EventEffect::SuperchargeLowestPlane { perk } => {
                let target_idx = self.lowest_br_any_idx();
                let name = planes::display_name(&self.squadron[target_idx].plane_name, true).to_string();
                if self.grant_perk_to(target_idx, perk) {
                    format!("★ 魔改小玩具：{name} 免费装配了「{}」！", perk.entry().name)
                } else {
                    self.change_gold(40, ["魔改折现", "Mod salvage"]);
                    "★ 备件折现 +40 G！".into()
                }
            }
            EventEffect::AircraftDraft {
                gold_cost,
                trade_lowest_plane,
                bonus_gold,
            } => {
                if gold_cost > 0 {
                    self.change_gold(-i64::from(gold_cost), ["黑市走私选机", "Smuggler draft"]);
                }
                let mut note = String::new();
                if trade_lowest_plane && let Some(ridx) = self.lowest_br_reserve_idx() {
                    let old = self.remove_squadron_idx(ridx);
                    note = format!("已置换 {}，", planes::display_name(&old.plane_name, true));
                }
                if bonus_gold > 0 {
                    self.change_gold(i64::from(bonus_gold), ["转场差价补贴", "Transfer bonus"]);
                }
                self.last_gold_earned = bonus_gold;
                self.roll_skirmish_tech_drops();
                record_event(self, &choice);
                self.status_banner = format!(
                    "★ 秘密转场坪：{note}可按当前已解锁等级（{}）挑选本国新机入库！",
                    planes::rank_label(self.unlocked_tech_rank, true)
                );
                self.phase = RunPhase::PostCombatReward;
                return;
            }
            EventEffect::MysteryCrate {
                perk,
                gold_cost,
                refund_gold,
            } => {
                self.change_gold(-i64::from(gold_cost), ["盲盒开箱", "Smuggler crate"]);
                let won = self.rand_f32() < 0.70 && self.can_take(perk);
                if won && self.grant_perk(perk) {
                    format!("★ 盲盒大爆！开出「{}」！", perk.entry().name)
                } else {
                    self.change_gold(i64::from(refund_gold), ["盲盒保底退赔", "Crate salvage"]);
                    self.heal_active_hp(0.25);
                    record_event(self, &choice);
                    format!("◆ 开出破损零件箱：变卖保底退回 +{refund_gold} G，并修补主机 +25%！")
                }
            }
            EventEffect::JamAceEscort {
                gold_cost,
                reserve_wear,
            } => {
                if gold_cost > 0 {
                    self.change_gold(-i64::from(gold_cost), ["情报/佯动经费", "Intel / decoy"]);
                }
                if reserve_wear > 0.0 && let Some(ridx) = self.lowest_br_reserve_idx() {
                    self.damage_plane_idx(ridx, reserve_wear);
                }
                self.jammed_escort = true;
                record_event(self, &choice);
                "★ 情报/佯动得手！下一场王牌战将少一架护航敌机！".into()
            }
            EventEffect::MissileDeterrence { bonus_gold } => {
                if !self.consume_owned_pod(crate::rewards::Perk::Missile) {
                    return;
                }
                for ac in &mut self.squadron {
                    ac.repair_full();
                }
                self.change_gold(i64::from(bonus_gold), ["轰炸机编队重谢", "Bomber gratitude"]);
                record_event(self, &choice);
                format!("★ 超时空导弹一发吓退敌军！友军轰炸机重谢全队修满 100% + {bonus_gold} G！")
            }
            EventEffect::LeaveQuietly => "★ 静默脱离空域，全中队零战损继续推进。".into(),
            EventEffect::TriggerSpecialCombat {
                kind,
                bonus_gold,
                reward_perk,
                random_pod,
                full_repair_squad,
                jam_escort,
            } => {
                let col = self.current_col();
                let base = if col <= 3 { 100 } else if col <= 6 { 120 } else { 140 };
                let mut enc = build_skirmish_encounter(self.pick_unseen_variant(base, 4), col);
                self.seen_variants.push(enc.variant_id);
                self.objective = Objective::Sweep;
                self.last_skirmish = Some(self.objective);
                match kind {
                    SpecialCombatKind::ConvoyRaid => {
                        enc.title_zh = format!("◆ 运宝编队截击 · {}", enc.title_zh);
                        enc.title_ascii = format!("CONVOY RAID: {}", enc.title_ascii);
                        let p_name = reward_perk.map_or("特殊道具", |p| p.entry().name);
                        enc.subtitle_zh = format!("击落护航敌机即可夺取「{p_name}」与 +{bonus_gold} G 赏金！");
                        enc.subtitle_ascii = format!("Win to seize {p_name} + {bonus_gold} G!");
                    }
                    SpecialCombatKind::RadioAmbush => {
                        enc.title_zh = format!("▲ 强攻电台守军 · {}", enc.title_zh);
                        enc.title_ascii = format!("RADIO ASSAULT: {}", enc.title_ascii);
                        enc.subtitle_zh = "击破守军可阻断下一场王牌护航，并额外缴获 1 件神奇挂载！".into();
                        enc.subtitle_ascii = "Win to ground one ace escort and claim a bonus pod!".into();
                    }
                    SpecialCombatKind::BomberRescue => {
                        enc.title_zh = format!("★ 救援友军轰炸机 · {}", enc.title_zh);
                        enc.title_ascii = format!("BOMBER RESCUE: {}", enc.title_ascii);
                        enc.subtitle_zh = format!("击退拦截敌机，友军将全中队免费满修并重谢 +{bonus_gold} G！");
                        enc.subtitle_ascii = format!("Win for full squadron repair + {bonus_gold} G!");
                    }
                }
                enc.bonus_gold_on_win = bonus_gold;
                self.pending_combat_spoils = Some(SpecialCombatSpoils {
                    kind,
                    reward_perk,
                    random_pod,
                    full_repair_squad,
                    jam_escort,
                });
                self.enter_briefing_with_encounter(enc);
                return;
            }
        };

        self.return_to_route_map(banner);
    }

    // ------------------------------------------------------------------------
    // Combat Victory Resolution (NO Free Repair! Gold + 3 Nation Plane Drops!)
    // ------------------------------------------------------------------------

    /// Each flight has a stable preview. Looking at an alternative never consumes RNG.
    pub fn preview_sortie(&self, id: usize) -> Option<(Objective, ActiveEncounter)> {
        let node = self.map.nodes.get(id)?;
        let col = node.col;
        let mut rng = Lcg::new(self.seed ^ (col as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03));
        let lane = self.map.columns[col].iter().position(|&i| i == id)?;
        let (base, variant_count, objective) = match node.tier {
            RoomTier::Skirmish => {
                let shift = if col == 0 { 0 } else { rng.usize_below(3) };
                let goals = [Objective::Intercept, Objective::Breakaway, Objective::Sweep];
                let mut goal = goals[(lane + shift) % goals.len()];
                if self.last_skirmish == Some(goal) {
                    // Prefer a fresh objective without duplicating another patrol in this layer.
                    let used = |g| self.map.columns[col].iter().enumerate().any(|(i, &other)|
                        i != lane && self.map.nodes[other].tier == RoomTier::Skirmish
                        && goals[(i + shift) % goals.len()] == g);
                    goal = goals.into_iter().find(|&g| g != goal && !used(g)).unwrap_or(goal);
                }
                (if col <= 3 { 100 } else if col <= 6 { 120 } else { 140 }, 4, goal)
            }
            RoomTier::MiniBoss => (if col <= 4 { 200 } else { 220 }, 4, Objective::Sweep),
            RoomTier::BigBoss => (BERLIN_BASE_ID, BERLIN_FLIGHTS.len(), Objective::Sweep),
            _ => return None,
        };
        let available: Vec<usize> = (0..variant_count)
            .filter(|i| !self.seen_variants.contains(&(base + *i as u32)))
            .collect();
        let variant = if available.is_empty() {
            (rng.usize_below(variant_count) + lane) % variant_count
        } else {
            available[(rng.usize_below(available.len()) + lane) % available.len()]
        };
        let mut encounter = match node.tier {
            RoomTier::Skirmish => build_skirmish_encounter(variant, col),
            RoomTier::MiniBoss => build_miniboss_encounter(variant, col),
            _ => build_bigboss_encounter(variant),
        };
        if node.tier == RoomTier::Skirmish {
            let side = if rng.usize_below(2) == 0 { 1.0 } else { -1.0 };
            let spread = 250.0 + rng.next_f32() * 380.0;
            match objective {
                Objective::Intercept => {
                    encounter.enemies[0].lateral_m = side * spread;
                    encounter.enemies[1].lateral_m = -side * spread;
                    encounter.enemies[1].stagger_m *= 0.65;
                }
                Objective::Breakaway => {
                    encounter.enemies[0].alt_offset_m -= 380.0;
                    encounter.enemies[1].lateral_m = side * (spread + 480.0);
                    encounter.enemies[1].stagger_m = 650.0;
                    encounter.bonus_gold_on_win += 15;
                }
                Objective::Sweep => {
                    encounter.enemies[1].alt_offset_m += 430.0;
                    encounter.enemies[1].lateral_m = -side * spread;
                    encounter.bonus_gold_on_win += 35;
                }
            }
        }
        if self.jammed_escort && node.tier == RoomTier::MiniBoss && encounter.enemies.len() > 1 {
            encounter.enemies.pop();
            encounter.subtitle_zh = "电台已被压制，敌方护航机未能起飞。".into();
            encounter.subtitle_ascii = "Radio jammed. The escort is grounded.".into();
        }
        Some((objective, encounter))
    }

    /// A one-press, normal campaign start. Keep custom planning available.
    pub fn quick_sortie(&mut self, plane: String, seed: u64) {
        self.start_fresh_run(plane, seed, RunPhase::OpeningEvent);
        self.apply_event_choice(0);
        self.enter_map_node(self.map.columns[0][0]);
        self.launch_from_briefing();
    }

    fn pick_unseen_variant(&mut self, base_id: u32, count: usize) -> usize {
        let unseen: Vec<usize> = (0..count)
            .filter(|&i| !self.seen_variants.contains(&(base_id + i as u32)))
            .collect();
        if !unseen.is_empty() {
            unseen[self.rand_usize(unseen.len())]
        } else {
            self.rand_usize(count)
        }
    }

    /// Called when ALL enemies in the current combat room are neutralized.
    /// - Preserves EXACT surviving damage into the sortie aircraft (except Alloy / Quartermaster perks).
    /// - Awards random Gold + 3 same-nation aircraft drops + any event special-combat spoils!
    pub fn on_room_cleared(
        &mut self,
        player_ac: &Aircraft,
        player_dmg: &DamageModel,
        kills_this_room: u32,
    ) {
        self.kills += kills_this_room;
        self.rooms_cleared += 1;
        self.inventory.hired = false;
        self.inventory.stop = 0.;
        self.inventory.chaff_blind = 0.;
        self.inventory.combat_toast_timer = 0.;
        self.finish_pod(player_ac);
        self.buffs.consume_one_room_modifiers();
        self.mark_current_node_cleared();

        // Persist EXACT surviving normalized integrity on this sortie aircraft (NO free post-combat repair!)
        let mut fracs = [1.0_f32; AircraftPart::ALL.len()];
        let mut any_damaged = false;
        for (i, part) in AircraftPart::ALL.iter().enumerate() {
            let max_h = player_dmg.part(*part).max_health.max(1.0);
            let frac = (player_dmg.part(*part).health / max_h).clamp(0.14, 1.0);
            if frac < 0.995 {
                any_damaged = true;
            }
            fracs[i] = frac;
        }
        {
            let ac = self.active_aircraft_mut();
            ac.kills += kills_this_room;
            ac.part_integrity = if any_damaged { Some(fracs) } else { None };
        }

        // Memory Alloy airframe mod: automatically heals +45% after every victorious sortie!
        if self.active_aircraft().loadout.mods.contains(&crate::rewards::Perk::Alloy) {
            self.heal_active_hp(0.45);
        }
        // Crew Chief (Quartermaster) pilot: automatically repairs entire hangar by +30% after victory!
        if self.has_quartermaster() {
            for i in 0..self.squadron.len() {
                self.heal_plane_idx(i, 0.30);
            }
        }

        let (tier, bonus_gold) = self
            .active_encounter
            .as_ref()
            .map(|e| (e.tier, e.bonus_gold_on_win))
            .unwrap_or((RoomTier::Skirmish, 0));

        if self.current_node.is_some_and(|id| self.radio_stop(&self.map.nodes[id])) {
            self.jammed_escort = true;
        }

        // Apply concrete spoils from event-triggered special combats (Convoy / Radio / Bomber Rescue)!
        if let Some(spoils) = self.pending_combat_spoils.take() {
            if spoils.jam_escort {
                self.jammed_escort = true;
            }
            if spoils.full_repair_squad {
                for ac in &mut self.squadron {
                    ac.repair_full();
                }
                self.inventory.history.push(Award::SpecialSpoils {
                    title_zh: "轰炸机编队重谢".into(),
                    title_ascii: "Bomber rescue reward".into(),
                    detail_zh: "全中队耐久已 100% 修复".into(),
                    detail_ascii: "Entire squadron repaired to 100%".into(),
                });
            }
            if let Some(perk) = spoils.reward_perk {
                if !self.grant_perk(perk) {
                    self.change_gold(60, ["重复战利品折现", "Duplicate spoils"]);
                }
            } else if spoils.random_pod {
                if let Some(pod) = self.sample_perk_of_kind(crate::rewards::Kind::Pod, self.active_aircraft_idx) {
                    self.grant_perk(pod);
                } else {
                    self.change_gold(50, ["多余挂载折现", "Extra pod salvage"]);
                }
            }
        }

        if tier == RoomTier::BigBoss {
            self.phase = RunPhase::RunVictory;
            return;
        }

        let is_miniboss = tier == RoomTier::MiniBoss;
        if is_miniboss {
            self.mini_bosses_defeated += 1;
        }

        let base_gold = if is_miniboss {
            95 + self.rand_usize(46) as u32
        } else {
            42 + self.rand_usize(26) as u32
        };
        let earned = (base_gold + bonus_gold) *
            if self.inventory.pilot == Some(crate::rewards::Perk::Bvvd) { 5 } else { 1 };
        self.last_gold_earned = earned;
        self.change_gold(i64::from(earned), ["战斗胜利", "Victory pay"]);

        if is_miniboss {
            self.grant_miniboss_tech_line_plane();
        } else {
            self.roll_skirmish_tech_drops();
        }
        self.phase = RunPhase::PostCombatReward;
    }

    fn heal_plane_idx(&mut self, idx: usize, frac: f32) {
        let Some(ac) = self.squadron.get_mut(idx) else { return; };
        if let Some(ref mut fracs) = ac.part_integrity {
            let mut all_full = true;
            for f in fracs.iter_mut() {
                *f = (*f + frac).min(1.0);
                if *f < 0.995 {
                    all_full = false;
                }
            }
            if all_full {
                ac.part_integrity = None;
            }
        }
    }

    fn damage_plane_idx(&mut self, idx: usize, frac: f32) {
        let Some(ac) = self.squadron.get_mut(idx) else { return; };
        let arr = ac
            .part_integrity
            .get_or_insert([1.0; AircraftPart::ALL.len()]);
        for &part in &AircraftPart::AIRFRAME {
            let i = part.index();
            arr[i] = (arr[i] - frac).max(0.25);
        }
    }

    fn heal_active_hp(&mut self, frac: f32) {
        let idx = self.active_aircraft_idx.min(self.squadron.len().saturating_sub(1));
        self.heal_plane_idx(idx, frac);
    }

    fn damage_active_hp(&mut self, frac: f32) {
        let idx = self.active_aircraft_idx.min(self.squadron.len().saturating_sub(1));
        self.damage_plane_idx(idx, frac);
    }

    fn mark_current_node_cleared(&mut self) {
        if let Some(id) = self.current_node {
            if let Some(node) = self.map.nodes.get_mut(id) {
                node.cleared = true;
            }
        }
    }

    fn return_to_route_map(&mut self, banner: String) {
        self.pending_reward = None;
        self.status_banner = banner;
        let next = self.reachable_nodes();
        self.selected_node = next.first().copied();
        self.phase = RunPhase::RouteMap;
        self.pending_hangar_refresh = true;
    }

    // ========================================================================
    // 12 Redesigned European Theater Events (Zero Weird Buffs · High Agency)
    // ========================================================================

    fn build_random_event(&mut self, variant: usize, col: usize) -> ActiveEvent {
        use crate::rewards::{Kind, Perk};
        let nat_zh = planes::nation_short_zh(self.nation);
        let reserve_info = self.lowest_br_reserve_idx().map(|i| {
            let ac = &self.squadron[i];
            (
                planes::display_name(&ac.plane_name, true).to_string(),
                ac.plane_name.clone(),
                ac.br(),
            )
        });
        let lowest_any_idx = self.lowest_br_any_idx();
        let lowest_any_zh = planes::display_name(&self.squadron[lowest_any_idx].plane_name, true).to_string();
        let lowest_any_en = self.squadron[lowest_any_idx].plane_name.clone();
        let active_zh = planes::display_name(&self.active_aircraft().plane_name, true).to_string();
        let active_en = self.active_aircraft().plane_name.clone();

        match variant % 12 {
            // 0: Secret Black-Tech Proving Ground — trade gold, reserve plane, or hull for a perk!
            0 => {
                let featured = self.sample_any_unowned_perk();
                let mut choices = Vec::new();
                if let Some(perk) = featured {
                    let e = perk.entry();
                    choices.push(EventChoice {
                        title_zh: format!("花 65 G 买下「{}」", e.name),
                        title_ascii: format!("Buy {} (65 G)", e.en),
                        effect_zh: format!("支付 65 G，直接装备：{}", e.summary),
                        effect_ascii: format!("-65 G | Gain {}: {}", e.en, e.english),
                        flavor_zh: "明码标价，童叟无欺的黑科技保险。".into(),
                        is_risky: false,
                        is_blue: false,
                        effect: EventEffect::AcquirePerk {
                            perk,
                            gold_cost: 65,
                            hull_cost: 0.0,
                            scrap_lowest_plane: false,
                        },
                    });
                    if let Some((rzh, ren, rbr)) = &reserve_info {
                        choices.push(EventChoice {
                            title_zh: format!("拆解 {rzh} (BR {rbr:.1}) 免费换取"),
                            title_ascii: format!("Scrap {ren} (BR {rbr:.1}) for {}", e.en),
                            effect_zh: format!("拆毁最低权重备用机抵债，免费带走「{}」", e.name),
                            effect_ascii: format!("Dismantle {ren} to claim {} free", e.en),
                            flavor_zh: "把抽歪的小玩具直接变成救命底牌！".into(),
                            is_risky: false,
                            is_blue: true,
                            effect: EventEffect::AcquirePerk {
                                perk,
                                gold_cost: 0,
                                hull_cost: 0.0,
                                scrap_lowest_plane: true,
                            },
                        });
                    }
                    choices.push(EventChoice {
                        title_zh: format!("充当免费试飞员（承受 22% 战损）"),
                        title_ascii: format!("Test-fly {} (-22% hull)", e.en),
                        effect_zh: format!("{active_zh} 承受 22% 试飞损伤，免费带走「{}」", e.name),
                        effect_ascii: format!("{active_en} takes 22% wear to claim {} free", e.en),
                        flavor_zh: "只要机身还没散架，保险就值回票价。".into(),
                        is_risky: true,
                        is_blue: false,
                        effect: EventEffect::AcquirePerk {
                            perk,
                            gold_cost: 0,
                            hull_cost: 0.22,
                            scrap_lowest_plane: false,
                        },
                    });
                }
                choices.push(EventChoice {
                    title_zh: "婉拒试验并收下封口费 (+20 G)".into(),
                    title_ascii: "Decline & take hush money (+20 G)".into(),
                    effect_zh: "零风险离开试验场，获得 +20 G 军费".into(),
                    effect_ascii: "Safe exit | +20 G".into(),
                    flavor_zh: "牛顿的棺材板今天还是先按住吧。".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::GrantGold { amount: 20, hull_cost: 0.0, target_reserve: false, repair_frac: 0.0 },
                });
                ActiveEvent {
                    event_id: 500,
                    tone: EventTone::Mixed,
                    title_zh: "秘密黑科技试验场".into(),
                    title_ascii: "Secret Black-Tech Proving Ground".into(),
                    narrative_zh: "山谷停机坪里藏着一群疯子工程师，正举着违背 1943 年常识的神奇改装朝你招手。".into(),
                    narrative_ascii: "Eccentric engineers in a hidden valley offer impossible wartime tech for a price.".into(),
                    choices,
                }
            }
            // 1: "Not From 1943" Ordnance Supply Truck — refill/reissue spent pods or buy a new pod!
            1 => {
                let featured_pod = self.sample_perk_of_kind(Kind::Pod, self.active_aircraft_idx);
                let mut choices = Vec::new();
                if self.can_refill_any_pod() {
                    choices.push(EventChoice {
                        title_zh: "外星地勤满额充能 / 补发耗尽吊舱 (35 G)".into(),
                        title_ascii: "Refill & re-issue spent pods (35 G)".into(),
                        effect_zh: "支付 35 G，将所有消耗型吊舱充满，并补回最近用光的吊舱！".into(),
                        effect_ascii: "-35 G | Top up all pods and re-issue last expended pod!".into(),
                        flavor_zh: "I 立场、火箭巢、AIM-9M 统统满血复活！".into(),
                        is_risky: false,
                        is_blue: true,
                        effect: EventEffect::RefillPods { gold_cost: 35 },
                    });
                }
                if let Some(pod) = featured_pod {
                    let e = pod.entry();
                    choices.push(EventChoice {
                        title_zh: format!("购入机腹挂载「{}」(55 G)", e.name),
                        title_ascii: format!("Buy ventral pod: {} (55 G)", e.en),
                        effect_zh: format!("支付 55 G，直接安装/入架：{}", e.summary),
                        effect_ascii: format!("-55 G | Gain {}: {}", e.en, e.english),
                        flavor_zh: "机腹挂载可随时在机库转挂给任意战机！".into(),
                        is_risky: false,
                        is_blue: false,
                        effect: EventEffect::AcquirePerk {
                            perk: pod,
                            gold_cost: 55,
                            hull_cost: 0.0,
                            scrap_lowest_plane: false,
                        },
                    });
                }
                choices.push(EventChoice {
                    title_zh: format!("请车队顺手抢修 {active_zh} (+45%)"),
                    title_ascii: format!("Field-repair {active_en} (+45%)"),
                    effect_zh: "免费将当前座机耐久恢复 +45%".into(),
                    effect_ascii: "Free +45% repair on active aircraft".into(),
                    flavor_zh: "连扳手都是钛合金的，修得飞快。".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::RepairSquadron { frac: 0.45, whole_squadron: false, gold_cost: 0 },
                });
                choices.push(EventChoice {
                    title_zh: "搜刮备件箱折现 (+30 G)".into(),
                    title_ascii: "Salvage spare crates (+30 G)".into(),
                    effect_zh: "零风险拿走 +30 G 军费".into(),
                    effect_ascii: "Safe +30 G".into(),
                    flavor_zh: "装满钞票去黑市同样稳妥。".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::GrantGold { amount: 30, hull_cost: 0.0, target_reserve: false, repair_frac: 0.0 },
                });
                ActiveEvent {
                    event_id: 501,
                    tone: EventTone::Positive,
                    title_zh: "“1943 不该存在”的军械补给车".into(),
                    title_ascii: "Anachronistic Ordnance Truck".into(),
                    narrative_zh: "野战跑道旁停着一辆贴满核警告标语的神秘卡车，专门维护和倒卖不合时宜的机腹挂载。".into(),
                    narrative_ascii: "A suspicious truck draped in warning decals services and sells out-of-era ventral pods.".into(),
                    choices,
                }
            }
            // 2: Ace Pilots' Tavern — recruit a showcased Pilot, buy Ace intel, or VIP blue option!
            2 => {
                let featured_pilot = self.sample_perk_of_kind(Kind::Pilot, self.active_aircraft_idx);
                let mut choices = Vec::new();
                if let Some(pilot) = featured_pilot {
                    let e = pilot.entry();
                    choices.push(EventChoice {
                        title_zh: format!("高薪雇佣「{}」(75 G)", e.name),
                        title_ascii: format!("Hire {} (75 G)", e.en),
                        effect_zh: format!("支付 75 G 替换现役驾驶员：{}", e.summary),
                        effect_ascii: format!("-75 G | Hire {}: {}", e.en, e.english),
                        flavor_zh: "神奇驾驶员随玩家换机生效，整局兜底！".into(),
                        is_risky: false,
                        is_blue: false,
                        effect: EventEffect::AcquirePerk {
                            perk: pilot,
                            gold_cost: 75,
                            hull_cost: 0.0,
                            scrap_lowest_plane: false,
                        },
                    });
                    choices.push(EventChoice {
                        title_zh: format!("空中切磋赢取「{}」认可（战损 20%）", e.name),
                        title_ascii: format!("Spar to recruit {} (-20% hull)", e.en),
                        effect_zh: format!("{active_zh} 承受 20% 演习损耗，免费招募「{}」", e.name),
                        effect_ascii: format!("{active_en} takes 20% wear to recruit {} free", e.en),
                        flavor_zh: "用真本事把王牌请进座舱！".into(),
                        is_risky: true,
                        is_blue: false,
                        effect: EventEffect::AcquirePerk {
                            perk: pilot,
                            gold_cost: 0,
                            hull_cost: 0.20,
                            scrap_lowest_plane: false,
                        },
                    });
                }
                choices.push(EventChoice {
                    title_zh: "向酒保打听王牌动向 (25 G)".into(),
                    title_ascii: "Buy ace flight intel (25 G)".into(),
                    effect_zh: "支付 25 G，下一场王牌战直接少一架敌方护航机！".into(),
                    effect_ascii: "-25 G | Ground one escort at the next ace encounter!".into(),
                    flavor_zh: "提前截断王牌护航，大大降低翻车率。".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::JamAceEscort { gold_cost: 25, reserve_wear: 0.0 },
                });
                if matches!(self.inventory.pilot, Some(Perk::Bvvd | Perk::Mavrick)) {
                    let who = self.inventory.pilot.unwrap().entry().name;
                    choices.push(EventChoice {
                        title_zh: format!("【{who} 刷脸】白嫖酒馆赞助 (+65 G + 修机 35%)"),
                        title_ascii: format!("[VIP] Claim tavern sponsorship (+65 G & +35% repair)"),
                        effect_zh: "凭大名震场，零代价白拿 +65 G 并顺手修补主机 +35%！".into(),
                        effect_ascii: "Zero cost | +65 G and +35% active aircraft repair!".into(),
                        flavor_zh: "全场飞行员起立敬礼并塞来一袋军费！".into(),
                        is_risky: false,
                        is_blue: true,
                        effect: EventEffect::GrantGold { amount: 65, hull_cost: 0.0, target_reserve: false, repair_frac: 0.35 },
                    });
                } else {
                    choices.push(EventChoice {
                        title_zh: "喝完一杯顺手摸走桌底零钱 (+20 G)".into(),
                        title_ascii: "Finish a drink & leave (+20 G)".into(),
                        effect_zh: "零风险离开酒馆，获得 +20 G".into(),
                        effect_ascii: "Safe exit | +20 G".into(),
                        flavor_zh: "留得青山在，不怕没酒喝。".into(),
                        is_risky: false,
                        is_blue: false,
                        effect: EventEffect::GrantGold { amount: 20, hull_cost: 0.0, target_reserve: false, repair_frac: 0.0 },
                    });
                }
                ActiveEvent {
                    event_id: 502,
                    tone: EventTone::Positive,
                    title_zh: "战地奇人酒馆".into(),
                    title_ascii: "Ace Pilots' Tavern".into(),
                    narrative_zh: "防空洞改装的战地酒馆里烟雾缭绕，角落坐着几位画风明显不太对劲的王牌飞行员。".into(),
                    narrative_ascii: "A smoke-filled dugout tavern hosts eccentric ace aviators and black-market intel.".into(),
                    choices,
                }
            }
            // 3: Frontline Organ-Transplant Chop Shop — turn 1.0 toys into real power!
            3 => {
                let mut choices = Vec::new();
                if let Some((rzh, ren, rbr)) = &reserve_info {
                    choices.push(EventChoice {
                        title_zh: format!("器官移植：拆 {rzh} (BR {rbr:.1}) 补强主力"),
                        title_ascii: format!("Organ transplant: scrap {ren} to boost main"),
                        effect_zh: format!("拆毁 {rzh} → {active_zh} 立刻满修 100% 且免费升 1 整级改装！"),
                        effect_ascii: format!("Dismantle {ren} -> 100% repair & +1 full tier on {active_en}!"),
                        flavor_zh: "彻底消化抽歪的 1.0 小玩具，让主力起飞！".into(),
                        is_risky: false,
                        is_blue: true,
                        effect: EventEffect::OrganTransplant,
                    });
                }
                if let Some(mod_perk) = self.sample_perk_of_kind(Kind::Airframe, lowest_any_idx) {
                    let e = mod_perk.entry();
                    choices.push(EventChoice {
                        title_zh: format!("魔改 {lowest_any_zh}：免费装「{}」", e.name),
                        title_ascii: format!("Supercharge {lowest_any_en} with {}", e.en),
                        effect_zh: format!("免费给最低权重战机装配机体改装：{}", e.summary),
                        effect_ascii: format!("Install {} free on {lowest_any_en}: {}", e.en, e.english),
                        flavor_zh: "谁说 1.0 小玩具不能当王牌神车？".into(),
                        is_risky: false,
                        is_blue: false,
                        effect: EventEffect::SuperchargeLowestPlane { perk: mod_perk },
                    });
                }
                choices.push(EventChoice {
                    title_zh: "花 35 G 全中队统一大修 (+50%)".into(),
                    title_ascii: "Squadron-wide repair (+50% all, 35 G)".into(),
                    effect_zh: "支付 35 G，机库内所有战机耐久统一恢复 +50%".into(),
                    effect_ascii: "-35 G | Repair every aircraft in hangar by +50%".into(),
                    flavor_zh: "主力备用一起修，后路稳如泰山。".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::RepairSquadron { frac: 0.50, whole_squadron: true, gold_cost: 35 },
                });
                choices.push(EventChoice {
                    title_zh: "顺手打包废铝卖钱 (+40 G)".into(),
                    title_ascii: "Scavenge scrap metal (+40 G)".into(),
                    effect_zh: "零成本带走 +40 G 军费".into(),
                    effect_ascii: "Safe +40 G".into(),
                    flavor_zh: "战时铝材比黄金还紧俏。".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::GrantGold { amount: 40, hull_cost: 0.0, target_reserve: false, repair_frac: 0.0 },
                });
                ActiveEvent {
                    event_id: 503,
                    tone: EventTone::Positive,
                    title_zh: "前线器官移植拆车厂".into(),
                    title_ascii: "Frontline Salvage & Chop Shop".into(),
                    narrative_zh: "地勤老头盯着你机库里吃灰的旧飞机两眼放光：“拆了它给主力换零件，还是把它魔改成怪物？”".into(),
                    narrative_ascii: "A veteran salvage master eyes your older planes: strip one to supercharge your flagship, or hot-rod it!".into(),
                    choices,
                }
            }
            // 4: Secret Transfer Smuggler Strip — reroll/upgrade aircraft collection!
            4 => {
                let mut choices = Vec::new();
                if let Some((rzh, ren, rbr)) = &reserve_info {
                    choices.push(EventChoice {
                        title_zh: format!("以旧换新：交出 {rzh} (BR {rbr:.1}) 重新选机"),
                        title_ascii: format!("Trade in {ren} (BR {rbr:.1}) for a fresh draft"),
                        effect_zh: format!("交出 {rzh}，立刻开启一次【{nat_zh}】选机并获补贴 +25 G！"),
                        effect_ascii: format!("Trade {ren} for a same-nation fighter draft + 25 G!"),
                        flavor_zh: "把低阶小玩具现场置换成高战力新机！".into(),
                        is_risky: false,
                        is_blue: true,
                        effect: EventEffect::AircraftDraft { gold_cost: 0, trade_lowest_plane: true, bonus_gold: 25 },
                    });
                }
                choices.push(EventChoice {
                    title_zh: format!("花 45 G 私购一次【{nat_zh}】选机"),
                    title_ascii: "Pay 45 G for a smuggled fighter draft".into(),
                    effect_zh: "支付 45 G，按当前已解锁科技树等级立刻挑选新机入库".into(),
                    effect_ascii: "-45 G | Pick an unlocked-rank same-nation fighter".into(),
                    flavor_zh: "多一架满血备用机就是多一份保险！".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::AircraftDraft { gold_cost: 45, trade_lowest_plane: false, bonus_gold: 0 },
                });
                choices.push(EventChoice {
                    title_zh: "只要转场军费箱 (+70 G)".into(),
                    title_ascii: "Take the transfer war chest (+70 G)".into(),
                    effect_zh: "不换飞机，直接带走 +70 G 军费".into(),
                    effect_ascii: "Safe +70 G".into(),
                    flavor_zh: "留着钱进黑市买神器更香！".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::GrantGold { amount: 70, hull_cost: 0.0, target_reserve: false, repair_frac: 0.0 },
                });
                ActiveEvent {
                    event_id: 504,
                    tone: EventTone::Positive,
                    title_zh: format!("【{nat_zh}】秘密转场走私坪"),
                    title_ascii: format!("Secret {nat_zh} Transfer Airstrip"),
                    narrative_zh: format!("伪装网下停着几架尚未分配前线的【{nat_zh}】新机，地勤头子压低声音问你要不要做笔私下交易。"),
                    narrative_ascii: "Freshly delivered fighters hide under camouflage netting; the quartermaster is open to off-book deals.".into(),
                    choices,
                }
            }
            // 5: Heavy Field Maintenance Bay — free repair vs blood-for-tier upgrade + Engineer/Quartermaster Blue!
            5 => {
                let mut choices = Vec::new();
                let multi = self.squadron.len() > 1;
                choices.push(EventChoice {
                    title_zh: if multi { "全中队免费抢修 (+45%)".into() } else { format!("{active_zh} 免费修满 100%") },
                    title_ascii: if multi { "Free squadron repair (+45% all)".into() } else { "Free 100% airframe overhaul".into() },
                    effect_zh: if multi { "免费将机库所有战机耐久恢复 +45%".into() } else { "当前座机耐久与飞行员状态立刻恢复 100%".into() },
                    effect_ascii: if multi { "Free +45% repair across all planes".into() } else { "Restore active aircraft to 100%".into() },
                    flavor_zh: "省下进维修机库的机会，稳健推进。".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::RepairSquadron { frac: if multi { 0.45 } else { 1.0 }, whole_squadron: multi, gold_cost: 0 },
                });
                if self.active_aircraft().can_upgrade_tier() {
                    choices.push(EventChoice {
                        title_zh: format!("带伤强改：{active_zh} 免费升 1 整级（磨损 18%）"),
                        title_ascii: format!("Rush +1 full tier on {active_en} (-18% wear)"),
                        effect_zh: "立刻升一整级战雷改装，但仓促试车带来 18% 结构磨损".into(),
                        effect_ascii: "+1 full modification tier | Cost: 18% active hull wear".into(),
                        flavor_zh: "用血量换实打实的整级硬实力！".into(),
                        is_risky: true,
                        is_blue: false,
                        effect: EventEffect::UpgradeActiveTier { hull_cost: 0.18, full_repair_squad: false },
                    });
                }
                if matches!(self.inventory.pilot, Some(Perk::Engineer | Perk::Quartermaster)) {
                    let who = self.inventory.pilot.unwrap().entry().name;
                    choices.push(EventChoice {
                        title_zh: format!("【{who} 亲自操刀】零损升 1 整级 + 全队修满！"),
                        title_ascii: "[Master Mechanic] Free +1 tier & 100% squadron repair!".into(),
                        effect_zh: "主力无磨损直接升一整级改装，同时全机库战机恢复 100% 耐久！".into(),
                        effect_ascii: "Zero wear +1 tier on active plane AND 100% repair for all planes!".into(),
                        flavor_zh: "专业人士出手，连一颗螺丝都没多剩！".into(),
                        is_risky: false,
                        is_blue: true,
                        effect: EventEffect::UpgradeActiveTier { hull_cost: 0.0, full_repair_squad: true },
                    });
                } else if !self.active_aircraft().can_upgrade_tier() {
                    choices.push(EventChoice {
                        title_zh: "折价收走剩余航材 (+45 G)".into(),
                        title_ascii: "Cash out spare parts (+45 G)".into(),
                        effect_zh: "主机已完全体，带走 +45 G 备件费".into(),
                        effect_ascii: "Safe +45 G".into(),
                        flavor_zh: "满改王牌当然直接拿钱走人。".into(),
                        is_risky: false,
                        is_blue: false,
                        effect: EventEffect::GrantGold { amount: 45, hull_cost: 0.0, target_reserve: false, repair_frac: 0.0 },
                    });
                }
                ActiveEvent {
                    event_id: 505,
                    tone: EventTone::Positive,
                    title_zh: "战地重修工坊".into(),
                    title_ascii: "Heavy Field Maintenance Bay".into(),
                    narrative_zh: "友军重型维修连刚遭轰炸，只剩一套完整工装。修好机身，还是冒险硬塞一套整级改装？".into(),
                    narrative_ascii: "A bombed-out field workshop has enough rigging left for either repairs or a rushed tier upgrade.".into(),
                    choices,
                }
            }
            // 6: Intercept Enemy Treasure Convoy — fight an ambush to win a showcased Perk + 50G!
            6 => {
                let featured = self.sample_any_unowned_perk();
                let mut choices = Vec::new();
                if let Some(perk) = featured {
                    let e = perk.entry();
                    choices.push(EventChoice {
                        title_zh: format!("强行俯冲抢货！打赢必得「{}」+ 50 G", e.name),
                        title_ascii: format!("Dive & raid convoy! Win {} + 50 G", e.en),
                        effect_zh: format!("立刻触发护航拦截战！获胜除常规战利品外，必得「{}」+ 50 G！", e.name),
                        effect_ascii: format!("Fight escort! Win for {} + 50 G + regular spoils!", e.en),
                        flavor_zh: "真刀真枪把黑科技保险从敌军手里抢下来！".into(),
                        is_risky: true,
                        is_blue: false,
                        effect: EventEffect::TriggerSpecialCombat {
                            kind: SpecialCombatKind::ConvoyRaid,
                            bonus_gold: 50,
                            reward_perk: Some(perk),
                            random_pod: false,
                            full_repair_squad: false,
                            jam_escort: false,
                        },
                    });
                } else {
                    choices.push(EventChoice {
                        title_zh: "强行俯冲截货！打赢额外赏金 +110 G".into(),
                        title_ascii: "Dive & raid convoy! Win +110 G bonus".into(),
                        effect_zh: "立刻触发空战，获胜除常规战利品外额外拿 +110 G！".into(),
                        effect_ascii: "Fight escort for +110 bonus Gold + regular spoils!".into(),
                        flavor_zh: "财大气粗，硬抢军费！".into(),
                        is_risky: true,
                        is_blue: false,
                        effect: EventEffect::TriggerSpecialCombat {
                            kind: SpecialCombatKind::ConvoyRaid,
                            bonus_gold: 110,
                            reward_perk: None,
                            random_pod: false,
                            full_repair_squad: false,
                            jam_escort: false,
                        },
                    });
                }
                choices.push(EventChoice {
                    title_zh: "高空尾随通报坐标 (+35 G)".into(),
                    title_ascii: "Shadow from altitude & report (+35 G)".into(),
                    effect_zh: "不交战零风险通过，领取侦察赏金 +35 G".into(),
                    effect_ascii: "No combat | Safe +35 G recon pay".into(),
                    flavor_zh: "保存机体耐久留给后面的王牌战。".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::GrantGold { amount: 35, hull_cost: 0.0, target_reserve: false, repair_frac: 0.0 },
                });
                ActiveEvent {
                    event_id: 506,
                    tone: EventTone::Mixed,
                    title_zh: "截击敌军秘密运宝编队".into(),
                    title_ascii: "Enemy Black-Tech Escort Convoy".into(),
                    narrative_zh: "低云下掠过一支护航严密的敌军秘密小队，情报显示他们正押运一件稀有的黑科技装置！".into(),
                    narrative_ascii: "A heavily escorted enemy flight carries rare experimental gear below the cloud deck.".into(),
                    choices,
                }
            }
            // 7: Smuggler's Sealed Crate — transparent 70/30 gamble + BVVD 100% insider blue option!
            7 => {
                let featured = self.sample_any_unowned_perk();
                let mut choices = Vec::new();
                if let Some(perk) = featured {
                    let e = perk.entry();
                    choices.push(EventChoice {
                        title_zh: format!("花 45 G 豪赌开箱（70% 开出「{}」）", e.name),
                        title_ascii: format!("Gamble 45 G (70% {} / 30% refund)", e.en),
                        effect_zh: format!("70% 拿到「{}」；30% 开出残件但退赔 30 G 并修机 +25%", e.name),
                        effect_ascii: format!("70% win {}; 30% dud refunds 30 G + 25% repair", e.en),
                        flavor_zh: "概率明写，就算手黑也有保底退赔！".into(),
                        is_risky: true,
                        is_blue: false,
                        effect: EventEffect::MysteryCrate { perk, gold_cost: 45, refund_gold: 30 },
                    });
                    if self.inventory.pilot == Some(Perk::Bvvd) {
                        choices.push(EventChoice {
                            title_zh: format!("【BVVD 内部验收】25 G 透视必得「{}」！", e.name),
                            title_ascii: format!("[BVVD] Pay 25 G for guaranteed {}!", e.en),
                            effect_zh: format!("安东星内部价仅需 25 G，100% 直接带走「{}」！", e.name),
                            effect_ascii: format!("-25 G | 100% guaranteed {}!", e.en),
                            flavor_zh: "这箱子本来就是从自家仓库流出来的。".into(),
                            is_risky: false,
                            is_blue: true,
                            effect: EventEffect::AcquirePerk {
                                perk,
                                gold_cost: 25,
                                hull_cost: 0.0,
                                scrap_lowest_plane: false,
                            },
                        });
                    }
                }
                choices.push(EventChoice {
                    title_zh: "当场转卖给盟军情报局 (+45 G)".into(),
                    title_ascii: "Sell sealed crate to Intel (+45 G)".into(),
                    effect_zh: "零风险稳拿 +45 G 军费".into(),
                    effect_ascii: "Safe +45 G".into(),
                    flavor_zh: "把赌局留给情报官，现钱落袋为安。".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::GrantGold { amount: 45, hull_cost: 0.0, target_reserve: false, repair_frac: 0.0 },
                });
                ActiveEvent {
                    event_id: 507,
                    tone: EventTone::Mixed,
                    title_zh: "黑市铅封盲盒舱".into(),
                    title_ascii: "Smuggler's Sealed Crate".into(),
                    narrative_zh: "黑市贩子拖来一只贴满铅封的军用木箱，声称里面装着稀世珍宝——敢赌一把，还是转手卖掉？".into(),
                    narrative_ascii: "A smuggler offers a heavy lead-sealed crate: gamble for rare tech or flip it for safe gold.".into(),
                    choices,
                }
            }
            // 8: Besieged Allied Bombers — fight for full squadron 100% repair + 75G, or Missile Blue option!
            8 => {
                let mut choices = vec![EventChoice {
                    title_zh: "俯冲救援！打赢全中队 100% 满修 + 75 G".into(),
                    title_ascii: "Dive to rescue! Win full squadron repair + 75 G".into(),
                    effect_zh: "立刻触发护航救援战！获胜后全机库战机恢复 100% + 75 G 谢礼！".into(),
                    effect_ascii: "Fight interceptors! Win for 100% full hangar repair + 75 G!".into(),
                    flavor_zh: "全队半残时的绝佳翻盘补给站！".into(),
                    is_risky: true,
                    is_blue: false,
                    effect: EventEffect::TriggerSpecialCombat {
                        kind: SpecialCombatKind::BomberRescue,
                        bonus_gold: 75,
                        reward_perk: None,
                        random_pod: false,
                        full_repair_squad: true,
                        jam_escort: false,
                    },
                }];
                if self.has_pod(Perk::Missile) {
                    choices.push(EventChoice {
                        title_zh: "【超时空导弹】超视距一发吓退敌机！".into(),
                        title_ascii: "[AIM-9M] Scatter interceptors from BVR!".into(),
                        effect_zh: "消耗超时空导弹免战脱险，轰炸机编队重谢全队满修 100% + 80 G！".into(),
                        effect_ascii: "Spend AIM-9M to skip combat -> 100% full hangar repair + 80 G!".into(),
                        flavor_zh: "二战截击机看到冷战导弹拖尾当场掉头跑路！".into(),
                        is_risky: false,
                        is_blue: true,
                        effect: EventEffect::MissileDeterrence { bonus_gold: 80 },
                    });
                }
                choices.push(EventChoice {
                    title_zh: "远距通报方位并撤离 (+15 G)".into(),
                    title_ascii: "Relay position & stay clear (+15 G)".into(),
                    effect_zh: "避免接战零损通过，领取通报赏金 +15 G".into(),
                    effect_ascii: "Avoid combat | +15 G".into(),
                    flavor_zh: "当前状态不宜强战，留命要紧。".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::GrantGold { amount: 15, hull_cost: 0.0, target_reserve: false, repair_frac: 0.0 },
                });
                ActiveEvent {
                    event_id: 508,
                    tone: EventTone::Mixed,
                    title_zh: "遭围攻的友军轰炸机编队".into(),
                    title_ascii: "Besieged Allied Bombers".into(),
                    narrative_zh: "无线电里传来友军重型轰炸机中队的求救呼号，他们正被敌军截击机死死咬住！".into(),
                    narrative_ascii: "A battered Allied bomber box broadcasts a Mayday while under fighter attack below.".into(),
                    choices,
                }
            }
            // 9: 88mm Flak Corridor — redesigned hazard with gold bounty, reserve scout, detour, and Shield/Star/Chaff Blue!
            9 => {
                let mut choices = vec![EventChoice {
                    title_zh: "压低机头硬穿火网并端掉阵地 (+55 G)".into(),
                    title_ascii: "Dash through flak & strafe battery (+55 G)".into(),
                    effect_zh: format!("{active_zh} 承受 22% 破片战损，但顺手摧毁防空炮赢得 +55 G！"),
                    effect_ascii: format!("{active_en} takes 22% flak wear, earn +55 G bounty!"),
                    flavor_zh: "硬扛破片顺手捞一笔战功赏金！".into(),
                    is_risky: true,
                    is_blue: false,
                    effect: EventEffect::GrantGold { amount: 55, hull_cost: 0.22, target_reserve: false, repair_frac: 0.0 },
                }];
                if let Some((rzh, ren, rbr)) = &reserve_info {
                    choices.push(EventChoice {
                        title_zh: format!("派备用机 {rzh} (BR {rbr:.1}) 探路引开火力"),
                        title_ascii: format!("Send reserve {ren} to draw AA fire"),
                        effect_zh: format!("{rzh} 承受 30% 擦伤，主力战机 {active_zh} 零损伤通过！"),
                        effect_ascii: format!("{ren} takes 30% wear; flagship passes unscathed!"),
                        flavor_zh: "关键时刻备用小玩具就是最好的盾牌。".into(),
                        is_risky: false,
                        is_blue: true,
                        effect: EventEffect::GrantGold { amount: 0, hull_cost: 0.30, target_reserve: true, repair_frac: 0.0 },
                    });
                }
                choices.push(EventChoice {
                    title_zh: "向当地游击队买绕行航路 (35 G)".into(),
                    title_ascii: "Buy partisan safe corridor (35 G)".into(),
                    effect_zh: "支付 35 G，全中队零战损安全绕开高炮网".into(),
                    effect_ascii: "-35 G | Zero damage detour".into(),
                    flavor_zh: "能用钱解决的事绝不掉一滴血。".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::PayGoldSafe { gold_cost: 35, cap_to_balance: false, repair_frac: 0.0 },
                });
                let immune_tag = if self.has_pod(Perk::Shield) {
                    Some("I 立场吊舱")
                } else if self.inventory.pilot == Some(Perk::Star) {
                    Some("白金之星")
                } else if self.has_pod(Perk::Chaff) {
                    Some("闪光干扰箔条仓")
                } else {
                    None
                };
                if let Some(tag) = immune_tag {
                    choices.push(EventChoice {
                        title_zh: format!("【{tag}】直接无视炮火顺手捡空投 (+65 G)！"),
                        title_ascii: "[Countermeasure] Breeze through unscathed (+65 G)!".into(),
                        effect_zh: "零战损大摇大摆穿过 88mm 防空网，顺手回收 +65 G 空投军费！".into(),
                        effect_ascii: "0% damage & claim +65 G supply drop!".into(),
                        flavor_zh: "拿黑科技 insurance 碾压二战防空炮的感觉太爽了！".into(),
                        is_risky: false,
                        is_blue: true,
                        effect: EventEffect::GrantGold { amount: 65, hull_cost: 0.0, target_reserve: false, repair_frac: 0.0 },
                    });
                }
                ActiveEvent {
                    event_id: 509,
                    tone: EventTone::Negative,
                    title_zh: "▲ 德军 88mm 高炮防空封锁线".into(),
                    title_ascii: "! 88MM FLAK BARRAGE CORRIDOR !".into(),
                    narrative_zh: "密集的 88mm 高炮黑烟瞬间封锁航路！硬闯捞赏金、花钱绕路，还是动用你的保险硬吃？".into(),
                    narrative_ascii: "Dense 88mm flak bursts wall off the valley! Fight through, buy a detour, or counter it.".into(),
                    choices,
                }
            }
            // 10: Alpine Supercell Storm — shelter repair vs hailstorm pod recovery vs Aero/Pilot Blue!
            10 => {
                let mut choices = vec![
                    EventChoice {
                        title_zh: "迫降山谷野战机场避风（最多付 30 G，修 25%）".into(),
                        title_ascii: "Emergency shelter landing (up to 30 G, +25% repair)".into(),
                        effect_zh: "支付至多 30 G 补给费安全避风，顺手修补当前座机 +25%".into(),
                        effect_ascii: "Pay up to 30 G | Safe shelter + 25% repair on active plane".into(),
                        flavor_zh: "钱不够也没关系，山谷地勤照样收留你。".into(),
                        is_risky: false,
                        is_blue: false,
                        effect: EventEffect::PayGoldSafe { gold_cost: 30, cap_to_balance: true, repair_frac: 0.25 },
                    },
                    EventChoice {
                        title_zh: "硬穿雷暴眼打捞高空坠落物资（战损 18%）".into(),
                        title_ascii: "Punch storm eye for dropped pod (-18% hull)".into(),
                        effect_zh: format!("{active_zh} 承受 18% 冰雹损伤，直接截获 1 件随机「神奇挂载」（满则换 75 G）！"),
                        effect_ascii: format!("{active_en} takes 18% wear -> Gain a random Pod (or +75 G)!"),
                        flavor_zh: "暴风眼里藏着走私机扔下的宝贝吊舱！".into(),
                        is_risky: true,
                        is_blue: false,
                        effect: EventEffect::GrantRandomPod { gold_cost: 0, hull_cost: 0.18, fallback_gold: 75 },
                    },
                ];
                let climb_tag = if self.equipped(self.active_aircraft(), Perk::Tunnel) {
                    Some("超级风洞分析")
                } else if self.equipped(self.active_aircraft(), Perk::Fuel) {
                    Some("精炼航空燃油")
                } else if self.inventory.pilot == Some(Perk::Mavrick) {
                    Some("Mavrick")
                } else if self.inventory.pilot == Some(Perk::RedComet) {
                    Some("红色有角")
                } else {
                    None
                };
                if let Some(tag) = climb_tag {
                    choices.push(EventChoice {
                        title_zh: format!("【{tag}】直接拉升越过云顶 (+50 G)！"),
                        title_ascii: "[Aero / Ace] Climb straight over the storm (+50 G)!".into(),
                        effect_zh: "凭借离谱气动与推力从平流层越过雷暴，零战损拿到 +50 G 气象赏金！".into(),
                        effect_ascii: "0% damage & +50 G weather recon bounty!".into(),
                        flavor_zh: "什么雷暴？在平流层上看云海风景正好！".into(),
                        is_risky: false,
                        is_blue: true,
                        effect: EventEffect::GrantGold { amount: 50, hull_cost: 0.0, target_reserve: false, repair_frac: 0.0 },
                    });
                }
                ActiveEvent {
                    event_id: 510,
                    tone: EventTone::Negative,
                    title_zh: "▲ 阿尔卑斯超级雷暴云墙".into(),
                    title_ascii: "! ALPINE SUPERCELL STORM !".into(),
                    narrative_zh: "狂暴的冰雹雷云挡在山口之前，但雷达显示风暴眼内漂浮着一个盟军空投信标。".into(),
                    narrative_ascii: "A towering Alpine storm wall blocks the pass—with a supply beacon pinging inside the eye.".into(),
                    choices,
                }
            }
            // 11: Marked Act-1 Radio Decoy Station — storm for Pod+Gold+Jam, reserve decoy, or silent bypass!
            _ => {
                let mut choices = vec![EventChoice {
                    title_zh: "强攻电台守军（打赢夺挂载 + 55 G + 断护航）".into(),
                    title_ascii: "Storm transmitter (Win Pod + 55 G + Jam escort)".into(),
                    effect_zh: "全歼守军可额外获得 +55 G、1 件随机「神奇挂载」，且下一场王牌战少一架护航机！".into(),
                    effect_ascii: "Fight ambush! Win for +55 G, 1 random Pod, and -1 ace escort!".into(),
                    flavor_zh: "实打实的挂载保险 + 削弱王牌，一举两得！".into(),
                    is_risky: true,
                    is_blue: false,
                    effect: EventEffect::TriggerSpecialCombat {
                        kind: SpecialCombatKind::RadioAmbush,
                        bonus_gold: 55,
                        reward_perk: None,
                        random_pod: true,
                        full_repair_squad: false,
                        jam_escort: true,
                    },
                }];
                if let Some((rzh, ren, rbr)) = &reserve_info {
                    choices.push(EventChoice {
                        title_zh: format!("派备用机 {rzh} (BR {rbr:.1}) 低空佯动断电台 (25 G)"),
                        title_ascii: format!("Send reserve {ren} decoy (25 G, -25% reserve)"),
                        effect_zh: format!("花费 25 G，{rzh} 承受 25% 擦伤，免战斗直接让下一场王牌战少一架护航机！"),
                        effect_ascii: format!("-25 G, {ren} takes 25% wear | Skip combat & remove 1 ace escort!"),
                        flavor_zh: "派闲置备用机干脏活，主力养精蓄锐打王牌！".into(),
                        is_risky: false,
                        is_blue: true,
                        effect: EventEffect::JamAceEscort { gold_cost: 25, reserve_wear: 0.25 },
                    });
                }
                choices.push(EventChoice {
                    title_zh: "保持无线电静默绕行".into(),
                    title_ascii: "Maintain radio silence & bypass".into(),
                    effect_zh: "零战损安全避开伏击，但敌方电台将继续呼叫王牌护航".into(),
                    effect_ascii: "Zero damage safe bypass | Ace keeps full escort".into(),
                    flavor_zh: "保存完整状态直面下一战。".into(),
                    is_risky: false,
                    is_blue: false,
                    effect: EventEffect::LeaveQuietly,
                });
                ActiveEvent {
                    event_id: 511,
                    tone: EventTone::Mixed,
                    title_zh: format!("无线电诱饵电台  /  第 {} 站", col + 1),
                    title_ascii: format!("Hostile Radio Decoy  /  Leg {}", col + 1),
                    narrative_zh: "截获的求救波来自一座敌军诱饵电台。强攻可抢挂载并断掉王牌护航，也能派备用机佯动或静默绕开。".into(),
                    narrative_ascii: "A fake Mayday leads to an enemy transmitter. Assault it for a pod, use a reserve decoy, or slip past.".into(),
                    choices,
                }
            }
        }
    }
}

// ============================================================================
// European Theater Act-Scaled Combat Encounters (Layer 0 -> Layer 10 Berlin!)
// ============================================================================

fn build_skirmish_encounter(variant: usize, col: usize) -> ActiveEncounter {
    let act = if col <= 3 { 1 } else if col <= 6 { 2 } else { 3 };
    // Restored Champion AI difficulty curve:
    // - Act I  (col 0..=3): 0.55 .. 0.70
    // - Act II (col 4..=6): 0.75 .. 0.85
    // - Act III(col 7..=9): 0.88 .. 0.95
    // All non-AI stats (HP, engine power, roll rate, gun damage, dispersion) are stock 1.00x.
    let (lead_skill, wing_skill, third_skill) = match act {
        1 => {
            let s = (0.55 + (col as f32) * 0.05).clamp(0.55, 0.70);
            (s, (s - 0.03).clamp(0.55, 0.70), (s - 0.05).clamp(0.55, 0.70))
        }
        2 => {
            let s = (0.75 + ((col.saturating_sub(4)) as f32) * 0.05).clamp(0.75, 0.85);
            (s, (s - 0.03).clamp(0.75, 0.85), (s - 0.05).clamp(0.75, 0.85))
        }
        _ => {
            let s = (0.91 + ((col.saturating_sub(7)) as f32) * 0.04).clamp(0.88, 0.95);
            (s, (s - 0.04).clamp(0.88, 0.95), (s - 0.07).clamp(0.88, 0.95))
        }
    };

    let mut enc = match act {
        1 => match variant % 4 {
            0 => ActiveEncounter {
                variant_id: 100,
                tier: RoomTier::Skirmish,
                title_zh: "欧洲外围 · 早期单翼巡逻双机".into(),
                title_ascii: "Act I: Early Monoplane Patrol Pair".into(),
                subtitle_zh: "敌方 亨克尔 He 112 B-0 与 梅塞施密特 Bf 109 E-1 早期巡逻双机，先手抢高逐个击破！".into(),
                subtitle_ascii: "Rank I He 112 B-0 + staggered Bf 109 E-1 patrol!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "He 112 B-0",
                        callsign_zh: "巡逻长机 亨克尔 He 112".into(),
                        callsign_ascii: "Patrol He 112 #1".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 40.0,
                        stagger_m: 0.0,
                        lateral_m: -90.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: lead_skill,
                    },
                    EncounterEnemy {
                        plane_name: "Bf 109 E-1",
                        callsign_zh: "援护僚机 109 E-1".into(),
                        callsign_ascii: "Wingman 109 E-1 #2".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 120.0,
                        stagger_m: 1950.0,
                        lateral_m: 230.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: wing_skill,
                    },
                ],
            },
            1 => ActiveEncounter {
                variant_id: 101,
                tier: RoomTier::Skirmish,
                title_zh: "欧洲外围 · 双翼轻战缠斗分队".into(),
                title_ascii: "Act I: Biplane & Featherweight Flight".into(),
                subtitle_zh: "I-153 海鸥与 斗士 Mk II 双翼机分队，保持速度切勿低速硬绕！".into(),
                subtitle_ascii: "I-153 Chaika + staggered Gladiator Mk II biplane pair!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Gladiator Mk II",
                        callsign_zh: "双翼先锋 斗士 Mk II".into(),
                        callsign_ascii: "Scout Gladiator #1".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: -30.0,
                        stagger_m: 0.0,
                        lateral_m: 100.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: lead_skill,
                    },
                    EncounterEnemy {
                        plane_name: "I-153 M-62",
                        callsign_zh: "双翼先锋 I-153 海鸥".into(),
                        callsign_ascii: "Chaika I-153 #2".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 90.0,
                        stagger_m: 2100.0,
                        lateral_m: -240.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: wing_skill,
                    },
                ],
            },
            2 => ActiveEncounter {
                variant_id: 102,
                tier: RoomTier::Skirmish,
                title_zh: "海峡前哨 · 飓风与鹰防空组".into(),
                title_ascii: "Act I: Channel Defense Pair".into(),
                subtitle_zh: "飓风 Mk I/L 长机配 P-36C 鹰 侧翼截击，避开 400m 迎头弹幕！".into(),
                subtitle_ascii: "Hurricane Mk I/L lead + P-36C flanker!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Hurricane Mk I/L",
                        callsign_zh: "飓风长机 Mk I".into(),
                        callsign_ascii: "Hurricane #1".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 70.0,
                        stagger_m: 0.0,
                        lateral_m: 85.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: lead_skill,
                    },
                    EncounterEnemy {
                        plane_name: "P-36C Hawk",
                        callsign_zh: "侧翼僚机 P-36C 鹰".into(),
                        callsign_ascii: "Flanker P-36C #2".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 150.0,
                        stagger_m: 2150.0,
                        lateral_m: -250.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: wing_skill,
                    },
                ],
            },
            _ => ActiveEncounter {
                variant_id: 103,
                tier: RoomTier::Skirmish,
                title_zh: "前沿拦截 · 亨克尔 He 100 高速侦察小队".into(),
                title_ascii: "Act I: Fast Scout Interceptor Pair".into(),
                subtitle_zh: "亨克尔 He 100 D-1 高速长机 + Ki-27 九七式 缠斗僚机，利用简报高度抢先压制！".into(),
                subtitle_ascii: "He 100 D-1 speedster + Ki-27 turn wingman!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "He 100 D-1",
                        callsign_zh: "高速长机 亨克尔 He 100".into(),
                        callsign_ascii: "He 100 D-1 #1".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 110.0,
                        stagger_m: 0.0,
                        lateral_m: -80.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: lead_skill,
                    },
                    EncounterEnemy {
                        plane_name: "Ki-27 otsu",
                        callsign_zh: "缠斗僚机 Ki-27 九七式".into(),
                        callsign_ascii: "Ki-27 #2".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 60.0,
                        stagger_m: 2050.0,
                        lateral_m: 260.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: wing_skill,
                    },
                ],
            },
        },
        2 => match variant % 4 {
            0 => ActiveEncounter {
                variant_id: 120,
                tier: RoomTier::Skirmish,
                title_zh: "欧陆腹地 · 艾米尔与战鹰拦截网".into(),
                title_ascii: "Act II: Emil & Warhawk Intercept".into(),
                subtitle_zh: "梅塞施密特 Bf 109 E-4 + P-40E 战鹰 + 雅克-7B 三波阶梯拦截编队！".into(),
                subtitle_ascii: "Bf 109 E-4 + P-40E + Yak-7B 3-wave intercept!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Bf 109 E-4",
                        callsign_zh: "主力长机 109 E-4".into(),
                        callsign_ascii: "Bf 109 E-4 #1".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 90.0,
                        stagger_m: 0.0,
                        lateral_m: -95.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: lead_skill,
                    },
                    EncounterEnemy {
                        plane_name: "P-40E Warhawk",
                        callsign_zh: "二波僚机 P-40E 战鹰".into(),
                        callsign_ascii: "P-40E #2".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 180.0,
                        stagger_m: 2550.0,
                        lateral_m: 260.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: wing_skill,
                    },
                    EncounterEnemy {
                        plane_name: "Yak-7B",
                        callsign_zh: "三波策应 雅克-7B".into(),
                        callsign_ascii: "Wave-3 Yak-7B #3".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 240.0,
                        stagger_m: 4950.0,
                        lateral_m: -250.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: third_skill,
                    },
                ],
            },
            1 => ActiveEncounter {
                variant_id: 121,
                tier: RoomTier::Skirmish,
                title_zh: "欧陆腹地 · 拉沃契金低空猎手".into(),
                title_ascii: "Act II: La-5FN & Yak-1B Hunters".into(),
                subtitle_zh: "拉-5FN 与 雅克-1B 双机低空突击，善用简报高空势能压制！".into(),
                subtitle_ascii: "La-5FN + staggered Yak-1B hunter pair!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "La-5FN",
                        callsign_zh: "猎手长机 拉-5FN".into(),
                        callsign_ascii: "La-5FN #1".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 70.0,
                        stagger_m: 0.0,
                        lateral_m: 90.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: lead_skill,
                    },
                    EncounterEnemy {
                        plane_name: "Yak-1B",
                        callsign_zh: "僚机 雅克-1B".into(),
                        callsign_ascii: "Yak-1B #2".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 150.0,
                        stagger_m: 2350.0,
                        lateral_m: -240.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: wing_skill,
                    },
                ],
            },
            2 => ActiveEncounter {
                variant_id: 122,
                tier: RoomTier::Skirmish,
                title_zh: "莱茵河上空 · 弗里德里希中队".into(),
                title_ascii: "Act II: Friedrich & Mustang Patrol".into(),
                subtitle_zh: "梅塞施密特 Bf 109 F-4 轴炮长机配 P-51C 野马 高速僚机！".into(),
                subtitle_ascii: "Bf 109 F-4 lead + staggered P-51C wingman!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Bf 109 F-4",
                        callsign_zh: "轴炮长机 109 F-4".into(),
                        callsign_ascii: "Bf 109 F-4 #1".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 120.0,
                        stagger_m: 0.0,
                        lateral_m: -80.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: lead_skill,
                    },
                    EncounterEnemy {
                        plane_name: "P-51C-10 Mustang",
                        callsign_zh: "高速僚机 P-51C 野马".into(),
                        callsign_ascii: "P-51C #2".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 190.0,
                        stagger_m: 2450.0,
                        lateral_m: 260.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: wing_skill,
                    },
                ],
            },
            _ => ActiveEncounter {
                variant_id: 123,
                tier: RoomTier::Skirmish,
                title_zh: "阿尔卑斯隘口 · 喷火与钟馗双机".into(),
                title_ascii: "Act II: Spitfire Vb & Shoki Flight".into(),
                subtitle_zh: "喷火 Mk Vb 与 Ki-44 钟馗二型 混合截击，提防高低夹击！".into(),
                subtitle_ascii: "Spitfire Mk Vb + staggered Ki-44-II hei!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Spitfire Mk Vb",
                        callsign_zh: "长机 喷火 Vb".into(),
                        callsign_ascii: "Spitfire Vb #1".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 100.0,
                        stagger_m: 0.0,
                        lateral_m: 90.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: lead_skill,
                    },
                    EncounterEnemy {
                        plane_name: "Ki-44-II hei",
                        callsign_zh: "爬升僚机 Ki-44 钟馗".into(),
                        callsign_ascii: "Ki-44-II #2".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 180.0,
                        stagger_m: 2400.0,
                        lateral_m: -240.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: wing_skill,
                    },
                ],
            },
        },
        _ => match variant % 4 {
            0 => ActiveEncounter {
                variant_id: 140,
                tier: RoomTier::Skirmish,
                title_zh: "帝国本土防线 · 朵拉与屠夫鸟联队".into(),
                title_ascii: "Act III: Dora & Butcher Bird Wing".into(),
                subtitle_zh: "Fw 190 D-9 长鼻朵拉领衔三波本土拦截网！".into(),
                subtitle_ascii: "Fw 190 D-9 + Fw 190 A-5 + Bf 109 G-6 3-wave!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Fw 190 D-9",
                        callsign_zh: "长鼻长机 Fw 190 D-9 百舌鸟".into(),
                        callsign_ascii: "Fw 190 D-9 #1".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 160.0,
                        stagger_m: 0.0,
                        lateral_m: -100.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: lead_skill,
                    },
                    EncounterEnemy {
                        plane_name: "Bf 109 G-6",
                        callsign_zh: "爬升僚机 109 G-6".into(),
                        callsign_ascii: "Bf 109 G-6 #2".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 220.0,
                        stagger_m: 2550.0,
                        lateral_m: 260.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: wing_skill,
                    },
                    EncounterEnemy {
                        plane_name: "Fw 190 A-5",
                        callsign_zh: "三波屠夫 Fw 190".into(),
                        callsign_ascii: "Wave-3 Fw 190 #3".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 250.0,
                        stagger_m: 4950.0,
                        lateral_m: -260.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: third_skill,
                    },
                ],
            },
            1 => ActiveEncounter {
                variant_id: 141,
                tier: RoomTier::Skirmish,
                title_zh: "柏林外围 · 海盗与雷电重装突击队".into(),
                title_ascii: "Act III: Corsair & Thunderbolt Flight".into(),
                subtitle_zh: "F4U-4 海盗 + P-47D-28 雷电重装双机高速俯冲！".into(),
                subtitle_ascii: "F4U-4 Corsair + staggered P-47D-28 Thunderbolt!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "F4U-4 Corsair",
                        callsign_zh: "高位海盗 F4U-4".into(),
                        callsign_ascii: "Corsair F4U-4 #1".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 180.0,
                        stagger_m: 0.0,
                        lateral_m: 100.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: lead_skill,
                    },
                    EncounterEnemy {
                        plane_name: "P-47D-28 Thunderbolt",
                        callsign_zh: "重装僚机 P-47D-28 雷电".into(),
                        callsign_ascii: "P-47D-28 #2".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 230.0,
                        stagger_m: 2550.0,
                        lateral_m: -260.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: wing_skill,
                    },
                ],
            },
            2 => ActiveEncounter {
                variant_id: 142,
                tier: RoomTier::Skirmish,
                title_zh: "易北河防空区 · 雅克-3 与拉-7精锐组".into(),
                title_ascii: "Act III: Yak-3 & La-7 Elite Flight".into(),
                subtitle_zh: "雅克-3 与 拉-7 中低空王牌双机，切勿陷入低空失速绕圈！".into(),
                subtitle_ascii: "Yak-3 + staggered La-7 elite flight!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Yak-3",
                        callsign_zh: "精锐长机 雅克-3".into(),
                        callsign_ascii: "Yak-3 #1".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 130.0,
                        stagger_m: 0.0,
                        lateral_m: -85.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: lead_skill,
                    },
                    EncounterEnemy {
                        plane_name: "La-7",
                        callsign_zh: "精锐僚机 拉-7".into(),
                        callsign_ascii: "La-7 #2".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 190.0,
                        stagger_m: 2500.0,
                        lateral_m: 250.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: wing_skill,
                    },
                ],
            },
            _ => ActiveEncounter {
                variant_id: 143,
                tier: RoomTier::Skirmish,
                title_zh: "帝国核心外围 · 喷火 IXc与台风防线".into(),
                title_ascii: "Act III: Spitfire IXc & Typhoon Line".into(),
                subtitle_zh: "喷火 F Mk IXc + 台风 Mk Ib/L + 梅塞施密特 Bf 109 G-6 三波远距精锐拦截！".into(),
                subtitle_ascii: "Spitfire IXc + Typhoon + Bf 109 G-6 3-wave!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Spitfire F Mk IXc",
                        callsign_zh: "外围尖兵 喷火 IXc".into(),
                        callsign_ascii: "Spitfire IXc #1".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 140.0,
                        stagger_m: 0.0,
                        lateral_m: 95.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: lead_skill,
                    },
                    EncounterEnemy {
                        plane_name: "Typhoon Mk Ib/L",
                        callsign_zh: "突击援机 台风 Ib/L".into(),
                        callsign_ascii: "Typhoon #2".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 200.0,
                        stagger_m: 2600.0,
                        lateral_m: -260.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: wing_skill,
                    },
                    EncounterEnemy {
                        plane_name: "Bf 109 G-6",
                        callsign_zh: "三波截击 109 G-6".into(),
                        callsign_ascii: "Wave-3 109 G-6 #3".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 250.0,
                        stagger_m: 5000.0,
                        lateral_m: 260.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: third_skill,
                    },
                ],
            },
        },
    };
    for e in &mut enc.enemies {
        e.hp_mult = 1.0;
        e.power_mult = 1.0;
        e.roll_mult = 1.0;
        e.gun_damage_mult = 1.0;
    }
    enc
}

fn build_miniboss_encounter(variant: usize, col: usize) -> ActiveEncounter {
    let act = if col <= 4 { 1 } else { 2 };
    let (ace_skill, escort_skill) = if act == 1 { (0.91, 0.88) } else { (0.95, 0.90) };
    let mut enc = match act {
        1 => match variant % 4 {
            0 => ActiveEncounter {
                variant_id: 200,
                tier: RoomTier::MiniBoss,
                title_zh: "★ 第一战区王牌小Boss · 不列颠黑鹰 109 E-4".into(),
                title_ascii: "ACT I MINI-BOSS: Black Eagle Bf 109 E-4".into(),
                subtitle_zh: "王牌 梅塞施密特 Bf 109 E-4 携 亨克尔 He 112 护航！击破解锁科技树 II 级并直接获得本线下一架战机！".into(),
                subtitle_ascii: "Ace Bf 109 E-4 + He 112 escort! Unlocks Rank II & grants next plane on line!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Bf 109 E-4",
                        callsign_zh: "★王牌 黑鹰艾米尔 (109 E-4)".into(),
                        callsign_ascii: "* ACE Bf 109 E-4".into(),
                        rank: EnemyRank::MiniBoss,
                        alt_offset_m: 160.0,
                        stagger_m: 0.0,
                        lateral_m: -90.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: ace_skill,
                    },
                    EncounterEnemy {
                        plane_name: "He 112 B-0",
                        callsign_zh: "护航僚机 亨克尔 He 112".into(),
                        callsign_ascii: "Escort He 112".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 110.0,
                        stagger_m: 2400.0,
                        lateral_m: 250.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: escort_skill,
                    },
                ],
            },
            1 => ActiveEncounter {
                variant_id: 201,
                tier: RoomTier::MiniBoss,
                title_zh: "★ 第一战区王牌小Boss · 飞虎战鹰 P-40E".into(),
                title_ascii: "ACT I MINI-BOSS: Flying Tiger P-40E Ace".into(),
                subtitle_zh: "王牌 P-40E 战鹰 携 P-36A 鹰 护航来袭！击破解锁科技树 II 级并直接获得本线下一架战机！".into(),
                subtitle_ascii: "Ace P-40E + P-36A escort! Unlocks Rank II & grants next plane on line!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "P-40E Warhawk",
                        callsign_zh: "★王牌 飞虎战鹰 (P-40E)".into(),
                        callsign_ascii: "* ACE P-40E Warhawk".into(),
                        rank: EnemyRank::MiniBoss,
                        alt_offset_m: 150.0,
                        stagger_m: 0.0,
                        lateral_m: 80.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: ace_skill,
                    },
                    EncounterEnemy {
                        plane_name: "P-36A Hawk",
                        callsign_zh: "护航僚机 P-36A 鹰".into(),
                        callsign_ascii: "Escort P-36A".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 100.0,
                        stagger_m: 2400.0,
                        lateral_m: -240.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: escort_skill,
                    },
                ],
            },
            2 => ActiveEncounter {
                variant_id: 202,
                tier: RoomTier::MiniBoss,
                title_zh: "★ 第一战区王牌小Boss · 红星猎隼 雅克-1B".into(),
                title_ascii: "ACT I MINI-BOSS: Red Star Yak-1B Ace".into(),
                subtitle_zh: "王牌 雅克-1B 配 I-153 海鸥双翼护卫！击破解锁科技树 II 级并直接获得本线下一架战机！".into(),
                subtitle_ascii: "Ace Yak-1B + I-153 escort! Unlocks Rank II & grants next plane on line!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Yak-1B",
                        callsign_zh: "★王牌 红星猎隼 (雅克-1B)".into(),
                        callsign_ascii: "* ACE Yak-1B".into(),
                        rank: EnemyRank::MiniBoss,
                        alt_offset_m: 140.0,
                        stagger_m: 0.0,
                        lateral_m: 75.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: ace_skill,
                    },
                    EncounterEnemy {
                        plane_name: "I-153 M-62",
                        callsign_zh: "护航双翼 I-153 海鸥".into(),
                        callsign_ascii: "Escort I-153".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 80.0,
                        stagger_m: 2400.0,
                        lateral_m: -240.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: escort_skill,
                    },
                ],
            },
            _ => ActiveEncounter {
                variant_id: 203,
                tier: RoomTier::MiniBoss,
                title_zh: "★ 第一战区王牌小Boss · 皇家新星 喷火 Vb".into(),
                title_ascii: "ACT I MINI-BOSS: Royal Star Spitfire Mk Vb".into(),
                subtitle_zh: "王牌 喷火 Mk Vb 携飓风僚机迎战！击破解锁科技树 II 级并直通本线下一架！".into(),
                subtitle_ascii: "Ace Spitfire Mk Vb + Hurricane! Unlocks Rank II & grants next plane on line!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Spitfire Mk Vb",
                        callsign_zh: "★王牌 皇家新星 (喷火 Vb)".into(),
                        callsign_ascii: "* ACE Spitfire Mk Vb".into(),
                        rank: EnemyRank::MiniBoss,
                        alt_offset_m: 150.0,
                        stagger_m: 0.0,
                        lateral_m: -75.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: ace_skill,
                    },
                    EncounterEnemy {
                        plane_name: "Hurricane Mk I/L",
                        callsign_zh: "护航飓风 Mk I".into(),
                        callsign_ascii: "Escort Hurricane".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 100.0,
                        stagger_m: 2400.0,
                        lateral_m: 250.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: escort_skill,
                    },
                ],
            },
        },
        _ => match variant % 4 {
            0 => ActiveEncounter {
                variant_id: 220,
                tier: RoomTier::MiniBoss,
                title_zh: "★ 帝国防空王牌小Boss · 选帝侯 Bf 109 K-4".into(),
                title_ascii: "ACT II MINI-BOSS: Kurfurst Bf 109 K-4 Ace".into(),
                subtitle_zh: "高阶王牌 Bf 109 K-4 选帝侯 携 109 G-6 护航！击破解锁科技树 III 级并直通本线下一架！".into(),
                subtitle_ascii: "Ace Bf 109 K-4 + 109 G-6 escort! Unlocks Rank III & grants next plane on line!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Bf 109 K-4",
                        callsign_zh: "★王牌 选帝侯 (109 K-4)".into(),
                        callsign_ascii: "* ACE Bf 109 K-4".into(),
                        rank: EnemyRank::MiniBoss,
                        alt_offset_m: 200.0,
                        stagger_m: 0.0,
                        lateral_m: 90.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: ace_skill,
                    },
                    EncounterEnemy {
                        plane_name: "Bf 109 G-6",
                        callsign_zh: "护航僚机 109 G-6".into(),
                        callsign_ascii: "Escort 109 G-6".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 150.0,
                        stagger_m: 2550.0,
                        lateral_m: -260.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: escort_skill,
                    },
                ],
            },
            1 => ActiveEncounter {
                variant_id: 221,
                tier: RoomTier::MiniBoss,
                title_zh: "★ 帝国防空王牌小Boss · 长鼻朵拉 Fw 190 D-9".into(),
                title_ascii: "ACT II MINI-BOSS: Long-Nose Fw 190 D-9 Ace".into(),
                subtitle_zh: "王牌 Fw 190 D-9 百舌鸟 携 Fw 190 A-5 百舌鸟 高速俯冲！击破解锁本国高阶战机！".into(),
                subtitle_ascii: "Ace Fw 190 D-9 + Fw 190 A-5 wingman!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Fw 190 D-9",
                        callsign_zh: "★王牌 长鼻朵拉 (190 D-9)".into(),
                        callsign_ascii: "* ACE Fw 190 D-9".into(),
                        rank: EnemyRank::MiniBoss,
                        alt_offset_m: 210.0,
                        stagger_m: 0.0,
                        lateral_m: -95.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: ace_skill,
                    },
                    EncounterEnemy {
                        plane_name: "Fw 190 A-5",
                        callsign_zh: "高速僚机 Fw 190 A-5 百舌鸟".into(),
                        callsign_ascii: "Wingman Fw 190 A-5".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 160.0,
                        stagger_m: 2550.0,
                        lateral_m: 260.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: escort_skill,
                    },
                ],
            },
            2 => ActiveEncounter {
                variant_id: 222,
                tier: RoomTier::MiniBoss,
                title_zh: "★ 帝国防空王牌小Boss · 暴风 Mk V".into(),
                title_ascii: "ACT II MINI-BOSS: Tempest Mk V Ace".into(),
                subtitle_zh: "高阶四炮暴风王牌携喷火 IXc 僚机！击破解锁科技树 III 级并直通本线下一架！".into(),
                subtitle_ascii: "Ace Tempest Mk V + Spitfire IXc! Unlocks Rank III & grants next plane on line!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Tempest Mk V",
                        callsign_zh: "★王牌 帝国暴风 (暴风 Mk V)".into(),
                        callsign_ascii: "* ACE Tempest Mk V".into(),
                        rank: EnemyRank::MiniBoss,
                        alt_offset_m: 190.0,
                        stagger_m: 0.0,
                        lateral_m: 70.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: ace_skill,
                    },
                    EncounterEnemy {
                        plane_name: "Spitfire F Mk IXc",
                        callsign_zh: "护航僚机 喷火 IXc".into(),
                        callsign_ascii: "Escort Spitfire IXc".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 140.0,
                        stagger_m: 2550.0,
                        lateral_m: -260.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: escort_skill,
                    },
                ],
            },
            _ => ActiveEncounter {
                variant_id: 223,
                tier: RoomTier::MiniBoss,
                title_zh: "★ 帝国防空王牌小Boss · 赤焰雅克 雅克-3U".into(),
                title_ascii: "ACT II MINI-BOSS: Crimson Yak-3U Ace".into(),
                subtitle_zh: "星型引擎 雅克-3U 王牌配 拉-7 护航！击破解锁科技树 III 级并直通本线下一架！".into(),
                subtitle_ascii: "Ace Yak-3U + La-7 wingman! Unlocks Rank III & grants next plane on line!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Yak-3U",
                        callsign_zh: "★王牌 赤焰雅克 (雅克-3U)".into(),
                        callsign_ascii: "* ACE Yak-3U".into(),
                        rank: EnemyRank::MiniBoss,
                        alt_offset_m: 180.0,
                        stagger_m: 0.0,
                        lateral_m: 80.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: ace_skill,
                    },
                    EncounterEnemy {
                        plane_name: "La-7",
                        callsign_zh: "高速策应 拉-7".into(),
                        callsign_ascii: "Cover La-7".into(),
                        rank: EnemyRank::Regular,
                        alt_offset_m: 170.0,
                        stagger_m: 2550.0,
                        lateral_m: -260.0,
                        hp_mult: 1.0,
                        power_mult: 1.0,
                        roll_mult: 1.0,
                        gun_damage_mult: 1.0,
                        ai_skill: escort_skill,
                    },
                ],
            },
        },
    };
    for e in &mut enc.enemies {
        e.hp_mult = 1.0;
        e.power_mult = 1.0;
        e.roll_mult = 1.0;
        e.gun_damage_mult = 1.0;
    }
    enc
}

const BERLIN_BASE_ID: u32 = 300;
// Each flight lists the flagship, guard and escort with altitude and lateral offsets in metres.
const BERLIN_FLIGHTS: &[[(&str, f32, f32); 3]] = &[
    [
        ("Me 262 C-2b", 250.0, -70.0),
        ("Me 262 A-1a", 190.0, 260.0),
        ("Ho 229 V3", 240.0, -260.0),
    ],
    [
        ("Meteor F Mk 8 G.41K", 230.0, 0.0),
        ("Meteor F Mk 3", 170.0, -260.0),
        ("Attacker FB 1", 240.0, 260.0),
    ],
    [
        ("F-86A-5", 240.0, 60.0),
        ("F2H-2", 180.0, -260.0),
        ("F-80A-5", 220.0, 260.0),
    ],
    [
        ("MiG-15", 210.0, -80.0),
        ("MiG-9", 220.0, 260.0),
        ("Su-9", 150.0, -260.0),
    ],
    // Kikka is the only Japanese-built jet in the current BR 7.0–8.0 roster.
    [
        ("Kikka", 210.0, 80.0),
        ("Kikka", 220.0, -260.0),
        ("Kikka", 150.0, 260.0),
    ],
];

fn build_bigboss_encounter(variant: usize) -> ActiveEncounter {
    use EnemyRank::{BigBoss, MiniBoss, Regular};

    // Keep the three waves and their difficulty independent of the selected jet flight.
    let jet = |rank, (plane_name, alt_offset_m, lateral_m): (&'static str, f32, f32)| {
        let (role_zh, role_ascii, stagger_m, ai_skill) = match rank {
            BigBoss => ("※总司令", "BOSS", 0.0, 1.00),
            MiniBoss => ("近卫", "Guard", 2650.0, 0.95),
            Regular => ("护航", "Escort", 5100.0, 0.92),
        };
        EncounterEnemy {
            plane_name,
            callsign_zh: format!("{role_zh} {}", planes::display_name(plane_name, true)),
            callsign_ascii: format!("{role_ascii} {plane_name}"),
            rank,
            alt_offset_m,
            stagger_m,
            lateral_m,
            hp_mult: 1.0,
            power_mult: 1.0,
            roll_mult: 1.0,
            gun_damage_mult: 1.0,
            ai_skill,
        }
    };
    let [flagship, guard, escort] = BERLIN_FLIGHTS[variant];
    let enemies = vec![jet(BigBoss, flagship), jet(MiniBoss, guard), jet(Regular, escort)];
    let lead = enemies[0].plane_name;
    let nation = plane_nation(lead);
    let br = plane_br(lead);
    ActiveEncounter {
        variant_id: BERLIN_BASE_ID + variant as u32,
        tier: RoomTier::BigBoss,
        title_zh: format!("柏林决战 · {}喷气编队 · {}", planes::nation_short_zh(nation), planes::display_name(lead, true)),
        title_ascii: format!("Berlin Finale - {nation} - {lead} Jet Flight"),
        subtitle_zh: format!("旗舰 BR {br:.1}，另有两架喷气机护航。击落全部三架敌机。"),
        subtitle_ascii: format!("BR {br:.1} flagship and two jet escorts. Destroy all three aircraft."),
        bonus_dmg_on_win: 0.0,
        bonus_gold_on_win: 0,
        enemies,
    }
}

struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u64 << 24) as f32)
    }
    fn usize_below(&mut self, n: usize) -> usize {
        if n <= 1 {
            0
        } else {
            ((self.next_u64() >> 24) as usize) % n
        }
    }
}

/// Passive campaign elapsed-time tracker for post-run stats (no time limit!).
fn tick_campaign_timer(
    real_time: Res<Time<Real>>,
    menu: Option<Res<crate::menu::GameMenu>>,
    mut run: ResMut<RoguelikeRun>,
) {
    if !run.active {
        return;
    }
    if menu.as_deref().is_some_and(|m| m.open) {
        return;
    }
    if matches!(
        run.phase,
        RunPhase::Hangar | RunPhase::RunVictory | RunPhase::RunDefeat | RunPhase::DeathReplay | RunPhase::BossIntro
    ) {
        return;
    }
    run.campaign_elapsed_secs += real_time.delta_secs();
}

pub struct RoguelikePlugin;

impl Plugin for RoguelikePlugin {
    fn build(&self, app: &mut App) {
        let active = crate::p0_probe::instant_combat_enabled() && !crate::p0_probe::enabled();
        let saved = openthunder::settings::Settings::load_or_create().plane;
        let start_plane = if active {
            if STARTER_PLANES.contains(&saved.as_str()) {
                saved
            } else {
                STARTER_PLANES[0].to_string()
            }
        } else {
            "P-40E Warhawk".to_string()
        };
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x2026_1225_9999)
            | 1;
        let phase = if active {
            RunPhase::Hangar
        } else {
            RunPhase::InCombat
        };
        app.insert_resource(RoguelikeRun::new_campaign(active, start_plane, seed, phase))
            .add_systems(Update, tick_campaign_timer)
            .add_plugins(crate::rewards::RewardsPlugin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visit_market(starter: &str, seed: u64) -> RoguelikeRun {
        let mut r = RoguelikeRun::new_campaign(true, starter.into(), seed, RunPhase::RouteMap);
        let first = r.map.columns[0][0];
        r.map.nodes[first].tier = RoomTier::BlackMarket;
        assert!(r.enter_map_node(first));
        r
    }

    #[test]
    fn market_draws_three_distinct_aircraft_and_perks_and_does_not_reroll_on_purchase() {
        let mut seen = [false; crate::rewards::BOOK.len()];
        for starter in STARTER_PLANES {
            for seed in 1..=32 {
                let mut r = visit_market(starter, seed);
                let aircraft: Vec<_> = r.shop.plane_offers.iter().map(|o| o.plane_name).collect();
                let perks: Vec<_> = r.shop.reward_offers.iter().map(|o| o.perk).collect();
                assert_eq!((aircraft.len(), perks.len()), (3, 3));
                for i in 0..3 {
                    assert!(!aircraft[..i].contains(&aircraft[i]));
                    assert_eq!(plane_nation(aircraft[i]), r.nation);
                    assert_eq!(planes::tech_rank(aircraft[i]), 1);
                    assert!(!perks[..i].contains(&perks[i]) && r.can_take(perks[i]));
                    seen[perks[i] as usize] = true;
                }
                let price = r.shop.reward_offers[0].price;
                r.gold = price - 1;
                assert!(!r.shop_buy_reward(0));
                assert_eq!(r.gold, price - 1);
                r.gold = 500;
                assert!(r.shop_buy_reward(0));
                assert!(r.equipped(r.active_aircraft(), perks[0]));
                assert!(!r.shop_buy_reward(0));
                assert_eq!(r.gold, 500 - price);
                assert!(r.shop.reward_offers.iter().map(|o| o.perk).eq(perks));
                assert!(r.shop.plane_offers.iter().map(|o| o.plane_name).eq(aircraft));
                r.leave_black_market();
                assert!(!r.shop_buy_plane(1) && !r.shop_buy_reward(1));
            }
        }
        assert!(seen.into_iter().all(|found| found));
    }

    #[test]
    fn market_respects_pilot_limits_and_mod_ownership_when_changing_aircraft() {
        use crate::rewards::Perk::*;
        let mut r = visit_market(STARTER_PLANES[0], 234);
        r.gold = 500;
        r.add_plane_to_squadron("P-36C Hawk").unwrap();
        r.select_squadron_idx(0);
        for (o, perk) in r.shop.reward_offers.iter_mut().zip([Star, Bvvd, Carbon]) {
            o.perk = perk;
        }
        assert!(r.shop_buy_reward(0));
        let after_pilot = r.gold;
        assert!(!r.shop_buy_reward(1));
        assert_eq!(r.gold, after_pilot);
        assert!(!r.shop.reward_offers[1].purchased);
        assert!(r.grant_perk(Carbon));
        assert!(!r.shop_buy_reward(2));
        assert_eq!(r.gold, after_pilot);
        r.select_squadron_idx(1);
        assert!(r.shop_buy_reward(2));
        assert!(r.equipped(r.active_aircraft(), Carbon));
        assert!(r.equipped(r.active_aircraft(), Star));
        for perk in [
            Alpha, Fuel, Tunnel, Proximity, Stalinium, Cryo, Alloy,
            Shield, Booster, Missile, Magic, Turret, Rockets, Chaff, NanoRepair,
        ] {
            assert!(r.grant_perk(perk));
        }
        r.roll_black_market_stock();
        assert_eq!(r.shop.reward_offers.len(), MARKET_SLOTS);
        let before = r.gold;
        assert!(!r.shop_buy_reward(0));
        assert_eq!(r.gold, before);
        r.select_squadron_idx(0);
        assert!(r.shop_buy_reward(0));
    }

    #[test]
    fn paid_scrapping_preserves_pods_and_the_last_aircraft_and_reopens_capacity() {
        use crate::rewards::Perk;
        let mut r = visit_market(STARTER_PLANES[0], 123);
        r.gold = 1000;
        assert!(!r.shop_remove_plane(r.active_aircraft().uid));
        assert!(r.grant_perk(Perk::Shield));
        r.active_aircraft_mut().loadout.pod.as_mut().unwrap().seconds = 12.;
        let first = r.active_aircraft().uid;
        for _ in 1..HANGAR_CAPACITY {
            r.add_plane_to_squadron("P-36C Hawk").unwrap();
        }
        assert!(r.add_plane_to_squadron("P-40E Warhawk").is_none());
        assert!(!r.shop_buy_plane(0) && !r.shop.plane_offers[0].purchased);
        assert_eq!(r.gold, 1000);
        r.select_squadron_idx(4);
        let selected = r.active_aircraft().uid;
        assert!(r.shop_remove_plane(first));
        assert_eq!(r.active_aircraft().uid, selected);
        assert_eq!(r.inventory.rack[0].seconds, 12.);
        assert!(!r.shop_remove_plane(first));
        assert_eq!(r.gold, 955);
        assert!(r.shop_buy_plane(0));
        assert!(r.hangar_full() && r.shop.plane_offers[0].purchased);
        assert_eq!(r.gold, 955 - r.shop.plane_offers[0].price);
        assert_eq!(r.shop_remove_cost(), 60);
        let active = r.active_aircraft().uid;
        r.gold = 59;
        assert!(!r.shop_remove_plane(active));
        r.gold = 60;
        assert!(r.shop_remove_plane(active));
        assert_eq!(r.gold, 0);
        assert!(!r.shop_buy_plane(0));
        assert_eq!(r.player_plane, r.active_aircraft().plane_name);
        assert_ne!(r.preferred_uid, Some(active));
    }

    #[test]
    fn full_hangar_blocks_drops_but_keeps_ace_unlocks_and_non_aircraft_rewards() {
        let mut r = visit_market(STARTER_PLANES[0], 77);
        r.gold = 500;
        for _ in 1..HANGAR_CAPACITY {
            r.add_plane_to_squadron("P-36C Hawk").unwrap();
        }
        assert!(r.shop_buy_reward(1));
        let ids: Vec<_> = r.squadron.iter().map(|a| a.uid).collect();
        r.phase = RunPhase::PostCombatReward;
        r.roll_skirmish_tech_drops();
        assert!(!r.reward_choices.is_empty());
        r.claim_post_combat_plane(0);
        assert_eq!(r.phase, RunPhase::PostCombatReward);
        let gold = r.gold;
        r.skip_post_combat_plane();
        assert_eq!(r.gold, gold + 20);
        assert_eq!(r.ace_reward().unwrap().fallback_upgraded_tier, Some(1));
        assert_eq!(r.active_aircraft().mod_tier, 0);
        r.grant_miniboss_tech_line_plane();
        assert_eq!((r.unlocked_tech_rank, r.active_aircraft().mod_tier), (2, 1));
        while r.active_aircraft_mut().upgrade_full_tier().is_some() {}
        r.grant_miniboss_tech_line_plane();
        assert_eq!(r.unlocked_tech_rank, 3);
        assert_eq!(r.gold, gold + 40);
        assert!(r.squadron.iter().map(|a| a.uid).eq(ids));
    }

    fn spec_by_name(name: &str) -> AircraftSpec {
        AircraftSpec::from_config(
            &openthunder::plane_config::default_planes()
                .into_iter()
                .find(|c| c.name == name)
                .unwrap(),
        )
    }

    #[test]
    fn mission_rules_distinguish_the_leader_and_require_a_real_escape() {
        assert!(!Objective::Intercept.complete(1, 2, false, 2000.));
        assert!(Objective::Intercept.complete(1, 2, true, 20.));
        assert!(!Objective::Breakaway.complete(0, 2, false, 5000.));
        assert!(!Objective::Breakaway.complete(1, 2, false, 1199.9));
        assert!(Objective::Breakaway.complete(1, 2, false, 1200.));
        assert!(!Objective::Sweep.complete(1, 2, true, 8000.));
        for goal in [Objective::Intercept, Objective::Breakaway, Objective::Sweep] {
            assert!(!goal.complete(0, 0, false, f32::INFINITY));
            assert!(goal.complete(2, 2, true, f32::INFINITY));
        }
    }

    #[test]
    fn ten_thousand_routes_have_previewable_starts_and_meaningful_forks() {
        for seed in (1..20_000u64).step_by(2) {
            let mut run = RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), seed, RunPhase::RouteMap);
            let mut variants = Vec::new();
            let original_rng = run.rng_state;
            for (id, expected) in [Objective::Intercept, Objective::Breakaway, Objective::Sweep].into_iter().enumerate() {
                let (goal, enemy) = run.preview_sortie(id).unwrap();
                assert_eq!(goal, expected);
                assert_eq!(enemy.enemies.len(), 2);
                assert!(!variants.contains(&enemy.variant_id));
                variants.push(enemy.variant_id);
            }
            assert_eq!(run.map.nodes.iter().filter(|n| run.radio_stop(n)).count(), 1);
            // Every column transition must stay strictly planar (zero crossing edges,
            // adjacent lanes only) while keeping meaningful cross-tier forks on key layers.
            for col in 0..(MAP_COLUMNS - 2) {
                let mut edges = Vec::new();
                for (u_lane, &id) in run.map.columns[col].iter().enumerate() {
                    for &dst in &run.map.nodes[id].next {
                        let v_lane = dst % 3;
                        assert!(
                            u_lane.abs_diff(v_lane) <= 1,
                            "cross-corridor jump on seed={seed}, col={col}: {u_lane}->{v_lane}"
                        );
                        edges.push((u_lane, v_lane));
                    }
                }
                for (i, &(u1, v1)) in edges.iter().enumerate() {
                    for &(u2, v2) in &edges[i + 1..] {
                        assert!(
                            !((u1 < u2 && v1 > v2) || (u1 > u2 && v1 < v2)),
                            "crossing edges on seed={seed}, col={col}: ({u1}->{v1}) x ({u2}->{v2})"
                        );
                    }
                }
            }
            for col in [0, 1, 4, 7] {
                let forked = run.map.columns[col]
                    .iter()
                    .filter(|&&id| {
                        let out = &run.map.nodes[id].next;
                        let first = run.map.nodes[out[0]].tier;
                        out.iter().any(|&j| run.map.nodes[j].tier != first)
                    })
                    .count();
                let min_forked = if col == 0 { 1 } else { 2 };
                assert!(
                    forked >= min_forked,
                    "seed={seed}, col={col}, forked={forked} < {min_forked}"
                );
            }
            let id = seed as usize % 3;
            let (goal, preview) = run.preview_sortie(id).unwrap();
            assert_eq!(original_rng, run.rng_state);
            assert!(run.enter_map_node(id));
            let actual = run.active_encounter.as_ref().unwrap();
            assert_eq!(run.objective, goal);
            assert_eq!(actual.variant_id, preview.variant_id);
            assert_eq!(actual.bonus_gold_on_win, preview.bonus_gold_on_win);
            for (a, b) in actual.enemies.iter().zip(&preview.enemies) {
                assert_eq!((a.plane_name, a.lateral_m, a.stagger_m, a.alt_offset_m),
                           (b.plane_name, b.lateral_m, b.stagger_m, b.alt_offset_m));
            }
            for &next in &run.map.nodes[id].next {
                if let Some((g, e)) = run.preview_sortie(next) {
                    assert_ne!(g, goal);
                    assert_ne!(e.variant_id, actual.variant_id);
                }
            }
        }
    }

    #[test]
    fn all_starters_can_quick_launch_and_claim_drops() {
        for name in STARTER_PLANES {
            let spec = spec_by_name(name);
            let dmg = DamageModel::new(spec.max_health);
            let player = Aircraft::new(spec);
            let mut run = RoguelikeRun::new_campaign(true, name.into(), 1, RunPhase::Hangar);
            for seed in (1..100u64).step_by(2) {
                run.quick_sortie(name.into(), seed);
                assert_eq!(run.phase, RunPhase::InCombat);
                assert_eq!(run.objective, Objective::Intercept);
                assert!(run.pending_launch_encounter && !run.pending_hangar_refresh);
                assert_eq!(run.active_aircraft().sorties, 1);
                run.on_room_cleared(&player, &dmg, 1);
                assert_eq!(run.kills, 1);
                assert!(!run.reward_choices.is_empty(), "{name}, seed={seed}");
                assert!(run.reward_choices.iter().all(|r| r.tech_rank <= run.unlocked_tech_rank));
                run.skip_post_combat_plane();
                assert_eq!(run.phase, RunPhase::RouteMap);
                assert!(run.reward_choices.is_empty());
            }
        }
    }

    #[test]
    fn full_repair_is_never_wasted_and_quartermaster_gets_dual_service() {
        let name = STARTER_PLANES[0];
        let mut run = RoguelikeRun::new_campaign(true, name.into(), 43, RunPhase::RepairHangar);
        let uid = run.active_aircraft().uid;
        assert!(!run.hangar_repair_aircraft(uid));
        assert_eq!(run.phase, RunPhase::RepairHangar);

        // With Quartermaster, damaged aircraft gets BOTH free repair AND free upgrade in one visit!
        assert!(run.grant_perk(crate::rewards::Perk::Quartermaster));
        run.damage_active_hp(0.35);
        assert!(run.hangar_repair_aircraft(uid));
        assert_eq!(run.phase, RunPhase::RepairHangar);
        assert!(run.hangar_repaired && !run.hangar_upgraded);
        assert!(!run.hangar_repair_aircraft(uid));
        assert!(run.hangar_upgrade_aircraft(uid));
        assert_eq!(run.phase, RunPhase::RouteMap);
        assert_eq!(run.active_aircraft().mod_tier, 1);
    }

    #[test]
    fn all_twelve_redesigned_events_are_playable_at_zero_gold_and_unlock_blue_options() {
        use crate::rewards::Perk::*;
        for variant in 0..12 {
            let mut r = RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 101 + variant as u64, RunPhase::RouteMap);
            r.gold = 0;
            r.phase = RunPhase::RandomEvent;
            let evt = r.build_random_event(variant, 2);
            assert!(evt.choices.len() >= 2, "variant {variant} must have >=2 choices");
            r.active_event = Some(evt);
            let playable = (0..r.active_event.as_ref().unwrap().choices.len())
                .filter(|&i| r.can_choose_event_option(i))
                .count();
            assert!(playable >= 1, "variant {variant} must never soft-lock at 0G with 1 plane");
        }
        // Verify Blue Options unlock dynamically:
        // 1) Shield unlocks blue option in 88mm Flak Corridor (variant 9)
        let mut r = RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 77, RunPhase::RandomEvent);
        assert!(r.grant_perk(Shield));
        let flak = r.build_random_event(9, 2);
        assert!(flak.choices.iter().any(|c| c.is_blue));

        // 2) Organ Transplant in Chop Shop (variant 3) scraps reserve -> 100% repair +1 tier
        let mut r2 = RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 88, RunPhase::RandomEvent);
        r2.add_plane_to_squadron("P-40E Warhawk").unwrap();
        r2.select_squadron_idx(1); // P-40E active, P-36A reserve
        r2.damage_active_hp(0.45);
        let chop = r2.build_random_event(3, 2);
        assert!(chop.choices[0].is_blue);
        r2.active_event = Some(chop);
        r2.apply_event_choice(0);
        assert_eq!(r2.squadron.len(), 1);
        assert_eq!(r2.player_plane, "P-40E Warhawk");
        assert_eq!(r2.hull_percent(), 100);
        assert_eq!(r2.active_aircraft().mod_tier, 1);

        // 3) Red Baron scales low-BR starter aircraft up against high-BR foes
        let mut r3 = RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 99, RunPhase::RouteMap);
        let base_spec = {
            let mut s = spec_by_name(STARTER_PLANES[0]);
            r3.apply_upgrades_to_spec(&mut s);
            s
        };
        assert!(r3.grant_perk(RedBaron));
        r3.active_encounter = Some(build_bigboss_encounter(0));
        let mut boosted = spec_by_name(STARTER_PLANES[0]);
        r3.apply_upgrades_to_spec(&mut boosted);
        assert!(boosted.max_power > base_spec.max_power * 1.8);
        assert!(boosted.guns[0].damage > base_spec.guns[0].damage * 2.0);
    }

    #[test]
    fn radio_scout_is_optional_and_only_removes_one_escort_once() {
        let mut run = RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 111, RunPhase::RouteMap);
        let signal = run.map.nodes.iter().find(|n| run.radio_stop(n)).unwrap().clone();
        run.current_node = Some(signal.id);
        // With 1 aircraft: 2 choices (Assault + Radio Silence)
        assert_eq!(run.roll_random_event(signal.col).choices.len(), 2);
        run.add_plane_to_squadron("P-36C Hawk").unwrap();
        run.select_squadron_idx(0);
        // With reserve aircraft: 3 choices (Assault + Reserve Decoy [Blue] + Radio Silence)
        run.gold = 24;
        run.phase = RunPhase::RandomEvent;
        run.active_event = Some(run.roll_random_event(signal.col));
        assert_eq!(run.active_event.as_ref().unwrap().choices.len(), 3);
        assert!(!run.can_choose_event_option(1)); // needs 25G!
        run.gold = 25;
        assert!(run.can_choose_event_option(1));
        let mut raid = run.clone();
        raid.apply_event_choice(0);
        let spec = spec_by_name(STARTER_PLANES[0]);
        let dmg = DamageModel::new(spec.max_health);
        raid.on_room_cleared(&Aircraft::new(spec), &dmg, 2);
        assert!(raid.jammed_escort);
        run.apply_event_choice(1);
        assert!(run.jammed_escort);
        assert_eq!(run.gold, 0);
        run.current_node = Some(run.map.columns[3][0]);
        let id = run.reachable_nodes()[0];
        assert_eq!(run.preview_sortie(id).unwrap().1.enemies.len(), 1);
        assert!(run.enter_map_node(id));
        assert_eq!(run.active_encounter.as_ref().unwrap().enemies.len(), 1);
        assert_eq!(run.active_aircraft_idx, 0);
        let expected = run.ace_reward().unwrap();
        run.grant_miniboss_tech_line_plane();
        assert_eq!(run.pending_miniboss_grant.as_ref().unwrap().granted_plane, expected.granted_plane);
        assert_eq!(run.preview_sortie(run.map.columns[7][0]).unwrap().1.enemies.len(), 2);
    }

    #[test]
    fn europe_map_has_uniform_poi_depth_all_six_tiers_and_reaches_berlin() {
        for seed in [7_u64, 42, 1337, 99999] {
            let map = SectorMap::generate(seed);
            assert_eq!(MAP_COLUMNS, 11);
            assert_eq!(map.columns[0].len(), 3, "Brittany, Biscay, Iberia starts");
            assert_eq!(map.columns[MAP_COLUMNS - 1].len(), 1, "Single Berlin Big Boss");
            assert_eq!(map.nodes[map.columns[MAP_COLUMNS - 1][0]].tier, RoomTier::BigBoss);

            // All 6 POI tiers must exist on the Europe map!
            for tier in [
                RoomTier::Skirmish,
                RoomTier::Event,
                RoomTier::MiniBoss,
                RoomTier::RepairHangar,
                RoomTier::BlackMarket,
                RoomTier::BigBoss,
            ] {
                assert!(
                    map.nodes.iter().any(|n| n.tier == tier),
                    "missing POI tier {:?} on seed={seed}",
                    tier
                );
            }

            // Every forward edge strictly advances col -> col + 1 (guaranteeing exact same POI count!)
            for node in &map.nodes {
                if node.col + 1 < MAP_COLUMNS {
                    assert!(!node.next.is_empty(), "node {} has dead-end", node.code);
                    for &dst in &node.next {
                        assert_eq!(map.nodes[dst].col, node.col + 1);
                    }
                }
            }

            // Every node reachable from the 3 starting theaters
            let mut visited = vec![false; map.nodes.len()];
            let mut stack = map.columns[0].clone();
            while let Some(u) = stack.pop() {
                if visited[u] {
                    continue;
                }
                visited[u] = true;
                stack.extend(&map.nodes[u].next);
            }
            assert!(visited.iter().all(|&v| v));
        }
    }

    #[test]
    fn berlin_has_one_early_jet_flight_per_nation() {
        let configs = openthunder::plane_config::default_planes();
        let nations = ["Germany", "Great Britain", "USA", "USSR", "Japan"];
        assert_eq!(BERLIN_FLIGHTS.len(), nations.len());
        for (variant, nation) in nations.into_iter().enumerate() {
            let enc = build_bigboss_encounter(variant);
            assert_eq!(enc.variant_id, 300 + variant as u32);
            assert_eq!(enc.tier, RoomTier::BigBoss);
            assert_eq!(enc.enemies.len(), 3);
            let mut callsigns = std::collections::HashSet::new();
            for enemy in &enc.enemies {
                let id = enemy.plane_name;
                assert_eq!(plane_nation(id), nation, "{id}");
                assert!(callsigns.insert(&enemy.callsign_zh), "duplicate callsign for {id}");
                if nation == "Japan" {
                    assert_eq!(id, "Kikka");
                }
                assert!(planes::is_jet(id) && (7.0..=8.0).contains(&plane_br(id)), "{id}");
                let config = configs.iter().find(|c| c.name == id).unwrap();
                let spec = AircraftSpec::from_config(config);
                assert!(spec.is_jet && spec.static_thrust > 0.0 && !spec.guns.is_empty(), "{id}");
                assert!(enemy.callsign_zh.contains(planes::display_name(id, true)));
                assert!(enemy.callsign_ascii.contains(id));
            }
        }
    }

    #[test]
    fn berlin_preview_and_briefing_roll_all_five_flights() {
        let mut flights = std::collections::HashSet::new();
        for seed in (1..256).step_by(2) {
            let mut run = RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), seed, RunPhase::RouteMap);
            run.current_node = Some(run.map.columns[MAP_COLUMNS - 2][0]);
            let berlin = run.map.columns[MAP_COLUMNS - 1][0];
            let (objective, preview) = run.preview_sortie(berlin).unwrap();
            assert_eq!(objective, Objective::Sweep);
            assert!(run.enter_map_node(berlin));
            assert_eq!(run.phase, RunPhase::Briefing);
            let encounter = run.active_encounter.as_ref().unwrap();
            assert_eq!(encounter.variant_id, preview.variant_id);
            flights.insert(encounter.variant_id);
        }
        assert_eq!(flights, (300..=304).collect());
    }

    #[test]
    fn enemy_difficulty_preserves_stock_stats_and_champion_ai_curve() {
        let p40_spec = spec_by_name("P-40E Warhawk");
        // Act I Skirmish (col 0..=3): ai_skill in 0.55..=0.70, all other stats stock 1.00
        for col in 0..=3 {
            for v in 0..4 {
                let enc = build_skirmish_encounter(v, col);
                for e in &enc.enemies {
                    assert!((0.55..=0.70).contains(&e.ai_skill), "Act I col={col} skill={}", e.ai_skill);
                    assert_eq!(e.hp_mult, 1.0);
                    assert_eq!(e.power_mult, 1.0);
                    assert_eq!(e.roll_mult, 1.0);
                    assert_eq!(e.gun_damage_mult, 1.0);
                    assert_eq!(e.gun_spread_mult(), 1.0);
                    assert_eq!(e.effective_gun_damage_mult(&p40_spec), 1.0);
                }
            }
        }
        // Act II Skirmish (col 5..=6): ai_skill in 0.75..=0.85, stock 1.00
        for col in [5, 6] {
            for v in 0..4 {
                let enc = build_skirmish_encounter(v, col);
                for e in &enc.enemies {
                    assert!((0.75..=0.85).contains(&e.ai_skill), "Act II col={col} skill={}", e.ai_skill);
                    assert_eq!((e.hp_mult, e.power_mult, e.roll_mult, e.gun_damage_mult), (1.0, 1.0, 1.0, 1.0));
                }
            }
        }
        // Act III Skirmish (col 8) & MiniBosses (col 4, 7): ai_skill in 0.88..=0.95, stock 1.00
        for v in 0..4 {
            for e in &build_skirmish_encounter(v, 8).enemies {
                assert!((0.88..=0.95).contains(&e.ai_skill), "Act III skill={}", e.ai_skill);
                assert_eq!((e.hp_mult, e.power_mult, e.roll_mult, e.gun_damage_mult), (1.0, 1.0, 1.0, 1.0));
            }
            for col in [4, 7] {
                for e in &build_miniboss_encounter(v, col).enemies {
                    assert!((0.88..=0.95).contains(&e.ai_skill), "MiniBoss col={col} skill={}", e.ai_skill);
                    assert_eq!((e.hp_mult, e.power_mult, e.roll_mult, e.gun_damage_mult), (1.0, 1.0, 1.0, 1.0));
                }
            }
        }
        // Berlin flagships keep full Champion AI and the same stock engine settings as escorts.
        for v in 0..BERLIN_FLIGHTS.len() {
            let enc = build_bigboss_encounter(v);
            let boss = &enc.enemies[0];
            assert_eq!(boss.rank, EnemyRank::BigBoss);
            assert_eq!(boss.ai_skill, 1.0);
            assert_eq!(boss.power_mult, 1.0);
            assert_eq!((boss.hp_mult, boss.roll_mult, boss.gun_damage_mult), (1.0, 1.0, 1.0));
            let base = crate::ai::AiPolicyParams::for_plane(boss.plane_name);
            let got = boss.ai_params(boss.plane_name);
            assert_eq!(got.gun_fire_range, base.gun_fire_range);
            assert_eq!(got.bnz_energy_adv, base.bnz_energy_adv);
            assert_eq!(got.accel_lead_gain, base.accel_lead_gain);
            for escort in &enc.enemies[1..] {
                assert_eq!(escort.power_mult, 1.0);
                assert_eq!((escort.hp_mult, escort.roll_mult, escort.gun_damage_mult), (1.0, 1.0, 1.0));
                assert!((0.88..=0.95).contains(&escort.ai_skill));
            }
        }
    }

    #[test]
    fn equal_width_corridors_are_monotonic_and_well_spaced() {
        let to_vis = |(lon, lat): (f32, f32)| Vec2::new(lon * 0.965, lat);
        // 1. All 3 corridors progress strictly east and north at every step.
        for f in 0..3 {
            for col in 0..(MAP_COLUMNS - 1) {
                let (lon0, lat0, _, _) = FRONT_WAYPOINTS[f][col];
                let (lon1, lat1, _, _) = FRONT_WAYPOINTS[f][col + 1];
                assert!(lon1 > lon0 + 1.0, "front {f} col {col} must move east");
                assert!(lat1 > lat0 + 0.1, "front {f} col {col} must move north");
            }
        }
        // 2. Parallel corridors keep near-equal perpendicular widths across Western/Central Europe.
        for col in 0..=6 {
            let v0 = to_vis((FRONT_WAYPOINTS[0][col].0, FRONT_WAYPOINTS[0][col].1));
            let v1 = to_vis((FRONT_WAYPOINTS[1][col].0, FRONT_WAYPOINTS[1][col].1));
            let v2 = to_vis((FRONT_WAYPOINTS[2][col].0, FRONT_WAYPOINTS[2][col].1));
            let v1n = to_vis((FRONT_WAYPOINTS[1][col + 1].0, FRONT_WAYPOINTS[1][col + 1].1));
            let tan = (v1n - v1).normalize();
            let perp = Vec2::new(-tan.y, tan.x);
            let w01 = (v0 - v1).dot(perp).abs();
            let w12 = (v2 - v1).dot(perp).abs();
            let ratio = w01 / w12;
            assert!(
                (0.95..=1.05).contains(&ratio),
                "col {col} corridor widths uneven: w01={w01:.2}, w12={w12:.2}"
            );
            assert!(
                (3.1..=3.9).contains(&w01) && (3.1..=3.9).contains(&w12),
                "col {col} corridor width out of band: w01={w01:.2}, w12={w12:.2}"
            );
        }
        // 3. Every adjacent cross-lane bridge moves cleanly forward-east (no vertical/backward hops).
        for col in 0..(MAP_COLUMNS - 2) {
            for (a, b) in [(0, 1), (1, 0), (1, 2), (2, 1)] {
                let dlon = FRONT_WAYPOINTS[b][col + 1].0 - FRONT_WAYPOINTS[a][col].0;
                assert!(dlon >= 0.45, "bridge col {col} {a}->{b} dlon={dlon:.2}");
            }
        }
        // 4. All 31 pins clear the 26 px repulsion radius even at compact 800x400 overview scale.
        let unit = 400.0 / 21.6;
        let mut pts = Vec::new();
        for col in 0..(MAP_COLUMNS - 1) {
            for f in 0..3 {
                pts.push(to_vis((FRONT_WAYPOINTS[f][col].0, FRONT_WAYPOINTS[f][col].1)) * unit);
            }
        }
        pts.push(to_vis((FRONT_WAYPOINTS[0][MAP_COLUMNS - 1].0, FRONT_WAYPOINTS[0][MAP_COLUMNS - 1].1)) * unit);
        for i in 0..pts.len() {
            for j in 0..i {
                assert!(
                    pts[i].distance(pts[j]) >= 28.0,
                    "pins {i} and {j} too close at 800x400: {:.1}px",
                    pts[i].distance(pts[j])
                );
            }
        }
    }

    #[test]
    fn tech_tree_covers_all_53_planes_and_enforces_rank_locks_and_miniboss_direct_promotion() {
        // 1. Every single plane in PLANES appears in TECH_TREE_LINES exactly once, in Rank 1..=9!
        let mut seen = std::collections::HashSet::new();
        for line in planes::TECH_TREE_LINES {
            for &(pid, rank) in line.planes {
                assert!((1..=9).contains(&rank), "{pid} must be in valid Rank I..IX");
                assert!(planes::find(pid).is_some(), "{pid} missing from PLANES");
                assert!(seen.insert(pid), "duplicate {pid} in TECH_TREE_LINES");
            }
        }
        assert_eq!(seen.len(), planes::PLANES.len(), "tech tree must cover all aircraft!");

        // 2. For all 5 nations: verify Rank I lock, Mini-Boss direct line promotion, and HP parity!
        for &starter in &STARTER_PLANES {
            let mut run = RoguelikeRun::new_campaign(true, starter.into(), 2026, RunPhase::RouteMap);
            let nation = run.nation;
            assert_eq!(run.unlocked_tech_rank, 1);
            assert_eq!(run.max_owned_rank(), 1);

            // Unified HP parity check: Stock player HP multiplier == 1.00, pilot_damage_mult == 1.00!
            assert!((run.active_aircraft().max_hp_multiplier(&run.buffs) - 1.0).abs() < 1e-4);
            assert!((run.buffs.pilot_damage_mult - 1.0).abs() < 1e-4);

            // Skirmish BEFORE Mini-Boss 1: strictly Rank I ONLY (same-line next or parallel lines)!
            run.roll_skirmish_tech_drops();
            assert!(!run.reward_choices.is_empty());
            for offer in &run.reward_choices {
                assert_eq!(plane_nation(offer.plane_name), nation);
                assert_eq!(
                    offer.tech_rank, 1,
                    "Skirmish before Mini-Boss MUST NOT drop Rank II+ ({} is Rank {})",
                    offer.plane_name, offer.tech_rank
                );
            }

            // Black Market BEFORE Mini-Boss 1: strictly Rank I ONLY!
            run.roll_black_market_stock();
            for o in &run.shop.plane_offers {
                assert_eq!(plane_nation(o.plane_name), nation);
                assert_eq!(planes::tech_rank(o.plane_name), 1);
            }

            // Mini-Boss 1 victory: NO lottery! Unlocks Rank II & directly grants next plane on active line!
            let active_before = run.player_plane.clone();
            let expected_next = planes::next_in_tech_line(&active_before).unwrap();
            let before_len = run.squadron.len();
            run.grant_miniboss_tech_line_plane();
            assert_eq!(run.unlocked_tech_rank, 2);
            assert!(run.reward_choices.is_empty(), "Mini-Boss must grant directly without lottery!");
            let grant = run.pending_miniboss_grant.as_ref().expect("direct grant recorded");
            assert_eq!(grant.granted_plane, expected_next.plane_id);
            assert_eq!(run.squadron.len(), before_len + 1);
            run.acknowledge_miniboss_grant();

            // Skirmish AFTER Mini-Boss 1: may drop Rank I..II, NEVER Rank III!
            run.roll_skirmish_tech_drops();
            for offer in &run.reward_choices {
                assert_eq!(plane_nation(offer.plane_name), nation);
                assert!(
                    offer.tech_rank <= 2,
                    "Skirmish before Mini-Boss 2 must NOT drop Rank III ({})",
                    offer.plane_name
                );
            }

            // Mini-Boss 2 victory: unlocks Rank III!
            run.grant_miniboss_tech_line_plane();
            assert_eq!(run.unlocked_tech_rank, 3);
            assert!(run.pending_miniboss_grant.is_some());
        }
    }

    #[test]
    fn repair_hangar_full_tier_upgrade_and_no_free_post_combat_repair() {
        let mut run = RoguelikeRun::new_campaign(true, "P-36A Hawk".into(), 42, RunPhase::RouteMap);
        let spec = spec_by_name("P-36A Hawk");
        let ac = Aircraft::new(spec.clone());
        let mut dmg = DamageModel::new(spec.max_health * run.active_aircraft().max_hp_multiplier(&run.buffs));
        dmg.apply_damage(AircraftPart::LeftWing, 80.0);

        run.active_encounter = Some(build_skirmish_encounter(0, 0));
        run.phase = RunPhase::InCombat;
        run.on_room_cleared(&ac, &dmg, 2);

        // Must enter PostCombatReward with gold earned & persistent battle damage!
        assert_eq!(run.phase, RunPhase::PostCombatReward);
        assert!(run.last_gold_earned >= 40);
        assert!(run.hull_percent() < 100, "post-combat must NOT auto-repair!");

        // Repair Hangar -> full repair restores 100%, full tier upgrade installs all 3 mods of Tier I!
        let uid = run.squadron[0].uid;
        assert!(run.hangar_repair_aircraft(uid));
        assert_eq!(run.hull_percent(), 100);
        assert!(run.hangar_upgrade_aircraft(uid));
        assert_eq!(run.squadron[0].mod_tier, 1);
        assert_eq!(run.squadron[0].installed_mods.len(), 3);
    }

    #[test]
    fn briefing_opposing_airfields_ellipsoid_and_champion_ai_climb_prediction() {
        let mut spec_he112 = spec_by_name("He 112 B-0");
        let mut spec_biplane = spec_by_name("I-153 M-62");
        let mut spec_superprop = spec_by_name("P-51H-5-NA");
        let buffs = CampaignBuffs::default();
        OwnedAircraft::new(1, "He 112 B-0".into()).apply_upgrades_to_spec(&buffs, &mut spec_he112);
        OwnedAircraft::new(2, "I-153 M-62".into()).apply_upgrades_to_spec(&buffs, &mut spec_biplane);
        OwnedAircraft::new(3, "P-51H-5-NA".into()).apply_upgrades_to_spec(&buffs, &mut spec_superprop);

        let enc = build_miniboss_encounter(0, 4); // Bf 109 E-4 + He 112
        let lookup = |name: &str| {
            openthunder::plane_config::default_planes()
                .into_iter()
                .find(|c| c.name == name)
                .map(|c| AircraftSpec::from_config(&c))
        };

        let low_plan = BriefingPlan { alt_frac: 0.0, azimuth_deg: 0.0, ..default() };
        let high_plan = BriefingPlan { alt_frac: 1.0, azimuth_deg: 0.0, ..default() };
        let side_plan = BriefingPlan { alt_frac: 0.5, azimuth_deg: 45.0, ..default() };

        let e_low = low_plan.evaluate_encounter(&spec_superprop, 0.0, &enc.enemies, lookup);
        let e_high = high_plan.evaluate_encounter(&spec_superprop, 0.0, &enc.enemies, lookup);
        let e_side = side_plan.evaluate_encounter(&spec_superprop, 0.0, &enc.enemies, lookup);

        // Player ellipsoid is centered at friendly_airfield facing enemy_airfield!
        assert!(e_high.player_pos.y > e_low.player_pos.y + 800.0, "steep climb gains huge altitude");
        assert!(e_high.entry_speed_mps < e_low.entry_speed_mps - 30.0, "higher climb = slower entry IAS");
        assert!(e_high.standoff_dist_m > e_low.standoff_dist_m + 500.0, "steeper climb advances less horizontally -> farther standoff");
        assert!(e_side.standoff_dist_m > e_low.standoff_dist_m, "forward side-climb flanks out cleanly");

        // Switching aircraft keeps BOTH virtual airfields fixed while scaling the forward climb ellipsoid!
        let he112_top = high_plan.evaluate_encounter(&spec_he112, 0.0, &enc.enemies, lookup);
        let biplane_top = high_plan.evaluate_encounter(&spec_biplane, 0.0, &enc.enemies, lookup);
        assert!(
            (e_high.friendly_airfield - he112_top.friendly_airfield).length() < 0.01,
            "friendly virtual airfield must stay fixed when switching player aircraft"
        );
        assert!(
            e_high.player_r_vert > he112_top.player_r_vert + 500.0,
            "P-51H vertical climb ellipsoid ({:.0}m) should tower over He 112 B-0 ({:.0}m)",
            e_high.player_r_vert,
            he112_top.player_r_vert
        );
        let biplane_low = low_plan.evaluate_encounter(&spec_biplane, 0.0, &enc.enemies, lookup);
        assert!(
            e_high.player_r_horiz > biplane_top.player_r_horiz + 1200.0
                && e_high.player_r_vert > biplane_top.player_r_vert + 100.0
                && e_high.specific_energy_m > biplane_top.specific_energy_m + 200.0
                && e_low.specific_energy_m > biplane_low.specific_energy_m + 900.0,
            "P-51H ellipsoid (H={:.0}m, V={:.0}m, Es_hi={:.0}m, Es_lo={:.0}m) should outclass I-153 biplane (H={:.0}m, V={:.0}m, Es_hi={:.0}m, Es_lo={:.0}m)",
            e_high.player_r_horiz,
            e_high.player_r_vert,
            e_high.specific_energy_m,
            e_low.specific_energy_m,
            biplane_top.player_r_horiz,
            biplane_top.player_r_vert,
            biplane_top.specific_energy_m,
            biplane_low.specific_energy_m
        );
        // Champion AI climb preference: BnZ Bf 109 climbs steeper than pure-turn A6M3 Zero!
        let (c_109, _, _) = champion_ai_climb_preference("Bf 109 G-6", EnemyRank::MiniBoss, 0.7);
        let (c_zero, _, _) = champion_ai_climb_preference("A6M3 Zero", EnemyRank::Regular, 0.5);
        assert!(c_109 > c_zero + 0.15, "Bf 109 Champion AI should climb higher than A6M3 Zero ({c_109} vs {c_zero})");
    }
}
