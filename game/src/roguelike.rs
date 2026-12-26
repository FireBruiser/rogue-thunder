//! Slay-the-Spire × WWII Air-Combat Roguelike Core Engine:
//!
//! * **Squadron Collection (`OwnedAircraft`)**: Collect nation-locked WWII fighters
//!   across BR 1.3–6.7 into your personal Squadron Hangar instead of overwriting
//!   your plane. Battle damage persists across sorties (NO post-combat free repair!).
//! * **WWII Europe Theater Map (`SectorMap`)**: Slay-the-Spire multi-path DAG over
//!   real European geography — choose starting bases in **Ireland**, **Corsica**,
//!   or **North Africa**, fighting through **uniform 10-POI routes** toward
//!   **Berlin (Final Boss)**!
//! * **Pre-combat briefing**: Choose an aircraft in the squadron list, inspect
//!   the opposing formation and select an entry on the approach chart. Higher
//!   entries trade speed and closing distance for altitude.
//! * **Nation-Locked Post-Combat Drops & Gold (`PostCombatReward`)**: Every combat
//!   awards random Gold + 3 same-nation aircraft choices (`±1.0 BR` after Skirmish,
//!   guaranteed `+2.0+ BR` slot after Mini-Boss).
//! * **Repair Hangar (`RepairHangar`)**: Pick one plane in your squadron to either
//!   **Repair to 100%** OR **Max out an entire Mod Tier (all 3 mods at once)**!
//! * **Black Market (`BlackMarket`)**: Spend Gold to remove a plane, buy from 3
//!   same-nation planes (`[-1.0, +2.0] BR`), or buy a full Mod Tier upgrade!
//! * **Death Replay (`DeathReplay`)**: 2s Killer Cam -> looping God's-Eye 10s
//!   slow-mo replay with instant next-run interrupt!

use bevy::prelude::*;
use openthunder::planes::{self, PlaneRarity};

use crate::aircraft::{Aircraft, AircraftSpec};
use crate::damage::{AircraftPart, DamageModel};
use crate::pilot::CrewSkills;

/// Uniform route depth: Layer 0 (3 starting theaters) -> Layers 1..=9 -> Layer 10 (Berlin Big Boss).
pub const MAP_COLUMNS: usize = 11;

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
    /// 黑市商店 · 金币购买飞机 / 整级升级 / 拆解删机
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

/// A squadron kit can be acquired once per run instead of an aircraft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKit {
    Boost, Streamline, Belts, Cooling, Roll, Armour,
}
impl FieldKit {
    const ALL: [Self; 6] = [Self::Boost, Self::Streamline, Self::Belts, Self::Cooling, Self::Roll, Self::Armour];

    pub fn card(self, cjk: bool) -> (&'static str, &'static str) {
        match (self, cjk) {
            (Self::Boost, true) => ("超压供油", "抢高更快，滚转稍重。引擎出力 +12%  /  滚转率 -5%"),
            (Self::Streamline, true) => ("低阻整流罩", "利于高速脱离。阻力 -10%  /  备弹 -12%"),
            (Self::Belts, true) => ("重型弹链", "短点射更致命。火力 +20%  /  备弹 -18%"),
            (Self::Cooling, true) => ("风冷枪套", "持续射击更久。散热 +45%  /  阻力 +3%"),
            (Self::Roll, true) => ("轻量副翼", "左右换向更快。滚转率 +18%  /  机体耐久 -6%"),
            (Self::Armour, true) => ("座舱背甲", "保护飞行员。飞行员受伤 -30%  /  阻力 +3%"),
            (Self::Boost, false) => ("Overboost", "Power +12% / roll -5%"),
            (Self::Streamline, false) => ("Fairings", "Drag -10% / ammo -12%"),
            (Self::Belts, false) => ("Heavy belts", "Damage +20% / ammo -18%"),
            (Self::Cooling, false) => ("Cooling jacket", "Cooling +45% / drag +3%"),
            (Self::Roll, false) => ("Light ailerons", "Roll +18% / HP -6%"),
            (Self::Armour, false) => ("Cockpit plate", "Pilot damage -30% / drag +3%"),
        }
    }

    fn install(self, b: &mut CampaignBuffs) {
        match self {
            Self::Boost => { b.power_mult *= 1.12; b.roll_mult *= 0.95; }
            Self::Streamline => { b.drag_mult *= 0.90; b.ammo_mult *= 0.88; }
            Self::Belts => { b.damage_mult *= 1.20; b.ammo_mult *= 0.82; }
            Self::Cooling => { b.cooling_mult *= 1.45; b.drag_mult *= 1.03; }
            Self::Roll => { b.roll_mult *= 1.18; b.hp_mult *= 0.94; }
            Self::Armour => { b.pilot_damage_mult *= 0.70; b.drag_mult *= 1.03; }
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
                "设施功能: 盟军前线秘密野战维修机库（免费 1 次整备）\n可选方案: 从机库选 1 架战机 → 【完全修满 100% 耐久】 或 【整级升满一整级 3 件改装】！"
            }
            (RoomTier::RepairHangar, false) => {
                "Facility: Forward Repair Hangar (1 free service)\nPick 1 squadron plane: Full 100% Repair OR Upgrade 1 entire Mod Tier (all 3 mods)!"
            }
            (RoomTier::BlackMarket, true) => {
                "设施功能: 欧洲地下黑市军火商（消耗金币）\n供应物资: ① 本国已解锁科技等级战机三选一 ② 单机购买整级改装 ③ 拆解删除冗余战机"
            }
            (RoomTier::BlackMarket, false) => {
                "Facility: European Black Market (spend Gold)\nStock: Unlocked-rank same-nation planes, full-tier upgrade, or remove plane"
            }
            (RoomTier::BigBoss, true) => {
                "终极目标: 德国柏林核心空域 · 末代螺旋桨最高统帅联队\n进入简报后派出你最强完全体王牌机决战柏林！"
            }
            (RoomTier::BigBoss, false) => {
                "Final Objective: Berlin Airspace Command Wing\nDeploy your strongest upgraded superprop for the finale!"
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
}

#[derive(Clone, Debug)]
pub struct ShopPlaneOffer {
    pub plane_name: &'static str,
    pub br: f32,
    pub br_delta: f32,
    pub price: u32,
    pub purchased: bool,
}

#[derive(Clone, Debug, Default)]
pub struct BlackMarketStock {
    pub plane_offers: Vec<ShopPlaneOffer>,
    pub selected_upgrade_uid: Option<u64>,
    pub selected_remove_uid: Option<u64>,
    pub upgrades_bought_here: u32,
    pub removal_used_here: bool,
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

#[derive(Clone, Copy, Debug)]
pub enum EventEffect {
    UpgradeActiveTierAndGold { bonus_gold: u32 },
    PilotCockpitArmor { mult: f32, g_bonus: f32 },
    PermanentPower { mult: f32, hull_delta: f32 },
    PermanentFirepower { dmg_mult: f32, spread_mult: f32, roll_mult: f32 },
    PermanentAirframe { hp_mult: f32, roll_mult: f32, drag_mult: f32 },
    PermanentCoolingAmmo { cooling_mult: f32, ammo_mult: f32 },
    GrantGold { amount: u32 },
    PrototypeNationDrop,
    HullRepair { frac: f32 },
    FlakDamageOnly { dmg_frac: f32 },
    NextRoomPenalty { power_mult: f32, ammo_mult: f32, alt_bonus_m: f32, hull_delta: f32 },
    RiskRaidLoot { dmg_frac: f32, bonus_dmg: f32, bonus_gold: u32 },
    ScoutRadio,
    TriggerAmbushFight { bonus_dmg_on_win: f32, bonus_gold_on_win: u32 },
}

#[derive(Clone, Debug)]
pub struct EventChoice {
    pub title_zh: String,
    pub title_ascii: String,
    pub effect_zh: String,
    pub effect_ascii: String,
    pub flavor_zh: String,
    pub is_risky: bool,
    pub effect: EventEffect,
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
    pub last_gold_earned: u32,
    pub removals_purchased: u32,
    pub campaign_elapsed_secs: f32,

    // --- WWII Europe Route Map State ---
    pub map: SectorMap,
    pub current_node: Option<usize>,
    pub selected_node: Option<usize>,
    pub active_encounter: Option<ActiveEncounter>,
    pub active_event: Option<ActiveEvent>,
    pub selected_event_idx: usize,
    pub seen_variants: Vec<u32>,
    pub objective: Objective,
    pub field_offer: Option<FieldKit>,
    pub field_kits: Vec<FieldKit>,
    pub seen_events: Vec<u32>,
    pub rooms_cleared: u32,
    pub events_visited: u32,
    pub kills: u32,
    pub mini_bosses_defeated: u32,
    pub defeat_cause: String,

    // --- Pre-combat briefing plan ---
    pub briefing: BriefingPlan,

    // --- Post-Combat Aircraft Drop / Mini-Boss Direct Grant, Repair Hangar & Black Market ---
    pub reward_choices: Vec<PlaneDropOffer>,
    pub pending_miniboss_grant: Option<MiniBossDirectGrant>,
    pub selected_reward_idx: usize,
    pub hangar_selected_uid: Option<u64>,
    pub shop: BlackMarketStock,

    // --- Persistent Squadron Buffs & UI Banner ---
    pub buffs: CampaignBuffs,
    pub status_banner: String,

    // --- Signals Consumed by Encounter Manager (`p0_probe.rs`) ---
    pub pending_launch_encounter: bool,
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
            active_aircraft_idx: 0,
            next_aircraft_uid: 2,
            preferred_uid: None,
            jammed_escort: false,
            last_skirmish: None,
            player_plane: start_plane,
            unlocked_tech_rank: 1,
            gold: 30,
            last_gold_earned: 0,
            removals_purchased: 0,
            campaign_elapsed_secs: 0.0,
            map,
            current_node: None,
            selected_node: first_sel,
            active_encounter: None,
            active_event: None,
            selected_event_idx: 0,
            seen_variants: Vec::new(),
            objective: Objective::Sweep,
            field_offer: None,
            field_kits: Vec::new(),
            seen_events: Vec::new(),
            rooms_cleared: 0,
            events_visited: 0,
            kills: 0,
            mini_bosses_defeated: 0,
            defeat_cause: String::new(),
            briefing: BriefingPlan::default(),
            reward_choices: Vec::new(),
            pending_miniboss_grant: None,
            selected_reward_idx: 0,
            hangar_selected_uid: Some(1),
            shop: BlackMarketStock::default(),
            buffs: CampaignBuffs::default(),
            status_banner: String::new(),
            pending_launch_encounter: false,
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

    pub fn add_plane_to_squadron(&mut self, plane_name: &str) -> u64 {
        let uid = self.next_aircraft_uid;
        self.next_aircraft_uid += 1;
        self.squadron.push(OwnedAircraft::new(uid, plane_name.to_string()));
        // Auto-highlight newly collected higher-BR plane while keeping all previous planes!
        if plane_br(plane_name) > self.active_aircraft().br() {
            self.active_aircraft_idx = self.squadron.len() - 1;
            self.player_plane = plane_name.to_string();
        }
        self.pending_hangar_refresh = true;
        uid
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

    pub fn apply_upgrades_to_spec(&self, spec: &mut AircraftSpec) {
        self.active_aircraft().apply_upgrades_to_spec(&self.buffs, spec);
    }

    pub fn apply_to_crew(&self, crew: &mut CrewSkills) {
        self.active_aircraft().apply_to_crew(&self.buffs, crew);
    }

    pub fn apply_carryover_to_player(&self, ac: &mut Aircraft, dmg: &mut DamageModel) {
        self.active_aircraft().apply_carryover(&self.buffs, ac, dmg);
    }

    // ------------------------------------------------------------------------
    // Opening Positive Event (3 Upgrades Before Choosing European Theater!)
    // ------------------------------------------------------------------------

    pub fn roll_opening_event(&mut self) {
        let scenario_idx = self.rand_usize(4);
        let (title_zh, title_ascii, narrative_zh, narrative_ascii) = match scenario_idx {
            0 => (
                "战前有利奇遇 · 欧洲战区总司令部先遣嘉奖",
                "OPENING BLESSING: European HQ Allocation",
                "在从布列塔尼、比斯开湾或伊比利亚发起反攻柏林的行动前，战区司令部为你批准了一项优先中队强化。请从三项方案中任选其一！",
                "Before launching your strike toward Berlin, HQ authorizes 1 of 3 permanent squadron upgrades!",
            ),
            1 => (
                "战前有利奇遇 · 传奇教官临行特训",
                "OPENING BLESSING: Ace Instructor Pre-Flight",
                "一位击落过 40 架敌机的老王牌在停机坪拦下了你的中队，亲自调校座机与座舱防护。任选一项开局强化！",
                "A legendary 40-kill ace meets your squadron on the tarmac. Claim 1 of 3 opening perks!",
            ),
            2 => (
                "战前有利奇遇 · 后勤总站秘密增配",
                "OPENING BLESSING: Secret Depot Shipment",
                "夜航运输机卸下了几箱实验型航空部件与军费补给。趁出击前挑走最契合你战术风格的一套装备！",
                "A midnight transport dropped experimental parts & war funds. Pick 1 of 3 upgrades!",
            ),
            _ => (
                "战前有利奇遇 · 情报局前线专项支援",
                "OPENING BLESSING: Intel Wing Tactical Support",
                "情报部门已标出通往柏林的欧洲空域防线与秘密黑市位置，并为你的中队附赠了一项战前专项支援！",
                "Intel mapped the corridors to Berlin and delivered a tactical support package. Pick 1 of 3!",
            ),
        };

        let mut pool = opening_blessing_pool();
        for i in (1..pool.len()).rev() {
            let j = self.rand_usize(i + 1);
            pool.swap(i, j);
        }
        pool.truncate(3);

        self.active_event = Some(ActiveEvent {
            event_id: 900 + scenario_idx as u32,
            tone: EventTone::Positive,
            title_zh: title_zh.into(),
            title_ascii: title_ascii.into(),
            narrative_zh: narrative_zh.into(),
            narrative_ascii: narrative_ascii.into(),
            choices: pool,
        });
        self.selected_event_idx = 0;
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
        self.field_offer = None;
        node.visited = true;

        self.current_node = Some(node_id);
        self.selected_node = None;
        self.status_banner.clear();

        match tier {
            RoomTier::Event => {
                self.events_visited += 1;
                let evt = self.roll_random_event(col);
                self.seen_events.push(evt.event_id);
                self.active_event = Some(evt);
                self.selected_event_idx = 0;
                self.phase = RunPhase::RandomEvent;
                true
            }
            RoomTier::RepairHangar => {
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
        self.active_aircraft_mut().sorties += 1;
        self.phase = RunPhase::InCombat;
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
        self.selected_reward_idx = 0;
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
        self.selected_reward_idx = 0;

        if let Some(target) = chosen {
            let line_meta = nation_lines
                .iter()
                .find(|l| l.line_idx == target.line_idx)
                .copied();
            self.add_plane_to_squadron(target.plane_id);
            self.pending_miniboss_grant = Some(MiniBossDirectGrant {
                from_plane: active_name,
                granted_plane: target.plane_id,
                granted_rank: target.rank,
                line_name_zh: line_meta.map_or("主研发线", |l| l.name_zh),
                line_name_ascii: line_meta.map_or("Research Line", |l| l.name_ascii),
                newly_unlocked_rank,
                fallback_upgraded_tier: None,
            });
        } else {
            // Entire nation tech tree already owned up to Rank III pinnacle: award +1 free Full Mod Tier!
            let upg = self.active_aircraft_mut().upgrade_full_tier();
            let line_meta = nation_lines
                .iter()
                .find(|l| l.line_idx == active_line_idx)
                .copied();
            let current_static = planes::find(&active_name).map_or(STARTER_PLANES[0], |p| p.id);
            self.pending_miniboss_grant = Some(MiniBossDirectGrant {
                from_plane: active_name,
                granted_plane: current_static,
                granted_rank: self.unlocked_tech_rank,
                line_name_zh: line_meta.map_or("主研发线", |l| l.name_zh),
                line_name_ascii: line_meta.map_or("Research Line", |l| l.name_ascii),
                newly_unlocked_rank,
                fallback_upgraded_tier: upg,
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
            if let Some(t) = grant.fallback_upgraded_tier {
                format!(
                    "★ 王牌晋升：{} 已为本线顶级战机，免费升满至 {} 级改装！{}",
                    grant.granted_plane, t, rank_msg
                )
            } else {
                format!(
                    "★ 科技树直通晋升：{} → {} [{}] 已直接编入机库！{}",
                    grant.from_plane,
                    grant.granted_plane,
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
        self.add_plane_to_squadron(offer.plane_name);
        self.reward_choices.clear();
        let banner = format!(
            "★ 新机入库：{} [{} · BR {:.1}] 已编入你的中队机库（当前共 {} 架）！",
            offer.plane_name,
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
        self.gold += 20;
        self.reward_choices.clear();
        self.return_to_route_map("跳过收编新机，回收航空备件获得额外 +20 金币！".into());
    }

    // ------------------------------------------------------------------------
    // Forward Repair Hangar POI (Req #3 — Repair 100% OR Upgrade 1 Full Tier!)
    // ------------------------------------------------------------------------

    pub fn hangar_repair_aircraft(&mut self, uid: u64) -> bool {
        let Some(plane) = self.squadron.iter_mut().find(|a| a.uid == uid) else {
            return false;
        };
        if !plane.is_damaged(&self.buffs) {
            return false;
        }
        plane.repair_full();
        let name = plane.plane_name.clone();
        self.mark_current_node_cleared();
        self.return_to_route_map(format!("★ 维修机库整备完成：{} 已完全修复至 100% 耐久！", name));
        true
    }

    pub fn hangar_upgrade_aircraft(&mut self, uid: u64) -> bool {
        let Some(plane) = self.squadron.iter_mut().find(|a| a.uid == uid) else {
            return false;
        };
        let Some(new_tier) = plane.upgrade_full_tier() else {
            return false;
        };
        let name = plane.plane_name.clone();
        self.mark_current_node_cleared();
        let spaded = if new_tier >= 4 { "【★完全体达成!】" } else { "" };
        self.return_to_route_map(format!(
            "★ 机库整级改装完成：{} 晋升至 {} 级全满（3项改装同步装机）{spaded}！",
            name, new_tier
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
        45 + self.removals_purchased * 15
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
        let mut picks: Vec<&'static str> = Vec::with_capacity(3);
        for p in unowned_top
            .into_iter()
            .chain(unowned_low.into_iter())
            .chain(owned_unlocked.into_iter())
        {
            if picks.len() >= 3 {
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
                    br_delta: delta,
                    price,
                    purchased: false,
                }
            })
            .collect();

        let default_upg = self
            .squadron
            .iter()
            .find(|a| a.can_upgrade_tier())
            .map(|a| a.uid);
        let default_rem = self
            .squadron
            .iter()
            .min_by(|a, b| a.br().total_cmp(&b.br()))
            .map(|a| a.uid);

        self.shop = BlackMarketStock {
            plane_offers,
            selected_upgrade_uid: default_upg,
            selected_remove_uid: default_rem,
            upgrades_bought_here: 0,
            removal_used_here: false,
        };
    }

    pub fn shop_buy_plane(&mut self, offer_idx: usize) -> bool {
        let Some(offer) = self.shop.plane_offers.get(offer_idx) else {
            return false;
        };
        if offer.purchased || self.gold < offer.price {
            return false;
        }
        let name = offer.plane_name;
        let price = offer.price;
        self.gold -= price;
        self.shop.plane_offers[offer_idx].purchased = true;
        self.add_plane_to_squadron(name);
        self.status_banner = format!(
            "★ 黑市购机成功：花费 {} 金币将 {} [BR {:.1}] 收入机库！",
            price,
            name,
            plane_br(name)
        );
        true
    }

    pub fn shop_buy_upgrade(&mut self, uid: u64) -> bool {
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
        self.gold -= cost;
        let new_tier = self.squadron[idx].upgrade_full_tier().unwrap_or(4);
        let name = self.squadron[idx].plane_name.clone();
        self.shop.upgrades_bought_here += 1;
        self.status_banner = format!(
            "★ 黑市改装成功：花费 {} 金币将 {} 升至 {} 级全满！",
            cost, name, new_tier
        );
        true
    }

    pub fn shop_remove_plane(&mut self, uid: u64) -> bool {
        if self.squadron.len() <= 1 || self.shop.removal_used_here {
            return false;
        }
        let cost = self.shop_remove_cost();
        if self.gold < cost {
            return false;
        }
        let Some(idx) = self.squadron.iter().position(|a| a.uid == uid) else {
            return false;
        };
        self.gold -= cost;
        self.removals_purchased += 1;
        self.shop.removal_used_here = true;
        let removed = self.squadron.remove(idx);
        if self.preferred_uid == Some(uid) { self.preferred_uid = None; }
        if idx < self.active_aircraft_idx { self.active_aircraft_idx -= 1; }
        if self.active_aircraft_idx >= self.squadron.len() {
            self.active_aircraft_idx = self.squadron.len() - 1;
        }
        self.player_plane = self.squadron[self.active_aircraft_idx].plane_name.clone();
        self.shop.selected_remove_uid = self.squadron.first().map(|a| a.uid);
        self.shop.selected_upgrade_uid = self
            .squadron
            .iter()
            .find(|a| a.can_upgrade_tier())
            .map(|a| a.uid);
        self.pending_hangar_refresh = true;
        self.status_banner = format!(
            "◆ 黑市拆解完成：花费 {} 金币移除 {}（当前机库 {} 架）",
            cost,
            removed.plane_name,
            self.squadron.len()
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
    // Random Events Resolution
    // ------------------------------------------------------------------------

    /// One marked radio opportunity in the first act. Other events keep their
    /// own draw pool so this cannot be offered again once the route is chosen.
    pub fn radio_stop(&self, n: &MapNode) -> bool {
        let mut rng = Lcg::new(self.seed ^ 0x5A17_3011);
        n.tier == RoomTier::Event && n.col == 1 + rng.usize_below(3)
    }

    fn roll_random_event(&mut self, col: usize) -> ActiveEvent {
        if self.current_node.is_some_and(|id| self.radio_stop(&self.map.nodes[id])) {
            let mut evt = build_random_event(11, col, self.nation);
            if let Some(scout) = self.squadron.iter().find(|a| a.uid != self.active_aircraft().uid)
                .filter(|_| self.gold >= 30)
            {
                evt.choices.push(EventChoice {
                    title_zh: "派备用机定位电台".into(),
                    title_ascii: "Send reserve scout".into(),
                    effect_zh: format!("花费 30 G，派 {} 出动。避开伏击，下一场王牌战少一架护航机。", scout.plane_name),
                    effect_ascii: format!("-30 G. Send {} to skip the ambush and remove one ace escort.", scout.plane_name),
                    flavor_zh: "侦察机将在下一站前归队。".into(),
                    is_risky: false,
                    effect: EventEffect::ScoutRadio,
                });
            }
            return evt;
        }
        let total = 11usize;
        let unseen: Vec<usize> = (0..total)
            .filter(|&i| !self.seen_events.contains(&(500 + i as u32)))
            .collect();
        let pick = if !unseen.is_empty() {
            unseen[self.rand_usize(unseen.len())]
        } else {
            self.rand_usize(total)
        };
        build_random_event(pick, col, self.nation)
    }

    pub fn apply_event_choice(&mut self, idx: usize) {
        let Some(evt) = self.active_event.clone() else {
            self.return_to_route_map(String::new());
            return;
        };
        let Some(choice) = evt.choices.get(idx).cloned() else {
            return;
        };
        if matches!(choice.effect, EventEffect::ScoutRadio) && (self.gold < 30 || self.squadron.len() < 2) {
            return;
        }
        let is_opening = self.phase == RunPhase::OpeningEvent;
        self.active_event = None;

        if !is_opening {
            self.mark_current_node_cleared();
        }

        let banner = match choice.effect {
            EventEffect::UpgradeActiveTierAndGold { bonus_gold } => {
                self.gold += bonus_gold;
                if let Some(t) = self.active_aircraft_mut().upgrade_full_tier() {
                    let name = self.active_aircraft().plane_name.clone();
                    self.buffs.badges.push(format!("{name} +{t}级"));
                    format!(
                        "★ 奇遇收获：{} 免费升满至 {} 级改装，并获赠 +{} 金币！",
                        name, t, bonus_gold
                    )
                } else {
                    self.gold += 50;
                    format!("★ 奇遇收获：主机已完全体，改为获得 +{} 金币！", bonus_gold + 50)
                }
            }
            EventEffect::PilotCockpitArmor { mult, g_bonus } => {
                self.buffs.pilot_damage_mult = (self.buffs.pilot_damage_mult * mult).clamp(0.35, 1.0);
                self.buffs.g_tol_bonus += g_bonus;
                if let Some(ref mut fracs) = self.active_aircraft_mut().part_integrity {
                    fracs[AircraftPart::Pilot.index()] = 1.0;
                }
                self.buffs.badges.push("防弹座舱".into());
                format!("★ 座舱强化：全中队飞行员抗击打大幅提升，过载耐受 +{:.1}G！", g_bonus)
            }
            EventEffect::PermanentPower { mult, hull_delta } => {
                self.buffs.power_mult *= mult;
                if hull_delta > 0.0 {
                    self.heal_active_hp(hull_delta);
                } else if hull_delta < 0.0 {
                    self.damage_active_hp(-hull_delta);
                }
                self.buffs.badges.push(format!("出力+{:.0}%", (mult - 1.0) * 100.0));
                if hull_delta < 0.0 {
                    format!(
                        "◆ 实验超压生效：全中队引擎出力永久 +{:.0}%，主机承受 {:.0}% 负荷损伤！",
                        (mult - 1.0) * 100.0,
                        -hull_delta * 100.0
                    )
                } else {
                    format!("★ 动力升级：全中队引擎出力永久 +{:.0}%！", (mult - 1.0) * 100.0)
                }
            }
            EventEffect::PermanentFirepower { dmg_mult, spread_mult, roll_mult } => {
                self.buffs.damage_mult *= dmg_mult;
                self.buffs.spread_mult *= spread_mult;
                self.buffs.roll_mult *= roll_mult;
                self.buffs.badges.push(format!("火力+{:.0}%", (dmg_mult - 1.0) * 100.0));
                format!("★ 火力精校：全中队机炮毁伤永久 +{:.0}%，弹道散布优化！", (dmg_mult - 1.0) * 100.0)
            }
            EventEffect::PermanentAirframe { hp_mult, roll_mult, drag_mult } => {
                self.buffs.hp_mult *= hp_mult;
                self.buffs.roll_mult *= roll_mult;
                self.buffs.drag_mult *= drag_mult;
                self.buffs.badges.push("结构强化".into());
                "★ 机体强化：全中队气动外形与翼梁结构获得永久升级！".into()
            }
            EventEffect::PermanentCoolingAmmo { cooling_mult, ammo_mult } => {
                self.buffs.cooling_mult *= cooling_mult;
                self.buffs.ammo_mult *= ammo_mult;
                self.buffs.badges.push("散热/扩容".into());
                "★ 后勤升级：全中队枪管散热与备弹上限永久提升！".into()
            }
            EventEffect::GrantGold { amount } => {
                self.gold += amount;
                self.buffs.badges.push(format!("军费+{amount}G"));
                format!("★ 军费空投：获得 +{} 金币，可在黑市商店购买高阶战机或整级改装！", amount)
            }
            EventEffect::PrototypeNationDrop => {
                self.last_gold_earned = 35;
                self.gold += 35;
                self.roll_skirmish_tech_drops();
                self.status_banner = format!(
                    "★ 秘密转场机库！免费获得 +35 金币并可按当前已解锁科技等级（{}）挑选本国战机入库！",
                    planes::rank_label(self.unlocked_tech_rank, true)
                );
                self.phase = RunPhase::PostCombatReward;
                return;
            }
            EventEffect::HullRepair { frac } => {
                if frac >= 0.99 {
                    self.active_aircraft_mut().repair_full();
                } else {
                    self.heal_active_hp(frac);
                }
                format!("★ 野战抢修：当前主机耐久恢复 +{:.0}%！", frac * 100.0)
            }
            EventEffect::FlakDamageOnly { dmg_frac } => {
                self.damage_active_hp(dmg_frac);
                format!("▲ 穿越防空火网：当前主机承受 {:.0}% 结构战损！", dmg_frac * 100.0)
            }
            EventEffect::NextRoomPenalty { power_mult, ammo_mult, alt_bonus_m, hull_delta } => {
                self.buffs.next_room_power_mult *= power_mult;
                self.buffs.next_room_ammo_mult *= ammo_mult;
                self.buffs.next_room_alt_bonus_m += alt_bonus_m;
                if hull_delta < 0.0 {
                    self.damage_active_hp(-hull_delta);
                } else if hull_delta > 0.0 {
                    self.heal_active_hp(hull_delta);
                }
                if alt_bonus_m > 50.0 {
                    format!("◆ 借强气流爬升：下场空战进场半球额外获得 +{:.0}m 高度优势！", alt_bonus_m)
                } else if power_mult < 0.99 {
                    format!("▲ 负面影响：下场空战引擎出力暂时下降 {:.0}%！", (1.0 - power_mult) * 100.0)
                } else {
                    "▲ 抛弃副挂脱险：机体无损，下场备弹临时缩减 20%！".into()
                }
            }
            EventEffect::RiskRaidLoot { dmg_frac, bonus_dmg, bonus_gold } => {
                self.damage_active_hp(dmg_frac);
                self.buffs.damage_mult *= 1.0 + bonus_dmg;
                self.gold += bonus_gold;
                self.buffs.badges.push("突袭赏金".into());
                format!(
                    "◆ 险中求胜：承受 {:.0}% 防空擦伤，缴获 +{} 金币且全中队火力永久 +{:.0}%！",
                    dmg_frac * 100.0,
                    bonus_gold,
                    bonus_dmg * 100.0
                )
            }
            EventEffect::ScoutRadio => {
                self.gold -= 30;
                self.jammed_escort = true;
                "侦察机已归队，电台已定位。下一场王牌战少一架护航机。".into()
            }
            EventEffect::TriggerAmbushFight { bonus_dmg_on_win, bonus_gold_on_win } => {
                let col = self.current_col();
                let base = if col <= 3 { 100 } else if col <= 6 { 120 } else { 140 };
                let mut enc = build_skirmish_encounter(self.pick_unseen_variant(base, 4), col);
                self.seen_variants.push(enc.variant_id);
                self.objective = Objective::Sweep;
                self.last_skirmish = Some(self.objective);
                enc.title_zh = format!("▲ 突发伏击战 · {}", enc.title_zh);
                enc.title_ascii = format!("AMBUSH: {}", enc.title_ascii);
                enc.subtitle_zh = "击破电台守军，下一场王牌战将少一架护航机。".into();
                enc.subtitle_ascii = "Win to cut one escort from the next ace flight.".into();
                enc.bonus_dmg_on_win = bonus_dmg_on_win;
                enc.bonus_gold_on_win = bonus_gold_on_win;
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
        let (base, objective) = match node.tier {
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
                (if col <= 3 { 100 } else if col <= 6 { 120 } else { 140 }, goal)
            }
            RoomTier::MiniBoss => (if col <= 4 { 200 } else { 220 }, Objective::Sweep),
            RoomTier::BigBoss => (300, Objective::Sweep),
            _ => return None,
        };
        let available: Vec<usize> = (0..4).filter(|i| !self.seen_variants.contains(&(base + *i as u32))).collect();
        let variant = if available.is_empty() {
            (rng.usize_below(4) + lane) % 4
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

    pub fn claim_kit(&mut self) {
        if self.phase != RunPhase::PostCombatReward || self.pending_miniboss_grant.is_some() {
            return;
        }
        if let Some(kit) = self.field_offer.take() {
            kit.install(&mut self.buffs);
            self.field_kits.push(kit);
            self.reward_choices.clear();
            self.return_to_route_map(format!("全中队已装备 {}", kit.card(true).0));
        }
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
    /// - Preserves EXACT surviving damage into the sortie aircraft (NO auto-repair! Req #3).
    /// - Awards random Gold + 3 same-nation aircraft drops (Req #5 & #7).
    pub fn on_room_cleared(
        &mut self,
        _player_ac: &Aircraft,
        player_dmg: &DamageModel,
        kills_this_room: u32,
    ) {
        self.kills += kills_this_room;
        self.rooms_cleared += 1;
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

        let (tier, bonus_dmg, bonus_gold) = self
            .active_encounter
            .as_ref()
            .map(|e| (e.tier, e.bonus_dmg_on_win, e.bonus_gold_on_win))
            .unwrap_or((RoomTier::Skirmish, 0.0, 0));

        if self.current_node.is_some_and(|id| self.radio_stop(&self.map.nodes[id])) {
            self.jammed_escort = true;
        }
        if bonus_dmg > 0.0 {
            self.buffs.damage_mult *= 1.0 + bonus_dmg;
            self.buffs.badges.push(format!("伏击赏金+{:.0}%", bonus_dmg * 100.0));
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
        let earned = base_gold + bonus_gold;
        self.last_gold_earned = earned;
        self.gold += earned;

        if is_miniboss {
            self.grant_miniboss_tech_line_plane();
        } else {
            self.roll_skirmish_tech_drops();
            let choices: Vec<_> = FieldKit::ALL.into_iter()
                .filter(|k| !self.field_kits.contains(k))
                .collect();
            if !choices.is_empty() {
                self.field_offer = Some(choices[self.rand_usize(choices.len())]);
            }
        }
        self.phase = RunPhase::PostCombatReward;
    }

    fn heal_active_hp(&mut self, frac: f32) {
        if let Some(ref mut fracs) = self.active_aircraft_mut().part_integrity {
            let mut all_full = true;
            for f in fracs.iter_mut() {
                *f = (*f + frac).min(1.0);
                if *f < 0.995 {
                    all_full = false;
                }
            }
            if all_full {
                self.active_aircraft_mut().part_integrity = None;
            }
        }
    }

    fn damage_active_hp(&mut self, frac: f32) {
        let arr = self
            .active_aircraft_mut()
            .part_integrity
            .get_or_insert([1.0; AircraftPart::ALL.len()]);
        for &part in &AircraftPart::AIRFRAME {
            let idx = part.index();
            arr[idx] = (arr[idx] - frac).max(0.25);
        }
    }

    fn mark_current_node_cleared(&mut self) {
        if let Some(id) = self.current_node {
            if let Some(node) = self.map.nodes.get_mut(id) {
                node.cleared = true;
            }
        }
    }

    fn return_to_route_map(&mut self, banner: String) {
        self.field_offer = None;
        self.status_banner = banner;
        let next = self.reachable_nodes();
        self.selected_node = next.first().copied();
        self.phase = RunPhase::RouteMap;
        self.pending_hangar_refresh = true;
    }
}

// ============================================================================
// Opening Positive Event Blessing Pool (3 Randomly Offered Before Europe Map!)
// ============================================================================

fn opening_blessing_pool() -> Vec<EventChoice> {
    vec![
        EventChoice {
            title_zh: "首发机改装".into(),
            title_ascii: "Starter Full Tier I + War Funds".into(),
            effect_zh: "首发机升至 I 级改装，获得 45 金币".into(),
            effect_ascii: "Max Tier I mods on starter + 45 Gold".into(),
            flavor_zh: "抢跑起跑线，直奔第一座黑市与王牌战区！".into(),
            is_risky: false,
            effect: EventEffect::UpgradeActiveTierAndGold { bonus_gold: 45 },
        },
        EventChoice {
            title_zh: "黑市军费".into(),
            title_ascii: "Black Market Special War Chest".into(),
            effect_zh: "立即获得 120 金币".into(),
            effect_ascii: "Instant +120 Gold for Black Market".into(),
            flavor_zh: "重金招兵买马，第一时间扩充你的欧洲王牌机库！".into(),
            is_risky: false,
            effect: EventEffect::GrantGold { amount: 120 },
        },
        EventChoice {
            title_zh: "防弹座舱".into(),
            title_ascii: "Squadron Armored Cockpits".into(),
            effect_zh: "全队飞行员减伤 42%  /  抗荷 +1.5G".into(),
            effect_ascii: "Squadron pilot dmg -42% | +1.5G tolerance".into(),
            flavor_zh: "防止迎头对射时被敌机一发狙杀飞行员！".into(),
            is_risky: false,
            effect: EventEffect::PilotCockpitArmor { mult: 0.58, g_bonus: 1.5 },
        },
        EventChoice {
            title_zh: "高辛烷值燃油".into(),
            title_ascii: "150-Octane High-Boost Fuel".into(),
            effect_zh: "全队引擎功率 +10%".into(),
            effect_ascii: "Permanent +10% engine power for entire squadron".into(),
            flavor_zh: "简报阶段抢占更高进场能量与俯冲势能！".into(),
            is_risky: false,
            effect: EventEffect::PermanentPower { mult: 1.10, hull_delta: 0.0 },
        },
        EventChoice {
            title_zh: "高爆对空弹链".into(),
            title_ascii: "Precision Air-Target Belts".into(),
            effect_zh: "全队火力 +15%  /  散布 -15%".into(),
            effect_ascii: "Squadron gun dmg +15% | Spread -15%".into(),
            flavor_zh: "快速击破敌机油箱与主翼，大幅压缩每场空战耗时！".into(),
            is_risky: false,
            effect: EventEffect::PermanentFirepower { dmg_mult: 1.15, spread_mult: 0.85, roll_mult: 1.0 },
        },
        EventChoice {
            title_zh: "机体强化".into(),
            title_ascii: "Reinforced Wing Spars & Armor".into(),
            effect_zh: "全队耐久 +24%  /  滚转率 +5%".into(),
            effect_ascii: "Squadron max HP +24% | Roll +5%".into(),
            flavor_zh: "降低持续多场作战的战损积累！".into(),
            is_risky: false,
            effect: EventEffect::PermanentAirframe { hp_mult: 1.24, roll_mult: 1.05, drag_mult: 1.0 },
        },
        EventChoice {
            title_zh: "气动抛光".into(),
            title_ascii: "Mirror-Polish Aerodynamic Wax".into(),
            effect_zh: "全队阻力 -8%  /  滚转 +10%  /  耐久 +6%".into(),
            effect_ascii: "Squadron drag -8% | Roll +10% | HP +6%".into(),
            flavor_zh: "极速与高速存能显著跃升！".into(),
            is_risky: false,
            effect: EventEffect::PermanentAirframe { hp_mult: 1.06, roll_mult: 1.10, drag_mult: 0.92 },
        },
    ]
}

// ============================================================================
// 12 European Theater Mystery Events (5 Positive / 3 Mixed / 4 Negative)
// ============================================================================

fn build_random_event(variant: usize, col: usize, nation: &str) -> ActiveEvent {
    let nat_zh = planes::nation_short_zh(nation);
    match variant % 12 {
        0 => ActiveEvent {
            event_id: 500,
            tone: EventTone::Positive,
            title_zh: "盟军秘密野战空投站".into(),
            title_ascii: "Allied Secret Supply Drop".into(),
            narrative_zh: "你在欧陆低云下发现一处友军秘密空投场，地勤为你准备了两套紧急补给方案。".into(),
            narrative_ascii: "A concealed forward drop zone offers immediate upgrades or gold.".into(),
            choices: vec![
                EventChoice {
                    title_zh: "领取黑市军费箱 (+85 金币)".into(),
                    title_ascii: "Claim War Chest (+85 Gold)".into(),
                    effect_zh: "立即获得 +85 金币，可用于黑市购机或买整级改装".into(),
                    effect_ascii: "+85 Gold for Black Market".into(),
                    flavor_zh: "灵活扩充你的欧洲机库！".into(),
                    is_risky: false,
                    effect: EventEffect::GrantGold { amount: 85 },
                },
                EventChoice {
                    title_zh: "主机全面大修恢复至 100%".into(),
                    title_ascii: "Full 100% Airframe Overhaul".into(),
                    effect_zh: "当前主机耐久与飞行员状态立刻恢复 100%".into(),
                    effect_ascii: "100% full hull & pilot restore".into(),
                    flavor_zh: "省下一次进维修机库的机会！".into(),
                    is_risky: false,
                    effect: EventEffect::HullRepair { frac: 1.0 },
                },
            ],
        },
        1 => ActiveEvent {
            event_id: 501,
            tone: EventTone::Positive,
            title_zh: "王牌地勤大师野战精调".into(),
            title_ascii: "Master Mechanic Field Tune-Up".into(),
            narrative_zh: "一位资深王牌机械师主动为你的中队调校机炮交汇与散热管路。".into(),
            narrative_ascii: "A veteran chief mechanic offers to tune your squadron's guns or cooling.".into(),
            choices: vec![
                EventChoice {
                    title_zh: "全中队精校炮组交汇点".into(),
                    title_ascii: "Harmonize Squadron Guns".into(),
                    effect_zh: "全中队火力永久 +12%  |  射击散布 -18%".into(),
                    effect_ascii: "Squadron +12% dmg & -18% spread".into(),
                    flavor_zh: "所有机库战机同步受益！".into(),
                    is_risky: false,
                    effect: EventEffect::PermanentFirepower { dmg_mult: 1.12, spread_mult: 0.82, roll_mult: 1.0 },
                },
                EventChoice {
                    title_zh: "改装高效散热与扩容弹鼓".into(),
                    title_ascii: "Upgraded Radiators & Ammo".into(),
                    effect_zh: "全中队散热永久 +30%  |  备弹上限 +30%".into(),
                    effect_ascii: "Squadron cooling +30% | Ammo +30%".into(),
                    flavor_zh: "持久狗斗永不卡壳！".into(),
                    is_risky: false,
                    effect: EventEffect::PermanentCoolingAmmo { cooling_mult: 1.30, ammo_mult: 1.30 },
                },
            ],
        },
        2 => ActiveEvent {
            event_id: 502,
            tone: EventTone::Positive,
            title_zh: format!("欧洲秘密【{nat_zh}】原型机库"),
            title_ascii: format!("Secret {nation} Prototype Hangar"),
            narrative_zh: format!("你在隐蔽山谷发现一座秘密转场机库，里面停放着尚未列装前线的【{nat_zh}】高阶战机！"),
            narrative_ascii: format!("A hidden hangar holds advanced {nation} prototype aircraft ready to join your squadron!"),
            choices: vec![
                EventChoice {
                    title_zh: format!("立刻征召 1 架【{nat_zh}】同级战机入库！"),
                    title_ascii: format!("Recruit {nation} Tech-Tree Fighter!"),
                    effect_zh: "按当前已解锁科技树等级开启本国战机挑选 + 35 金币！".into(),
                    effect_ascii: "Pick an unlocked-rank same-nation fighter + 35 Gold!".into(),
                    flavor_zh: "直接飞跃权重阶梯！".into(),
                    is_risky: false,
                    effect: EventEffect::PrototypeNationDrop,
                },
                EventChoice {
                    title_zh: "拆解原型机强化全中队动力".into(),
                    title_ascii: "Salvage Prototype Engine Tech".into(),
                    effect_zh: "全中队引擎出力永久 +9% + 当前主机抢修 35%".into(),
                    effect_ascii: "Squadron +9% power + 35% repair".into(),
                    flavor_zh: "全队共享顶尖动力红利！".into(),
                    is_risky: false,
                    effect: EventEffect::PermanentPower { mult: 1.09, hull_delta: 0.35 },
                },
            ],
        },
        3 => ActiveEvent {
            event_id: 503,
            tone: EventTone::Positive,
            title_zh: "座舱防弹风挡与飞行员医疗站".into(),
            title_ascii: "Armored Glass & Flight Surgeon".into(),
            narrative_zh: "前沿机场刚运抵一批最新防弹风挡与飞行员抗荷护具。".into(),
            narrative_ascii: "A forward field station received armored windshields and G-training gear.".into(),
            choices: vec![
                EventChoice {
                    title_zh: "加装全中队防弹座舱与抗荷训练".into(),
                    title_ascii: "Install Cockpit Armor + G-Training".into(),
                    effect_zh: "飞行员受击减伤 38%  |  抗荷 +1.4G  |  飞行员回满".into(),
                    effect_ascii: "Pilot dmg -38% | +1.4G | Full pilot HP".into(),
                    flavor_zh: "远离被一发狙杀飞行员的噩梦！".into(),
                    is_risky: false,
                    effect: EventEffect::PilotCockpitArmor { mult: 0.62, g_bonus: 1.4 },
                },
                EventChoice {
                    title_zh: "强化双翼主梁与蒙皮".into(),
                    title_ascii: "Reinforce Squadron Wing Spars".into(),
                    effect_zh: "全中队耐久上限 +18%  |  滚转率 +8%".into(),
                    effect_ascii: "Squadron Max HP +18% | Roll +8%".into(),
                    flavor_zh: "攻防兼备，硬刚柏林王牌！".into(),
                    is_risky: false,
                    effect: EventEffect::PermanentAirframe { hp_mult: 1.18, roll_mult: 1.08, drag_mult: 0.98 },
                },
            ],
        },
        4 => ActiveEvent {
            event_id: 504,
            tone: EventTone::Positive,
            title_zh: "欧陆高空顺风喷流".into(),
            title_ascii: "European Jetstream Tailwind".into(),
            narrative_zh: "气象站为你规划了完美的顺风爬升走廊，进场能量半球大幅抬升！".into(),
            narrative_ascii: "Meteorology plots a jetstream corridor boosting your next briefing altitude!".into(),
            choices: vec![
                EventChoice {
                    title_zh: "借顺风抬升下场出击半球 (+380m)".into(),
                    title_ascii: "Ride Jetstream (+380m Next Briefing)".into(),
                    effect_zh: "下场飞行简报出击高度额外 +380m + 主机小修 25%".into(),
                    effect_ascii: "+380m briefing dome next fight + 25% repair".into(),
                    flavor_zh: "居高临下直接俯冲碾压！".into(),
                    is_risky: false,
                    effect: EventEffect::NextRoomPenalty { power_mult: 1.0, ammo_mult: 1.0, alt_bonus_m: 380.0, hull_delta: 0.25 },
                },
                EventChoice {
                    title_zh: "全中队气动修形抛光".into(),
                    title_ascii: "Squadron Aerodynamic Polish".into(),
                    effect_zh: "全中队寄生阻力永久 -7%  |  滚转率 +6%".into(),
                    effect_ascii: "Squadron -7% drag & +6% roll".into(),
                    flavor_zh: "永久拉满能量保持率！".into(),
                    is_risky: false,
                    effect: EventEffect::PermanentAirframe { hp_mult: 1.04, roll_mult: 1.06, drag_mult: 0.93 },
                },
            ],
        },
        5 => ActiveEvent {
            event_id: 505,
            tone: EventTone::Mixed,
            title_zh: "低空突袭轴心国军火列车".into(),
            title_ascii: "Low-Alt Raid on Axis Supply Train".into(),
            narrative_zh: "铁路线上发现一列满载军费与弹药的武装列车，但四周架设着密集 20mm 高炮！".into(),
            narrative_ascii: "An armored Axis supply train rolls below under AA protection.".into(),
            choices: vec![
                EventChoice {
                    title_zh: "冒险俯冲扫射缴获战利品".into(),
                    title_ascii: "Risk AA Fire for Gold & Ammo".into(),
                    effect_zh: "当前主机承受 20% 擦伤 → 获得 +75 金币 + 全中队永久火力 +12%！".into(),
                    effect_ascii: "Take 20% AA dmg -> +75 Gold + 12% permanent gun dmg!".into(),
                    flavor_zh: "高风险高回报，富贵险中求！".into(),
                    is_risky: true,
                    effect: EventEffect::RiskRaidLoot { dmg_frac: 0.20, bonus_dmg: 0.12, bonus_gold: 75 },
                },
                EventChoice {
                    title_zh: "高空绕飞保存实力".into(),
                    title_ascii: "Stay High & Conserve Airframe".into(),
                    effect_zh: "零风险安全通过，获得侦察情报赏金 +25 金币".into(),
                    effect_ascii: "Safe bypass + 25 recon Gold".into(),
                    flavor_zh: "稳扎稳打，避免无谓战损。".into(),
                    is_risky: false,
                    effect: EventEffect::GrantGold { amount: 25 },
                },
            ],
        },
        6 => ActiveEvent {
            event_id: 506,
            tone: EventTone::Mixed,
            title_zh: "实验型超压甲醇喷射燃料".into(),
            title_ascii: "Experimental Overboost Methanol".into(),
            narrative_zh: "缴获一桶实验级超高标号喷射液，注入后引擎推力暴涨，但会对主机造成热损伤。".into(),
            narrative_ascii: "Experimental overboost fuel gives massive power at the cost of hull wear.".into(),
            choices: vec![
                EventChoice {
                    title_zh: "强行加注超压燃料！".into(),
                    title_ascii: "Inject Experimental Boost".into(),
                    effect_zh: "全中队引擎出力永久 +14%  |  代价：当前主机受损 18%".into(),
                    effect_ascii: "Squadron +14% power | Cost: -18% active plane HP".into(),
                    flavor_zh: "把全队推重比拉爆！".into(),
                    is_risky: true,
                    effect: EventEffect::PermanentPower { mult: 1.14, hull_delta: -0.18 },
                },
                EventChoice {
                    title_zh: "倒卖给黑市换取军费 (+55 金币)".into(),
                    title_ascii: "Sell Fuel to Smugglers (+55 Gold)".into(),
                    effect_zh: "零风险获得 +55 金币".into(),
                    effect_ascii: "Safe +55 Gold".into(),
                    flavor_zh: "换成实打实的军费最稳妥。".into(),
                    is_risky: false,
                    effect: EventEffect::GrantGold { amount: 55 },
                },
            ],
        },
        7 => ActiveEvent {
            event_id: 507,
            tone: EventTone::Mixed,
            title_zh: "坠毁王牌战机残骸搜寻".into(),
            title_ascii: "Downed Ace Wreckage Salvage".into(),
            narrative_zh: "山坡上躺着一架刚迫降的王牌机残骸，机炮与航空仪表完好无损。".into(),
            narrative_ascii: "A freshly downed ace wreck lies below with intact cannons & parts.".into(),
            choices: vec![
                EventChoice {
                    title_zh: "移植重炮枪管（略增翼重）".into(),
                    title_ascii: "Mount Salvaged Heavy Barrels".into(),
                    effect_zh: "全中队火力永久 +16%，散布 -10%  |  代价：滚转率 -4%".into(),
                    effect_ascii: "Squadron +16% dmg & -10% spread | Cost: -4% roll".into(),
                    flavor_zh: "火力至上主义！".into(),
                    is_risky: true,
                    effect: EventEffect::PermanentFirepower { dmg_mult: 1.16, spread_mult: 0.90, roll_mult: 0.96 },
                },
                EventChoice {
                    title_zh: "拆解精密零件换修补与金币".into(),
                    title_ascii: "Salvage Spare Parts (+40% HP)".into(),
                    effect_zh: "无副作用，当前主机耐久恢复 +40%".into(),
                    effect_ascii: "Safe +40% hull repair".into(),
                    flavor_zh: "修好爱机迎战下一战区！".into(),
                    is_risky: false,
                    effect: EventEffect::HullRepair { frac: 0.40 },
                },
            ],
        },
        8 => ActiveEvent {
            event_id: 508,
            tone: EventTone::Negative,
            title_zh: "▲ 误入德军 88mm 高炮防空火力网！".into(),
            title_ascii: "! 88MM FLAK BARRAGE ZONE !".into(),
            narrative_zh: "密集的 88mm 高炮黑烟在编队四周炸开！立即抉择突围方式以减少损失！".into(),
            narrative_ascii: "Dense 88mm AA flak bursts erupt around your wing! Choose your escape!".into(),
            choices: vec![
                EventChoice {
                    title_zh: "压低机头全速硬闯".into(),
                    title_ascii: "Power Straight Through Flak".into(),
                    effect_zh: "当前主机承受 22% 破片战损，无其他负面惩罚".into(),
                    effect_ascii: "Take 22% shrapnel dmg on active plane".into(),
                    flavor_zh: "硬扛破片保节奏！".into(),
                    is_risky: true,
                    effect: EventEffect::FlakDamageOnly { dmg_frac: 0.22 },
                },
                EventChoice {
                    title_zh: "紧急抛弃副挂减重拉升".into(),
                    title_ascii: "Jettison Gear & Climb Out".into(),
                    effect_zh: "无伤脱险！代价：下场空战备弹暂时 -20%".into(),
                    effect_ascii: "Zero hull dmg | Cost: -20% ammo next fight".into(),
                    flavor_zh: "保住机体完整！".into(),
                    is_risky: false,
                    effect: EventEffect::NextRoomPenalty { power_mult: 1.0, ammo_mult: 0.80, alt_bonus_m: 0.0, hull_delta: 0.0 },
                },
                EventChoice {
                    title_zh: "剧烈蛇形机动规避".into(),
                    title_ascii: "Violent Evasive Jinking".into(),
                    effect_zh: "仅受 12% 轻伤，但引擎过劳使下场出力暂时 -8%".into(),
                    effect_ascii: "12% hull wear | Cost: -8% power next fight".into(),
                    flavor_zh: "折中保命方案。".into(),
                    is_risky: false,
                    effect: EventEffect::NextRoomPenalty { power_mult: 0.92, ammo_mult: 1.0, alt_bonus_m: 0.0, hull_delta: -0.12 },
                },
            ],
        },
        9 => ActiveEvent {
            event_id: 509,
            tone: EventTone::Negative,
            title_zh: "▲ 阿尔卑斯超级暴风雪雷云！".into(),
            title_ascii: "! ALPINE SUPERCELL STORM !".into(),
            narrative_zh: "狂暴的冰雹雷云封锁航线，机翼在剧烈乱流中结冰颤抖！".into(),
            narrative_ascii: "A monstrous Alpine storm wall blocks the corridor with violent windshear!".into(),
            choices: vec![
                EventChoice {
                    title_zh: "硬穿风暴眼借强上升气流爬升".into(),
                    title_ascii: "Punch Through Storm Eye".into(),
                    effect_zh: "当前主机受损 18%，但下场简报出击高度额外 +280m！".into(),
                    effect_ascii: "-18% HP, but +280m altitude next briefing!".into(),
                    flavor_zh: "化危为机直扑敌机头顶！".into(),
                    is_risky: true,
                    effect: EventEffect::NextRoomPenalty { power_mult: 1.0, ammo_mult: 1.0, alt_bonus_m: 280.0, hull_delta: -0.18 },
                },
                EventChoice {
                    title_zh: "外围绕飞避开结冰区".into(),
                    title_ascii: "Detour Around Storm Wall".into(),
                    effect_zh: "机身无损，但下场引擎出力暂时 -7%".into(),
                    effect_ascii: "Zero dmg | Cost: -7% power next fight".into(),
                    flavor_zh: "保全爱机结构。".into(),
                    is_risky: false,
                    effect: EventEffect::NextRoomPenalty { power_mult: 0.93, ammo_mult: 1.0, alt_bonus_m: 0.0, hull_delta: 0.0 },
                },
            ],
        },
        10 => ActiveEvent {
            event_id: 510,
            tone: EventTone::Negative,
            title_zh: "▲ 野战油库混入劣质航空燃油！".into(),
            title_ascii: "! CONTAMINATED AVIATION FUEL !".into(),
            narrative_zh: "起飞后引擎出现爆震，地勤电台紧急通报油料辛烷值不达标！".into(),
            narrative_ascii: "Your engine knocks mid-climb — low-octane fuel pumped by mistake!".into(),
            choices: vec![
                EventChoice {
                    title_zh: "降低增压硬撑飞完下一空域".into(),
                    title_ascii: "Nurse Engine Through Next Sortie".into(),
                    effect_zh: "机体无损，下场空战引擎出力暂时 -11%".into(),
                    effect_ascii: "No dmg | Cost: -11% power next combat".into(),
                    flavor_zh: "靠技术与能量走位撑过去！".into(),
                    is_risky: false,
                    effect: EventEffect::NextRoomPenalty { power_mult: 0.89, ammo_mult: 1.0, alt_bonus_m: 0.0, hull_delta: 0.0 },
                },
                EventChoice {
                    title_zh: "迫降清洗油路（遭敌侦察机偷袭）".into(),
                    title_ascii: "Emergency Flush (Strafed)".into(),
                    effect_zh: "解除动力惩罚，但当前主机承受 16% 擦伤".into(),
                    effect_ascii: "Clear fuel penalty | Cost: -16% hull HP".into(),
                    flavor_zh: "决不让引擎在空战中软脚！".into(),
                    is_risky: true,
                    effect: EventEffect::FlakDamageOnly { dmg_frac: 0.16 },
                },
            ],
        },
        _ => ActiveEvent {
            event_id: 511,
            tone: EventTone::Mixed,
            title_zh: format!("无线电诱饵  /  第 {} 站", col + 1),
            title_ascii: "! HOSTILE RADIO DECOY AMBUSH !".into(),
            narrative_zh: "求救电波来自一座敌军电台。打掉它或派备用机侦察，都能阻断王牌的护航请求。".into(),
            narrative_ascii: "Destroy the transmitter or send a reserve scout to stop the ace from calling an escort.".into(),
            choices: vec![
                EventChoice {
                    title_zh: "强攻电台".into(),
                    title_ascii: "Turn Into Ambush & Fight!".into(),
                    effect_zh: "全歼守军可额外获得 45 G、全队火力 +10%，下一场王牌战少一架护航机。".into(),
                    effect_ascii: "Fight ambush! Win for +45 bonus Gold + 10% dmg + aircraft drop!".into(),
                    flavor_zh: "这场空战也能获得常规战利品。".into(),
                    is_risky: true,
                    effect: EventEffect::TriggerAmbushFight { bonus_dmg_on_win: 0.10, bonus_gold_on_win: 45 },
                },
                EventChoice {
                    title_zh: "避开伏击".into(),
                    title_ascii: "Over-Rev Engine & Escape".into(),
                    effect_zh: "避开战斗直接脱身，当前主机承受 20% 战损".into(),
                    effect_ascii: "Avoid fight | Cost: -20% active plane HP".into(),
                    flavor_zh: "敌方电台将继续工作。".into(),
                    is_risky: false,
                    effect: EventEffect::FlakDamageOnly { dmg_frac: 0.20 },
                },
            ],
        },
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
                subtitle_zh: "敌方 He 112 B-0 与 Bf 109 E-1 早期巡逻双机，先手抢高逐个击破！".into(),
                subtitle_ascii: "Rank I He 112 B-0 + staggered Bf 109 E-1 patrol!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "He 112 B-0",
                        callsign_zh: "巡逻长机 He 112".into(),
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
                subtitle_zh: "I-153 与 Gladiator Mk II 双翼机分队，保持速度切勿低速硬绕！".into(),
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
                        callsign_zh: "双翼海鸥 I-153".into(),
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
                title_zh: "海峡前哨 · 飓风与战鹰防空组".into(),
                title_ascii: "Act I: Channel Defense Pair".into(),
                subtitle_zh: "Hurricane Mk I/L 长机配 P-36C 侧翼截击，避开 400m 迎头弹幕！".into(),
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
                        callsign_zh: "侧翼僚机 P-36C".into(),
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
                title_zh: "前沿拦截 · He 100 高速侦察小队".into(),
                title_ascii: "Act I: Fast Scout Interceptor Pair".into(),
                subtitle_zh: "He 100 D-1 高速长机 + Ki-27 缠斗僚机，利用简报高度抢先压制！".into(),
                subtitle_ascii: "He 100 D-1 speedster + Ki-27 turn wingman!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "He 100 D-1",
                        callsign_zh: "高速长机 He 100".into(),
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
                        callsign_zh: "缠斗僚机 Ki-27".into(),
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
                title_zh: "欧陆腹地 · 艾米尔与战斧拦截网".into(),
                title_ascii: "Act II: Emil & Warhawk Intercept".into(),
                subtitle_zh: "Bf 109 E-4 + P-40E + Yak-7B 三波阶梯拦截编队！".into(),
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
                        callsign_zh: "二波僚机 P-40E".into(),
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
                        callsign_zh: "三波策应 Yak-7B".into(),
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
                subtitle_zh: "La-5FN 与 Yak-1B 双机低空突击，善用简报高空势能压制！".into(),
                subtitle_ascii: "La-5FN + staggered Yak-1B hunter pair!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "La-5FN",
                        callsign_zh: "猎手长机 La-5FN".into(),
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
                        callsign_zh: "僚机 Yak-1B".into(),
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
                subtitle_zh: "Bf 109 F-4 轴炮长机配 P-51C 高速僚机！".into(),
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
                        callsign_zh: "高速僚机 P-51C".into(),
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
                subtitle_zh: "Spitfire Mk Vb 与 Ki-44-II 混合截击，提防高低夹击！".into(),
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
                        callsign_zh: "爬升僚机 Ki-44".into(),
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
                        callsign_zh: "长鼻长机 Fw 190 D-9".into(),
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
                        callsign_zh: "重装僚机 P-47D-28".into(),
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
                title_zh: "易北河防空区 · 雅克3与拉7精锐组".into(),
                title_ascii: "Act III: Yak-3 & La-7 Elite Flight".into(),
                subtitle_zh: "Yak-3 与 La-7 中低空王牌双机，切勿陷入低空失速绕圈！".into(),
                subtitle_ascii: "Yak-3 + staggered La-7 elite flight!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Yak-3",
                        callsign_zh: "精锐长机 Yak-3".into(),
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
                        callsign_zh: "精锐僚机 La-7".into(),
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
                title_zh: "帝国核心外围 · 喷火IXc与台风防线".into(),
                title_ascii: "Act III: Spitfire IXc & Typhoon Line".into(),
                subtitle_zh: "Spitfire F Mk IXc + Typhoon Mk Ib/L + Bf 109 G-6 三波远距精锐拦截！".into(),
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
                subtitle_zh: "王牌 Bf 109 E-4 携 He 112 护航！击破解锁科技树 II 级并直接获得本线下一架战机！".into(),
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
                        callsign_zh: "护航僚机 He 112".into(),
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
                title_zh: "★ 第一战区王牌小Boss · 飞虎战斧 P-40E".into(),
                title_ascii: "ACT I MINI-BOSS: Flying Tiger P-40E Ace".into(),
                subtitle_zh: "王牌 P-40E 携 P-36A 护航来袭！击破解锁科技树 II 级并直接获得本线下一架战机！".into(),
                subtitle_ascii: "Ace P-40E + P-36A escort! Unlocks Rank II & grants next plane on line!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "P-40E Warhawk",
                        callsign_zh: "★王牌 飞虎战斧 (P-40E)".into(),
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
                        callsign_zh: "护航僚机 P-36A".into(),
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
                title_zh: "★ 第一战区王牌小Boss · 红星猎隼 Yak-1B".into(),
                title_ascii: "ACT I MINI-BOSS: Red Star Yak-1B Ace".into(),
                subtitle_zh: "王牌 Yak-1B 配 I-153 双翼护卫！击破解锁科技树 II 级并直接获得本线下一架战机！".into(),
                subtitle_ascii: "Ace Yak-1B + I-153 escort! Unlocks Rank II & grants next plane on line!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Yak-1B",
                        callsign_zh: "★王牌 红星猎隼 (Yak-1B)".into(),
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
                        callsign_zh: "护航双翼 I-153".into(),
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
                subtitle_zh: "王牌 Spitfire Mk Vb 携飓风僚机迎战！击破解锁科技树 II 级并直通本线下一架！".into(),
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
                subtitle_zh: "高阶王牌 Bf 109 K-4 携 109 G-6 护航！击破解锁科技树 III 级并直通本线下一架！".into(),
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
                subtitle_zh: "王牌 Fw 190 D-9 携 Fw 190 A-5 高速俯冲！击破解锁本国高阶战机！".into(),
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
                        callsign_zh: "高速僚机 Fw 190 A-5".into(),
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
                title_zh: "★ 帝国防空王牌小Boss · 暴风 Tempest Mk V".into(),
                title_ascii: "ACT II MINI-BOSS: Tempest Mk V Ace".into(),
                subtitle_zh: "高阶四炮暴风王牌携喷火 IXc 僚机！击破解锁科技树 III 级并直通本线下一架！".into(),
                subtitle_ascii: "Ace Tempest Mk V + Spitfire IXc! Unlocks Rank III & grants next plane on line!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Tempest Mk V",
                        callsign_zh: "★王牌 帝国暴风 (Tempest V)".into(),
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
                title_zh: "★ 帝国防空王牌小Boss · 赤焰雅克 Yak-3U".into(),
                title_ascii: "ACT II MINI-BOSS: Crimson Yak-3U Ace".into(),
                subtitle_zh: "星型引擎 Yak-3U 王牌配 La-7 护航！击破解锁科技树 III 级并直通本线下一架！".into(),
                subtitle_ascii: "Ace Yak-3U + La-7 wingman! Unlocks Rank III & grants next plane on line!".into(),
                bonus_dmg_on_win: 0.0,
                bonus_gold_on_win: 0,
                enemies: vec![
                    EncounterEnemy {
                        plane_name: "Yak-3U",
                        callsign_zh: "★王牌 赤焰雅克 (Yak-3U)".into(),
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
                        callsign_zh: "高速策应 La-7".into(),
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

fn build_bigboss_encounter(variant: usize) -> ActiveEncounter {
    let mut enc = match variant % 4 {
        0 => ActiveEncounter {
            variant_id: 300,
            tier: RoomTier::BigBoss,
            title_zh: "※ 柏林大Boss · 帝国末代长翼 Ta 152 防空总队".into(),
            title_ascii: "BERLIN BOSS: Reich Ta 152 Command Wing".into(),
            subtitle_zh: "德国柏林终局决战！Ta 152 H-1 总司令旗舰领衔三波末代王牌死守柏林！".into(),
            subtitle_ascii: "Berlin Finale! Ta 152 H-1 Flagship + 3 staggered escorts!".into(),
            bonus_dmg_on_win: 0.0,
            bonus_gold_on_win: 0,
            enemies: vec![
                EncounterEnemy {
                    plane_name: "Ta 152 H-1",
                    callsign_zh: "※柏林总司令 Ta 152 H-1".into(),
                    callsign_ascii: "BOSS Ta 152 H-1".into(),
                    rank: EnemyRank::BigBoss,
                    alt_offset_m: 250.0,
                    stagger_m: 0.0,
                    lateral_m: -70.0,
                    hp_mult: 1.0,
                    power_mult: 1.10,
                    roll_mult: 1.0,
                    gun_damage_mult: 1.0,
                    ai_skill: 1.00,
                },
                EncounterEnemy {
                    plane_name: "Bf 109 K-4",
                    callsign_zh: "柏林近卫 109 K-4".into(),
                    callsign_ascii: "Guard Bf 109 K-4".into(),
                    rank: EnemyRank::MiniBoss,
                    alt_offset_m: 190.0,
                    stagger_m: 2650.0,
                    lateral_m: 260.0,
                    hp_mult: 1.0,
                    power_mult: 1.0,
                    roll_mult: 1.0,
                    gun_damage_mult: 1.0,
                    ai_skill: 0.95,
                },
                EncounterEnemy {
                    plane_name: "Fw 190 D-9",
                    callsign_zh: "高空援护 Fw 190 D-9".into(),
                    callsign_ascii: "High Guard Fw 190 D-9".into(),
                    rank: EnemyRank::Regular,
                    alt_offset_m: 240.0,
                    stagger_m: 5100.0,
                    lateral_m: -260.0,
                    hp_mult: 1.0,
                    power_mult: 1.0,
                    roll_mult: 1.0,
                    gun_damage_mult: 1.0,
                    ai_skill: 0.92,
                },
            ],
        },
        1 => ActiveEncounter {
            variant_id: 301,
            tier: RoomTier::BigBoss,
            title_zh: "※ 柏林大Boss · 格里芬皇冠最高统帅联队".into(),
            title_ascii: "BERLIN BOSS: Griffon Crown Supreme Wing".into(),
            subtitle_zh: "BR 6.7 传说旗舰 Spitfire F Mk 24 坐镇柏林上空，击破全联队夺取制空权！".into(),
            subtitle_ascii: "BR 6.7 Spitfire F Mk 24 Flagship + 2 staggered escorts!".into(),
            bonus_dmg_on_win: 0.0,
            bonus_gold_on_win: 0,
            enemies: vec![
                EncounterEnemy {
                    plane_name: "Spitfire F Mk 24",
                    callsign_zh: "※总司令 格里芬喷火 Mk 24".into(),
                    callsign_ascii: "BOSS Spitfire F Mk 24".into(),
                    rank: EnemyRank::BigBoss,
                    alt_offset_m: 230.0,
                    stagger_m: 0.0,
                    lateral_m: 0.0,
                    hp_mult: 1.0,
                    power_mult: 1.10,
                    roll_mult: 1.0,
                    gun_damage_mult: 1.0,
                    ai_skill: 1.00,
                },
                EncounterEnemy {
                    plane_name: "Spitfire F Mk XIVe",
                    callsign_zh: "皇家近卫 喷火 XIVe".into(),
                    callsign_ascii: "Guard Spitfire XIVe".into(),
                    rank: EnemyRank::MiniBoss,
                    alt_offset_m: 170.0,
                    stagger_m: 2650.0,
                    lateral_m: -260.0,
                    hp_mult: 1.0,
                    power_mult: 1.0,
                    roll_mult: 1.0,
                    gun_damage_mult: 1.0,
                    ai_skill: 0.95,
                },
                EncounterEnemy {
                    plane_name: "Tempest Mk V",
                    callsign_zh: "高位策应 Tempest V".into(),
                    callsign_ascii: "High Guard Tempest V".into(),
                    rank: EnemyRank::Regular,
                    alt_offset_m: 240.0,
                    stagger_m: 5100.0,
                    lateral_m: 260.0,
                    hp_mult: 1.0,
                    power_mult: 1.0,
                    roll_mult: 1.0,
                    gun_damage_mult: 1.0,
                    ai_skill: 0.92,
                },
            ],
        },
        2 => ActiveEncounter {
            variant_id: 302,
            tier: RoomTier::BigBoss,
            title_zh: "※ 柏林大Boss · 银色野马雷霆最高联队".into(),
            title_ascii: "BERLIN BOSS: Mustang Thunder Command Wing".into(),
            subtitle_zh: "BR 6.3 末代最快活塞 P-51H-5-NA 旗舰配精锐护航决战柏林！".into(),
            subtitle_ascii: "P-51H-5-NA Flagship + 2 staggered escorts!".into(),
            bonus_dmg_on_win: 0.0,
            bonus_gold_on_win: 0,
            enemies: vec![
                EncounterEnemy {
                    plane_name: "P-51H-5-NA",
                    callsign_zh: "※总司令 末代野马 P-51H".into(),
                    callsign_ascii: "BOSS P-51H-5-NA".into(),
                    rank: EnemyRank::BigBoss,
                    alt_offset_m: 240.0,
                    stagger_m: 0.0,
                    lateral_m: 60.0,
                    hp_mult: 1.0,
                    power_mult: 1.10,
                    roll_mult: 1.0,
                    gun_damage_mult: 1.0,
                    ai_skill: 1.00,
                },
                EncounterEnemy {
                    plane_name: "F4U-4B Corsair",
                    callsign_zh: "雷霆副将 F4U-4B".into(),
                    callsign_ascii: "Guard F4U-4B".into(),
                    rank: EnemyRank::MiniBoss,
                    alt_offset_m: 180.0,
                    stagger_m: 2650.0,
                    lateral_m: -260.0,
                    hp_mult: 1.0,
                    power_mult: 1.0,
                    roll_mult: 1.0,
                    gun_damage_mult: 1.0,
                    ai_skill: 0.95,
                },
                EncounterEnemy {
                    plane_name: "P-51D-30 Mustang",
                    callsign_zh: "机动援护 P-51D-30".into(),
                    callsign_ascii: "Guard P-51D-30".into(),
                    rank: EnemyRank::Regular,
                    alt_offset_m: 220.0,
                    stagger_m: 5100.0,
                    lateral_m: 260.0,
                    hp_mult: 1.0,
                    power_mult: 1.0,
                    roll_mult: 1.0,
                    gun_damage_mult: 1.0,
                    ai_skill: 0.92,
                },
            ],
        },
        _ => ActiveEncounter {
            variant_id: 303,
            tier: RoomTier::BigBoss,
            title_zh: "※ 柏林大Boss · 疾风赤雷末代双雄联队".into(),
            title_ascii: "BERLIN BOSS: Hayate & Red Tempest Dual Superprops".into(),
            subtitle_zh: "Ki-84 丙双30mm旗舰 + La-9 副将 + 紫电护航柏林终极决战！".into(),
            subtitle_ascii: "Ki-84 Hei Flagship + La-9 & N1K2-J escorts!".into(),
            bonus_dmg_on_win: 0.0,
            bonus_gold_on_win: 0,
            enemies: vec![
                EncounterEnemy {
                    plane_name: "Ki-84 Hei",
                    callsign_zh: "※总司令 疾风鬼神 Ki-84 丙".into(),
                    callsign_ascii: "BOSS Ki-84 Hei".into(),
                    rank: EnemyRank::BigBoss,
                    alt_offset_m: 210.0,
                    stagger_m: 0.0,
                    lateral_m: -80.0,
                    hp_mult: 1.0,
                    power_mult: 1.10,
                    roll_mult: 1.0,
                    gun_damage_mult: 1.0,
                    ai_skill: 1.00,
                },
                EncounterEnemy {
                    plane_name: "La-9",
                    callsign_zh: "★赤雷副将 La-9".into(),
                    callsign_ascii: "* Master La-9".into(),
                    rank: EnemyRank::MiniBoss,
                    alt_offset_m: 220.0,
                    stagger_m: 2650.0,
                    lateral_m: 260.0,
                    hp_mult: 1.0,
                    power_mult: 1.0,
                    roll_mult: 1.0,
                    gun_damage_mult: 1.0,
                    ai_skill: 0.95,
                },
                EncounterEnemy {
                    plane_name: "N1K2-J Shiden-Kai",
                    callsign_zh: "紫电援护 N1K2-J".into(),
                    callsign_ascii: "Flanker N1K2-J".into(),
                    rank: EnemyRank::Regular,
                    alt_offset_m: 150.0,
                    stagger_m: 5100.0,
                    lateral_m: -260.0,
                    hp_mult: 1.0,
                    power_mult: 1.0,
                    roll_mult: 1.0,
                    gun_damage_mult: 1.0,
                    ai_skill: 0.92,
                },
            ],
        },
    };
    for e in &mut enc.enemies {
        e.hp_mult = 1.0;
        e.power_mult = if e.rank == EnemyRank::BigBoss { 1.10 } else { 1.0 };
        e.roll_mult = 1.0;
        e.gun_damage_mult = 1.0;
    }
    enc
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
        RunPhase::Hangar | RunPhase::RunVictory | RunPhase::RunDefeat | RunPhase::DeathReplay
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
            .add_systems(Update, tick_campaign_timer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn all_starters_can_quick_launch_and_find_every_kit() {
        for name in STARTER_PLANES {
            let spec = spec_by_name(name);
            let dmg = DamageModel::new(spec.max_health);
            let player = Aircraft::new(spec);
            let mut found = Vec::new();
            let mut run = RoguelikeRun::new_campaign(true, name.into(), 1, RunPhase::Hangar);
            for seed in (1..2000u64).step_by(2) {
                run.quick_sortie(name.into(), seed);
                assert_eq!(run.phase, RunPhase::InCombat);
                assert_eq!(run.objective, Objective::Intercept);
                assert!(run.pending_launch_encounter && !run.pending_hangar_refresh);
                assert_eq!(run.active_aircraft().sorties, 1);
                run.on_room_cleared(&player, &dmg, 1);
                assert_eq!(run.kills, 1);
                assert!(!run.reward_choices.is_empty(), "{name}, seed={seed}");
                assert!(run.reward_choices.iter().all(|r| r.tech_rank <= run.unlocked_tech_rank));
                let kit = run.field_offer.unwrap();
                if !found.contains(&kit) { found.push(kit); }
                run.claim_kit();
                assert_eq!(run.phase, RunPhase::RouteMap);
                assert!(run.reward_choices.is_empty() && run.field_offer.is_none());
                assert_eq!(run.squadron.len(), 1);
                assert_eq!(run.field_kits, vec![kit]);
            }
            assert_eq!(found.len(), FieldKit::ALL.len(), "{name}");
        }
    }

    #[test]
    fn installed_kits_are_removed_and_full_repair_is_never_wasted() {
        let name = STARTER_PLANES[0];
        let mut run = RoguelikeRun::new_campaign(true, name.into(), 43, RunPhase::RepairHangar);
        let uid = run.active_aircraft().uid;
        assert!(!run.hangar_repair_aircraft(uid));
        assert_eq!(run.phase, RunPhase::RepairHangar);
        let spec = spec_by_name(name);
        let dmg = DamageModel::new(spec.max_health);
        let player = Aircraft::new(spec);
        for _ in 0..FieldKit::ALL.len() {
            run.phase = RunPhase::InCombat;
            run.on_room_cleared(&player, &dmg, 2);
            assert!(!run.field_kits.contains(&run.field_offer.unwrap()));
            run.claim_kit();
        }
        run.on_room_cleared(&player, &dmg, 2);
        assert_eq!(run.field_offer, None);
    }

    #[test]
    fn radio_scout_is_optional_and_only_removes_one_escort_once() {
        let mut run = RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 111, RunPhase::RouteMap);
        let signal = run.map.nodes.iter().find(|n|run.radio_stop(n)).unwrap().clone();
        run.current_node = Some(signal.id);
        assert_eq!(run.roll_random_event(signal.col).choices.len(), 2);
        run.add_plane_to_squadron("P-36C Hawk");
        run.select_squadron_idx(0);
        run.gold = 29;
        assert_eq!(run.roll_random_event(signal.col).choices.len(), 2);
        run.gold = 30;
        run.phase = RunPhase::RandomEvent;
        run.active_event = Some(run.roll_random_event(signal.col));
        let mut raid = run.clone();
        raid.apply_event_choice(0);
        let spec = spec_by_name(STARTER_PLANES[0]);
        let dmg = DamageModel::new(spec.max_health);
        raid.on_room_cleared(&Aircraft::new(spec), &dmg, 2);
        assert!(raid.jammed_escort);
        run.apply_event_choice(2);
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
    fn enemy_difficulty_restores_stock_stats_champion_ai_curve_and_bigboss_engine_boost() {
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
        // Berlin Big Boss: flagship has 1.00 full Champion AI + 1.10 engine power; escorts stock 1.00
        for v in 0..4 {
            let enc = build_bigboss_encounter(v);
            let boss = &enc.enemies[0];
            assert_eq!(boss.rank, EnemyRank::BigBoss);
            assert_eq!(boss.ai_skill, 1.0);
            assert_eq!(boss.power_mult, 1.10);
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
