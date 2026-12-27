//! Headless 6-DoF BFM self-play virtual training arena (`--train-ai`).
//!
//! Runs exact [`crate::flight::step_aircraft_physics`],
//! [`crate::ai::step_fighter_ai`], and [`crate::combat`] ballistic hit-sweeps
//! with zero GPU/window overhead across all CPU cores to train and benchmark
//! [`AiPolicyParams`] via multi-generation self-play league optimization.

use std::sync::Arc;
use std::time::Instant;

use bevy::prelude::*;

use crate::ai::{
    AiAction, AiPolicyParams, FighterAi, POLICY_PARAM_COUNT, TargetSnapshot, step_fighter_ai,
};
use crate::aircraft::{Aircraft, AircraftSpec};
use crate::combat::{
    DRAG as COMBAT_DRAG, GRAVITY as COMBAT_GRAVITY, GUN_CONVERGENCE_M, HIT_HALF_EXTENTS,
    MAX_LIFE as PROJ_MAX_LIFE, classify_hit, segment_hits_box,
};
use crate::damage::DamageModel;
use crate::flight::step_aircraft_physics;

const SIM_DT: f32 = 0.02; // 50 Hz fixed step
const MAX_FIGHT_SECS: f32 = 95.0;
const COLLISION_RADIUS_SQ: f32 = 11.0 * 11.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    HeadOnMerge,
    BeamNeutral,
    EnergySplit,
    OffensivePerch,
    CloseScissors,
}

impl Scenario {
    pub const ALL: [Scenario; 5] = [
        Scenario::HeadOnMerge,
        Scenario::BeamNeutral,
        Scenario::EnergySplit,
        Scenario::OffensivePerch,
        Scenario::CloseScissors,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Scenario::HeadOnMerge => "HeadOnMerge",
            Scenario::BeamNeutral => "BeamNeutral",
            Scenario::EnergySplit => "EnergySplit",
            Scenario::OffensivePerch => "OffensivePerch",
            Scenario::CloseScissors => "CloseScissors",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchOutcome {
    AWins,
    BWins,
    MutualKill,
    MutualCollision,
    CrashA,
    CrashB,
    Draw,
}

#[derive(Clone, Debug)]
pub struct MatchReport {
    pub outcome: MatchOutcome,
    pub duration_s: f32,
    pub dmg_dealt_a: f32,
    pub dmg_dealt_b: f32,
    pub hits_a: u32,
    pub hits_b: u32,
    pub shots_a: u32,
    pub shots_b: u32,
    pub lead_changes: u32,
    pub close_fight_ratio: f32,
    pub avg_ias_a: f32,
    pub avg_ias_b: f32,
    pub avg_g_a: f32,
    pub avg_g_b: f32,
    pub min_alt_a: f32,
    pub min_alt_b: f32,
    pub action_ticks_a: [u32; AiAction::COUNT],
    pub action_ticks_b: [u32; AiAction::COUNT],
}

impl MatchReport {
    pub fn distinct_maneuvers_avg(&self) -> f32 {
        let ca = self.action_ticks_a.iter().filter(|&&t| t >= 20).count() as f32;
        let cb = self.action_ticks_b.iter().filter(|&&t| t >= 20).count() as f32;
        0.5 * (ca + cb)
    }
}

/// Fast deterministic xorshift64 PRNG for reproducible physics & evolution.
#[derive(Clone, Copy)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Uniform float in `[0.0, 1.0)`.
    fn f01(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u64 << 24) as f32)
    }

    /// Uniform float in `[-0.5, 0.5)`.
    fn signed_half(&mut self) -> f32 {
        self.f01() - 0.5
    }

    /// Approximate standard normal via Box-Muller.
    fn normal(&mut self) -> f32 {
        let u1 = self.f01().max(1e-6);
        let u2 = self.f01();
        (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
    }
}

struct SimBullet {
    pos: Vec3,
    vel: Vec3,
    damage: f32,
    owner: u8, // 0 = A, 1 = B
    life: f32,
}

struct SimFighter {
    tf: Transform,
    ac: Aircraft,
    dmg: DamageModel,
    ai: FighterAi,
}

impl SimFighter {
    fn new(
        spec: AircraftSpec,
        pos: Vec3,
        rot: Quat,
        speed: f32,
        params: AiPolicyParams,
        seed: u64,
        name: &str,
    ) -> Self {
        let mut ac = Aircraft::new(spec);
        ac.velocity = (rot * Vec3::NEG_Z) * speed;
        ac.ias = speed * (crate::flight::isa_atmosphere(pos.y).0 / 1.225).sqrt();
        ac.throttle = 0.95;
        ac.gear_down = false;
        ac.gear_position = 0.0;
        Self {
            tf: Transform::from_translation(pos).with_rotation(rot),
            ac,
            dmg: DamageModel::new(100.0),
            ai: FighterAi::with_params(name, seed, false, params),
        }
    }

    fn total_damage_taken(&self) -> f32 {
        500.0 * (1.0 - self.dmg.overall_integrity())
    }

    fn is_dead(&self) -> bool {
        self.dmg.is_out_of_action() || (self.ac.on_ground && self.tf.translation.y < 8.0)
    }

    fn is_roguelike_enemy_dead(&self) -> bool {
        self.dmg.is_out_of_action() || (self.ac.on_ground && self.tf.translation.y < 8.0)
    }

    fn target_snapshot(&self) -> TargetSnapshot {
        TargetSnapshot {
            pos: self.tf.translation,
            vel: self.ac.velocity,
            fwd: self.tf.rotation * Vec3::NEG_Z,
        }
    }
}

fn spawn_scenario_pair(
    spec_a: &AircraftSpec,
    spec_b: &AircraftSpec,
    scenario: Scenario,
    params_a: AiPolicyParams,
    params_b: AiPolicyParams,
    seed: u64,
    swapped: bool,
) -> (SimFighter, SimFighter) {
    let mut rng = Rng::new(seed ^ 0x9E37_79B9_7F4A_7C15);
    let j_alt = rng.signed_half() * 80.0;
    let j_yaw = rng.signed_half() * 0.08;
    // Scale start speeds cleanly to each aircraft's cruise envelope so slow
    // turnfighters (Zero) and fast BnZ heavies (Corsair) both spawn naturally!
    let base_spd = |spec: &AircraftSpec, mult: f32| (spec.cruise_speed * mult).clamp(78.0, 165.0);

    let (pos0, rot0, m0, pos1, rot1, m1) = match scenario {
        Scenario::HeadOnMerge => (
            Vec3::new(0.0, 1400.0 + j_alt, 950.0),
            Quat::from_rotation_y(j_yaw),
            0.96,
            Vec3::new(70.0, 1420.0 - j_alt, -950.0),
            Quat::from_rotation_y(std::f32::consts::PI - 0.04 - j_yaw),
            0.96,
        ),
        Scenario::BeamNeutral => (
            Vec3::new(-550.0, 1500.0 + j_alt, 0.0),
            Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 + 0.15 + j_yaw),
            0.95,
            Vec3::new(550.0, 1500.0 - j_alt, 200.0),
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 - 0.15 - j_yaw),
            0.95,
        ),
        Scenario::EnergySplit => (
            Vec3::new(0.0, 1760.0 + j_alt, 750.0),
            Quat::from_rotation_y(0.18 + j_yaw),
            1.02,
            Vec3::new(140.0, 1380.0 - j_alt, -750.0),
            Quat::from_rotation_y(std::f32::consts::PI - 0.18 - j_yaw),
            0.88,
        ),
        Scenario::OffensivePerch => {
            let att_rot = Quat::from_rotation_y(-0.22 + j_yaw);
            let def_rot = Quat::from_rotation_y(0.05 - j_yaw);
            (
                Vec3::new(180.0, 1540.0 + j_alt, 560.0),
                att_rot,
                0.98,
                Vec3::new(0.0, 1480.0 - j_alt, 0.0),
                def_rot,
                0.92,
            )
        }
        Scenario::CloseScissors => (
            Vec3::new(-210.0, 1350.0 + j_alt, 0.0),
            Quat::from_rotation_y(-0.35 + j_yaw),
            0.78,
            Vec3::new(210.0, 1350.0 - j_alt, 40.0),
            Quat::from_rotation_y(0.35 - j_yaw),
            0.78,
        ),
    };

    let (pa, ra, ma, pb, rb, mb) = if swapped {
        (pos1, rot1, m1, pos0, rot0, m0)
    } else {
        (pos0, rot0, m0, pos1, rot1, m1)
    };

    let fa = SimFighter::new(
        spec_a.clone(),
        pa,
        ra,
        base_spd(spec_a, ma),
        params_a,
        seed.wrapping_mul(6364136223846793005).wrapping_add(1),
        &spec_a.name,
    );
    let fb = SimFighter::new(
        spec_b.clone(),
        pb,
        rb,
        base_spd(spec_b, mb),
        params_b,
        seed.wrapping_mul(1442695040888963407).wrapping_add(7),
        &spec_b.name,
    );
    (fa, fb)
}

fn fire_sim_guns(
    fighter: &mut SimFighter,
    owner: u8,
    dt: f32,
    rng: &mut Rng,
    bullets: &mut Vec<SimBullet>,
    shots_counter: &mut u32,
) {
    for t in &mut fighter.ac.fire_timer {
        *t = (*t - dt).max(0.0);
    }
    if !fighter.ac.trigger {
        return;
    }
    let rot = fighter.tf.rotation;
    let fwd = rot * Vec3::NEG_Z;
    let right = rot * Vec3::X;
    let up = rot * Vec3::Y;
    let base_vel = fighter.ac.velocity;

    for idx in 0..fighter.ac.spec.guns.len() {
        if fighter.ac.fire_timer[idx] > 0.0 || fighter.ac.ammo[idx] == 0 {
            continue;
        }
        let spread = fighter.ac.spec.guns[idx].spread;
        let muzzle_vel = fighter.ac.spec.guns[idx].muzzle_velocity;
        let damage = fighter.ac.spec.guns[idx].damage;
        let rps = fighter.ac.spec.guns[idx].rounds_per_second;
        let muzzle_count = fighter.ac.spec.guns[idx].muzzles.len();
        for m in 0..muzzle_count {
            if fighter.ac.ammo[idx] == 0 {
                break;
            }
            fighter.ac.ammo[idx] -= 1;
            *shots_counter += 1;
            let muzzle = fighter.ac.spec.guns[idx].muzzles[m];
            let origin = fighter.tf.translation + rot * muzzle;
            let convergence_point = fighter.tf.translation + fwd * GUN_CONVERGENCE_M;
            let base_dir = (convergence_point - origin).normalize_or_zero();
            let jitter = right * rng.signed_half() * spread + up * rng.signed_half() * spread;
            let dir = (base_dir + jitter).normalize_or_zero();
            bullets.push(SimBullet {
                pos: origin,
                vel: base_vel + dir * muzzle_vel,
                damage,
                owner,
                life: PROJ_MAX_LIFE,
            });
        }
        fighter.ac.fire_timer[idx] = 1.0 / rps.max(0.01);
    }
}

/// Simulate one complete 1v1 6-DoF dogfight between `(spec_a, params_a)` and `(spec_b, params_b)`.
pub fn simulate_dogfight_pair(
    spec_a: &AircraftSpec,
    spec_b: &AircraftSpec,
    scenario: Scenario,
    params_a: AiPolicyParams,
    params_b: AiPolicyParams,
    seed: u64,
    swapped: bool,
) -> MatchReport {
    let (mut fa, mut fb) =
        spawn_scenario_pair(spec_a, spec_b, scenario, params_a, params_b, seed, swapped);
    let mut rng = Rng::new(seed ^ 0xA5A5_5A5A_1234_5678);
    let mut bullets: Vec<SimBullet> = Vec::with_capacity(128);

    let max_ticks = (MAX_FIGHT_SECS / SIM_DT) as u32;
    let mut ticks_run = 0u32;
    let mut hits_a = 0u32;
    let mut hits_b = 0u32;
    let mut shots_a = 0u32;
    let mut shots_b = 0u32;
    let mut close_ticks = 0u32;
    let mut sum_ias_a = 0.0f32;
    let mut sum_ias_b = 0.0f32;
    let mut sum_g_a = 0.0f32;
    let mut sum_g_b = 0.0f32;
    let mut min_alt_a = f32::INFINITY;
    let mut min_alt_b = f32::INFINITY;
    let mut action_ticks_a = [0u32; AiAction::COUNT];
    let mut action_ticks_b = [0u32; AiAction::COUNT];

    // Smoothed tactical advantage tracking for real reversals (`lead_changes`).
    let mut current_leader: i8 = 0; // +1 = A, -1 = B, 0 = neutral
    let mut pending_leader: i8 = 0;
    let mut pending_dwell: f32 = 0.0;
    let mut lead_changes = 0u32;
    let mut outcome = MatchOutcome::Draw;

    for tick in 0..max_ticks {
        let now = tick as f32 * SIM_DT;
        ticks_run = tick + 1;

        let pos_a = fa.tf.translation;
        let pos_b = fb.tf.translation;

        // Near-miss incoming projectile detection (65m sphere, identical to live game).
        let mut inc_a = false;
        let mut inc_b = false;
        for b in &bullets {
            if b.owner == 1 && !inc_a && b.pos.distance_squared(pos_a) < 65.0 * 65.0 {
                inc_a = true;
            } else if b.owner == 0 && !inc_b && b.pos.distance_squared(pos_b) < 65.0 * 65.0 {
                inc_b = true;
            }
        }

        let snap_a = fa.target_snapshot();
        let snap_b = fb.target_snapshot();

        step_fighter_ai(
            &mut fa.ai,
            &fa.tf,
            &mut fa.ac,
            &fa.dmg,
            snap_b,
            inc_a,
            pos_a.y.max(0.0),
            now,
            SIM_DT,
        );
        step_fighter_ai(
            &mut fb.ai,
            &fb.tf,
            &mut fb.ac,
            &fb.dmg,
            snap_a,
            inc_b,
            pos_b.y.max(0.0),
            now,
            SIM_DT,
        );

        // Fire guns.
        fire_sim_guns(&mut fa, 0, SIM_DT, &mut rng, &mut bullets, &mut shots_a);
        fire_sim_guns(&mut fb, 1, SIM_DT, &mut rng, &mut bullets, &mut shots_b);

        // Step exact 6-DoF physics + fire & unrecoverable active bailout.
        step_aircraft_physics(&mut fa.tf, &mut fa.ac, &mut fa.dmg, 0.0, SIM_DT);
        step_aircraft_physics(&mut fb.tf, &mut fb.ac, &mut fb.dmg, 0.0, SIM_DT);
        fa.dmg.step_survival_and_bailout(&fa.tf, &fa.ac, 0.0, SIM_DT, true);
        fb.dmg.step_survival_and_bailout(&fb.tf, &fb.ac, 0.0, SIM_DT, true);

        // Step bullets & OBB swept hit detection (identical to `combat.rs`).
        let mut i = 0;
        while i < bullets.len() {
            let p0 = bullets[i].pos;
            let mut vel = bullets[i].vel;
            vel += Vec3::NEG_Y * COMBAT_GRAVITY * SIM_DT;
            vel *= 1.0 - COMBAT_DRAG * vel.length() * SIM_DT;
            let p1 = p0 + vel * SIM_DT;
            bullets[i].vel = vel;
            bullets[i].pos = p1;
            bullets[i].life -= SIM_DT;

            let mut despawn = bullets[i].life <= 0.0 || p1.y < 0.0;
            if !despawn {
                let (target, hit_counter) = if bullets[i].owner == 0 {
                    (&mut fb, &mut hits_a)
                } else {
                    (&mut fa, &mut hits_b)
                };
                if let Some(t) = segment_hits_box(&target.tf, p0, p1, HIT_HALF_EXTENTS) {
                    let pt = p0.lerp(p1, t);
                    let section = classify_hit(&target.tf, pt);
                    target.dmg.apply_damage(section, bullets[i].damage);
                    *hit_counter += 1;
                    despawn = true;
                }
            }
            if despawn {
                bullets.swap_remove(i);
            } else {
                i += 1;
            }
        }

        // Telemetry accumulation.
        let sep_vec = fb.tf.translation - fa.tf.translation;
        let range_sq = sep_vec.length_squared();
        let range = range_sq.sqrt().max(1.0);
        if range < 950.0 {
            close_ticks += 1;
        }
        sum_ias_a += fa.ac.ias;
        sum_ias_b += fb.ac.ias;
        sum_g_a += fa.ac.g_load.abs();
        sum_g_b += fb.ac.g_load.abs();
        min_alt_a = min_alt_a.min(fa.tf.translation.y);
        min_alt_b = min_alt_b.min(fb.tf.translation.y);
        action_ticks_a[fa.ai.current.index()] += 1;
        action_ticks_b[fb.ai.current.index()] += 1;

        // Tactical BFM control-zone reversal tracking (every 5 ticks = 0.1s):
        // advantage belongs to a fighter inside 950m pointing within 50 deg of
        // a bandit whose nose is >72 deg away (behind the 3/9 line), held >=0.4s.
        if tick % 5 == 0 && range < 950.0 {
            let dir_ab = sep_vec / range;
            let off_a = (fa.tf.rotation * Vec3::NEG_Z).angle_between(dir_ab);
            let off_b = (fb.tf.rotation * Vec3::NEG_Z).angle_between(-dir_ab);
            let inst_leader = if off_a < 50.0_f32.to_radians() && off_b > 72.0_f32.to_radians() {
                1
            } else if off_b < 50.0_f32.to_radians() && off_a > 72.0_f32.to_radians() {
                -1
            } else {
                0
            };
            if inst_leader != 0 {
                if inst_leader == pending_leader {
                    pending_dwell += 0.1;
                    if pending_dwell >= 0.4 && inst_leader != current_leader {
                        if current_leader != 0 {
                            lead_changes += 1;
                        }
                        current_leader = inst_leader;
                    }
                } else {
                    pending_leader = inst_leader;
                    pending_dwell = 0.1;
                }
            } else {
                pending_dwell = 0.0;
            }
        }

        // Check mid-air collision.
        if range_sq < COLLISION_RADIUS_SQ {
            outcome = MatchOutcome::MutualCollision;
            break;
        }

        // Check ground crash / shoot-down.
        let dead_a = fa.is_dead();
        let dead_b = fb.is_dead();
        if dead_a || dead_b {
            let crash_a = fa.ac.on_ground && hits_b == 0;
            let crash_b = fb.ac.on_ground && hits_a == 0;
            outcome = match (dead_a, dead_b) {
                (true, true) => MatchOutcome::MutualKill,
                (false, true) => {
                    if crash_b {
                        MatchOutcome::CrashB
                    } else {
                        MatchOutcome::AWins
                    }
                }
                (true, false) => {
                    if crash_a {
                        MatchOutcome::CrashA
                    } else {
                        MatchOutcome::BWins
                    }
                }
                (false, false) => unreachable!(),
            };
            break;
        }
    }

    let n = ticks_run.max(1) as f32;
    MatchReport {
        outcome,
        duration_s: ticks_run as f32 * SIM_DT,
        dmg_dealt_a: fb.total_damage_taken(),
        dmg_dealt_b: fa.total_damage_taken(),
        hits_a,
        hits_b,
        shots_a,
        shots_b,
        lead_changes,
        close_fight_ratio: close_ticks as f32 / n,
        avg_ias_a: sum_ias_a / n,
        avg_ias_b: sum_ias_b / n,
        avg_g_a: sum_g_a / n,
        avg_g_b: sum_g_b / n,
        min_alt_a,
        min_alt_b,
        action_ticks_a,
        action_ticks_b,
    }
}

/// Same-aircraft convenience wrapper around [`simulate_dogfight_pair`].
pub fn simulate_dogfight(
    spec: &AircraftSpec,
    scenario: Scenario,
    params_a: AiPolicyParams,
    params_b: AiPolicyParams,
    seed: u64,
    swapped: bool,
) -> MatchReport {
    simulate_dogfight_pair(spec, spec, scenario, params_a, params_b, seed, swapped)
}

/// Aggregated statistics across a batch of dogfights.
#[derive(Default, Clone, Debug)]
pub struct SuiteStats {
    pub matches: u32,
    pub a_wins: u32,
    pub b_wins: u32,
    pub draws: u32,
    pub mutual_kills: u32,
    pub collisions: u32,
    pub crashes_a: u32,
    pub crashes_b: u32,
    pub avg_duration: f32,
    pub avg_reversals: f32,
    pub avg_close_ratio: f32,
    pub avg_dmg_a: f32,
    pub avg_dmg_b: f32,
    pub avg_hits_a: f32,
    pub avg_hits_b: f32,
    pub hit_acc_a: f32,
    pub hit_acc_b: f32,
    pub avg_distinct_maneuvers: f32,
    pub avg_ias_kmh: f32,
    pub avg_g: f32,
    pub min_alt_m: f32,
    pub early_end_rate: f32,
    pub action_ticks: [u64; AiAction::COUNT],
}

impl SuiteStats {
    fn from_reports(reports: &[MatchReport]) -> Self {
        let mut s = Self {
            matches: reports.len() as u32,
            min_alt_m: f32::INFINITY,
            ..default()
        };
        if reports.is_empty() {
            return s;
        }
        let n = reports.len() as f32;
        let mut early = 0u32;
        let mut tot_hits_a = 0u64;
        let mut tot_hits_b = 0u64;
        let mut tot_shots_a = 0u64;
        let mut tot_shots_b = 0u64;
        for r in reports {
            match r.outcome {
                MatchOutcome::AWins => s.a_wins += 1,
                MatchOutcome::BWins => s.b_wins += 1,
                MatchOutcome::Draw => s.draws += 1,
                MatchOutcome::MutualKill => s.mutual_kills += 1,
                MatchOutcome::MutualCollision => s.collisions += 1,
                MatchOutcome::CrashA => s.crashes_a += 1,
                MatchOutcome::CrashB => s.crashes_b += 1,
            }
            if r.duration_s < 12.0 {
                early += 1;
            }
            s.avg_duration += r.duration_s;
            s.avg_reversals += r.lead_changes as f32;
            s.avg_close_ratio += r.close_fight_ratio;
            s.avg_dmg_a += r.dmg_dealt_a;
            s.avg_dmg_b += r.dmg_dealt_b;
            s.avg_hits_a += r.hits_a as f32;
            s.avg_hits_b += r.hits_b as f32;
            tot_hits_a += r.hits_a as u64;
            tot_hits_b += r.hits_b as u64;
            tot_shots_a += r.shots_a as u64;
            tot_shots_b += r.shots_b as u64;
            s.avg_distinct_maneuvers += r.distinct_maneuvers_avg();
            s.avg_ias_kmh += 0.5 * (r.avg_ias_a + r.avg_ias_b) * 3.6;
            s.avg_g += 0.5 * (r.avg_g_a + r.avg_g_b);
            s.min_alt_m = s.min_alt_m.min(r.min_alt_a.min(r.min_alt_b));
            for k in 0..AiAction::COUNT {
                s.action_ticks[k] += (r.action_ticks_a[k] + r.action_ticks_b[k]) as u64;
            }
        }
        s.avg_duration /= n;
        s.avg_reversals /= n;
        s.avg_close_ratio /= n;
        s.avg_dmg_a /= n;
        s.avg_dmg_b /= n;
        s.avg_hits_a /= n;
        s.avg_hits_b /= n;
        s.hit_acc_a = if tot_shots_a > 0 { tot_hits_a as f32 / tot_shots_a as f32 * 100.0 } else { 0.0 };
        s.hit_acc_b = if tot_shots_b > 0 { tot_hits_b as f32 / tot_shots_b as f32 * 100.0 } else { 0.0 };
        s.avg_distinct_maneuvers /= n;
        s.avg_ias_kmh /= n;
        s.avg_g /= n;
        s.early_end_rate = early as f32 / n;
        s
    }

    /// Score for Fighter A's combat dominance over Fighter B (`-2.0 .. +2.0`).
    fn combat_strength_a(&self) -> f32 {
        if self.matches == 0 {
            return 0.0;
        }
        let n = self.matches as f32;
        let win_diff = (self.a_wins as f32 - self.b_wins as f32) / n;
        let dmg_diff = ((self.avg_dmg_a - self.avg_dmg_b) / 220.0).clamp(-1.0, 1.0);
        let crash_pen = (self.crashes_a as f32 * 1.6 + self.collisions as f32 * 0.9) / n;
        let kill_bonus = (self.a_wins as f32 / n) * 0.45;
        win_diff * 1.15 + dmg_diff * 0.45 + kill_bonus - crash_pen
    }

    /// Score for Mirror Self-Play Dogfight Quality & "Neck-and-Neck" (`难分伯仲`) Intensity!
    fn mirror_quality(&self) -> f32 {
        if self.matches == 0 {
            return 0.0;
        }
        let n = self.matches as f32;
        let decisive_rate = (self.a_wins + self.b_wins) as f32 / n;
        let crash_rate = (self.crashes_a + self.crashes_b + self.collisions) as f32 / n;

        // 1. Balance between A and B (0 = one-sided stomp, 1 = 50/50 split).
        let decided = (self.a_wins + self.b_wins).max(1) as f32;
        let win_balance = 1.0 - ((self.a_wins as f32 - self.b_wins as f32).abs() / decided);

        // 2. Mutual damage exchange (both sides put real lead on target!).
        let max_d = self.avg_dmg_a.max(self.avg_dmg_b).max(1.0);
        let min_d = self.avg_dmg_a.min(self.avg_dmg_b);
        let exchange_balance = (min_d / max_d) * ((self.avg_dmg_a + self.avg_dmg_b) / 140.0).min(1.0);

        // 3. Sweet-spot duration: peaks at 24..68s; penalizes <12s cheese AND 95s stalemates!
        let dur_score = if self.avg_duration < 15.0 {
            self.avg_duration / 15.0 * 0.35
        } else if self.avg_duration <= 68.0 {
            1.0
        } else {
            (1.0 - (self.avg_duration - 68.0) / 40.0).max(0.25)
        };

        // 4. Genuine back-and-forth tactical reversals (true "难分伯仲" back-and-forth!).
        let rev_score = (self.avg_reversals / 2.0).min(1.50);

        // 5. Textbook BFM maneuver richness (using >= 6 distinct maneuvers).
        let man_score = ((self.avg_distinct_maneuvers - 2.0) / 5.5).clamp(0.0, 1.2);

        // 6. Active close-in turning fight (stays inside 950m & keeps corner airspeed).
        let close_score = self.avg_close_ratio;
        let speed_score = (1.0 - ((self.avg_ias_kmh - 365.0).abs() / 160.0)).clamp(0.0, 1.0);

        0.85 * decisive_rate
            + 0.60 * win_balance * decisive_rate
            + 0.65 * exchange_balance
            + 0.55 * dur_score
            + 1.05 * rev_score
            + 0.55 * man_score
            + 0.70 * close_score
            + 0.30 * speed_score
            - 2.00 * crash_rate
            - 1.10 * self.early_end_rate
    }
}

/// Evaluate `(spec_a, params_a)` vs `(spec_b, params_b)` across all 5 BFM scenarios.
fn eval_pair(
    spec_a: &AircraftSpec,
    spec_b: &AircraftSpec,
    params_a: AiPolicyParams,
    params_b: AiPolicyParams,
    rounds_per_scenario: u32,
    base_seed: u64,
) -> SuiteStats {
    let mut reports = Vec::with_capacity(Scenario::ALL.len() * rounds_per_scenario as usize * 2);
    for (s_idx, &sc) in Scenario::ALL.iter().enumerate() {
        for r in 0..rounds_per_scenario {
            let seed = base_seed
                .wrapping_add((s_idx as u64) * 1009)
                .wrapping_add((r as u64) * 65537);
            reports.push(simulate_dogfight_pair(
                spec_a, spec_b, sc, params_a, params_b, seed, false,
            ));
            reports.push(simulate_dogfight_pair(
                spec_a, spec_b, sc, params_a, params_b, seed, true,
            ));
        }
    }
    SuiteStats::from_reports(&reports)
}

fn eval_matchup(
    spec: &AircraftSpec,
    params_a: AiPolicyParams,
    params_b: AiPolicyParams,
    rounds_per_scenario: u32,
    base_seed: u64,
) -> SuiteStats {
    eval_pair(spec, spec, params_a, params_b, rounds_per_scenario, base_seed)
}

/// Parallelized matchup evaluator across CPU threads for large benchmark suites.
fn eval_pair_parallel(
    spec_a: &Arc<AircraftSpec>,
    spec_b: &Arc<AircraftSpec>,
    params_a: AiPolicyParams,
    params_b: AiPolicyParams,
    rounds_per_scenario: u32,
    base_seed: u64,
) -> SuiteStats {
    let mut jobs = Vec::with_capacity(Scenario::ALL.len() * rounds_per_scenario as usize * 2);
    for (s_idx, &sc) in Scenario::ALL.iter().enumerate() {
        for r in 0..rounds_per_scenario {
            let seed = base_seed
                .wrapping_add((s_idx as u64) * 1009)
                .wrapping_add((r as u64) * 65537);
            jobs.push((sc, seed, false));
            jobs.push((sc, seed, true));
        }
    }
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(jobs.len().max(1));
    let chunk_size = jobs.len().div_ceil(threads);
    let mut all_reports = Vec::with_capacity(jobs.len());

    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(threads);
        for chunk in jobs.chunks(chunk_size) {
            let sa = Arc::clone(spec_a);
            let sb = Arc::clone(spec_b);
            handles.push(scope.spawn(move || {
                chunk
                    .iter()
                    .map(|&(sc, seed, swap)| {
                        simulate_dogfight_pair(&sa, &sb, sc, params_a, params_b, seed, swap)
                    })
                    .collect::<Vec<_>>()
            }));
        }
        for h in handles {
            all_reports.extend(h.join().unwrap());
        }
    });
    SuiteStats::from_reports(&all_reports)
}

fn eval_matchup_parallel(
    spec: &Arc<AircraftSpec>,
    params_a: AiPolicyParams,
    params_b: AiPolicyParams,
    rounds_per_scenario: u32,
    base_seed: u64,
) -> SuiteStats {
    eval_pair_parallel(spec, spec, params_a, params_b, rounds_per_scenario, base_seed)
}

fn mutate_params(
    parent: AiPolicyParams,
    mate: Option<AiPolicyParams>,
    sigma: f32,
    rng: &mut Rng,
) -> AiPolicyParams {
    let pa = parent.to_array();
    let ma = mate.map(|m| m.to_array());
    let mut child = pa;
    for i in 0..POLICY_PARAM_COUNT {
        let (lo, hi) = AiPolicyParams::BOUNDS[i];
        let span = hi - lo;
        if let Some(m) = ma {
            if rng.f01() < 0.35 {
                child[i] = 0.5 * (pa[i] + m[i]);
            }
        }
        // Sparse + dense perturbation: ~45% genes mutated per offspring for clean credit assignment.
        if rng.f01() < 0.45 {
            child[i] += rng.normal() * sigma * span;
        }
    }
    AiPolicyParams::from_array(child)
}

fn print_suite(label: &str, s: &SuiteStats) {
    let win_a = s.a_wins as f32 / s.matches.max(1) as f32 * 100.0;
    let win_b = s.b_wins as f32 / s.matches.max(1) as f32 * 100.0;
    let draw = s.draws as f32 / s.matches.max(1) as f32 * 100.0;
    println!(
        "{label:<28} n={:<2} A:{:>4.1}% B:{:>4.1}% D:{:>4.1}% mut:{} col:{} cr:{}/{} | dur={:>4.1}s rev={:>4.2} close={:>4.0}% dmg={:>4.0}/{:>4.0} acc={:>4.1}/{:>4.1}% man={:>3.1} ias={:>3.0} minH={:>4.0} | str={:+.2} mir={:.2}",
        s.matches,
        win_a,
        win_b,
        draw,
        s.mutual_kills,
        s.collisions,
        s.crashes_a,
        s.crashes_b,
        s.avg_duration,
        s.avg_reversals,
        s.avg_close_ratio * 100.0,
        s.avg_dmg_a,
        s.avg_dmg_b,
        s.hit_acc_a,
        s.hit_acc_b,
        s.avg_distinct_maneuvers,
        s.avg_ias_kmh,
        if s.min_alt_m.is_finite() { s.min_alt_m } else { 0.0 },
        s.combat_strength_a(),
        s.mirror_quality(),
    );
}

fn print_maneuver_breakdown(label: &str, s: &SuiteStats) {
    let total: u64 = s.action_ticks.iter().sum::<u64>().max(1);
    let actions = [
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
    let mut parts = Vec::new();
    for a in actions {
        let pct = s.action_ticks[a.index()] as f32 / total as f32 * 100.0;
        if pct >= 0.4 {
            parts.push(format!("{} {:.1}%", a.code(), pct));
        }
    }
    println!("  [{label} maneuvers] {}", parts.join(" | "));
}

fn print_rust_params(p: &AiPolicyParams) {
    println!("\n=== TRAINED CHAMPION AiPolicyParams (copy into ai.rs) ===");
    println!("    pub const fn trained() -> Self {{");
    println!("        Self {{");
    println!("            corner_ias: {:.2},", p.corner_ias);
    println!("            min_fight_ias: {:.2},", p.min_fight_ias);
    println!("            bnz_energy_adv: {:.2},", p.bnz_energy_adv);
    println!("            bnz_alt_adv: {:.2},", p.bnz_alt_adv);
    println!("            zoom_exit_ias: {:.2},", p.zoom_exit_ias);
    println!("            sustained_aoa_frac: {:.3},", p.sustained_aoa_frac);
    println!("            lead_pursuit_gain: {:.3},", p.lead_pursuit_gain);
    println!("            lag_range_max: {:.2},", p.lag_range_max);
    println!("            lag_closure_min: {:.2},", p.lag_closure_min);
    println!("            lag_tail_offset: {:.2},", p.lag_tail_offset);
    println!("            high_yoyo_climb: {:.3},", p.high_yoyo_climb);
    println!("            low_yoyo_dive: {:.3},", p.low_yoyo_dive);
    println!("            high_yoyo_off_nose_deg: {:.2},", p.high_yoyo_off_nose_deg);
    println!("            low_yoyo_off_nose_deg: {:.2},", p.low_yoyo_off_nose_deg);
    println!("            merge_lead_turn_range: {:.2},", p.merge_lead_turn_range);
    println!("            merge_vertical_bias: {:.3},", p.merge_vertical_bias);
    println!("            scissors_range: {:.2},", p.scissors_range);
    println!("            scissors_aspect_deg: {:.2},", p.scissors_aspect_deg);
    println!("            def_threat_range: {:.2},", p.def_threat_range);
    println!("            def_threat_cone_deg: {:.2},", p.def_threat_cone_deg);
    println!("            def_break_dive_bias: {:.3},", p.def_break_dive_bias);
    println!("            overshoot_trap_range: {:.2},", p.overshoot_trap_range);
    println!("            overshoot_throttle: {:.3},", p.overshoot_throttle);
    println!("            split_s_min_agl: {:.2},", p.split_s_min_agl);
    println!("            accel_lead_gain: {:.3},", p.accel_lead_gain);
    println!("            lead_track_ff: {:.3},", p.lead_track_ff);
    println!("            gun_enter_range: {:.2},", p.gun_enter_range);
    println!("            gun_fire_range: {:.2},", p.gun_fire_range);
    println!("            gun_fire_err_deg: {:.2},", p.gun_fire_err_deg);
    println!("            plan_lead_secs: {:.3},", p.plan_lead_secs);
    println!("        }}");
    println!("    }}");
}

fn arg_u32(flag: &str, default_val: u32) -> u32 {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(default_val)
}

/// Entrypoint for `--train-all`: trains a dedicated Champion `AiPolicyParams`
/// for EVERY aircraft in the roster via self-play + cross-aircraft asymmetric
/// league bouts, then prints the 5-plane evolved trait table & 5x5 matchup matrix!
pub fn run_multi_plane_training() {
    let t0 = Instant::now();
    let generations = arg_u32("--gens", 22);
    let pop_size = arg_u32("--pop", 20) as usize;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    let configs = openthunder::plane_config::default_planes();
    let specs: Vec<Arc<AircraftSpec>> = configs
        .iter()
        .map(|c| Arc::new(AircraftSpec::from_config(c)))
        .collect();
    let ids: Vec<String> = configs.iter().map(|c| c.id.clone()).collect();
    let n_planes = specs.len();

    println!(
        "=== MULTI-AIRCRAFT 6-DoF SELF-PLAY & CROSS-ROSTER TRAINING (planes={n_planes}, threads={threads}, gens={generations}, pop={pop_size}) ==="
    );

    let v1 = AiPolicyParams::v1_legacy();
    let mut champions: Vec<AiPolicyParams> = configs
        .iter()
        .map(|c| {
            let mut p = AiPolicyParams::trained();
            // Neutral speed-scaled starting prior so each airframe explores its real envelope.
            p.corner_ias = (c.cruise_speed * 0.85).clamp(72.0, 132.0);
            p.min_fight_ias = (c.cruise_speed * 0.55).clamp(50.0, 82.0);
            p.zoom_exit_ias = (c.cruise_speed * 0.96).clamp(90.0, 148.0);
            p
        })
        .collect();

    let mut total_fights = 0u64;
    let mut rng = Rng::new(0x2026_1224_AA55);

    for p_idx in 0..n_planes {
        let spec = Arc::clone(&specs[p_idx]);
        let name = &spec.name;
        // Pick 2 contrasting cross-roster sparring partners (e.g. a fast BnZ + an agile turner).
        let opp1_idx = (p_idx + 1) % n_planes;
        let opp2_idx = (p_idx + n_planes - 1) % n_planes;
        let opp1_spec = Arc::clone(&specs[opp1_idx]);
        let opp2_spec = Arc::clone(&specs[opp2_idx]);

        let mut champ = champions[p_idx];
        let mut hof = vec![v1, AiPolicyParams::textbook_seed(), champ];
        println!(
            "\n>>> Training [{}/{}] {} (mass={:.0}kg area={:.1}m2 W/S={:.0}kg/m2 Vne={:.0}km/h) vs self + {} + {}",
            p_idx + 1,
            n_planes,
            name,
            spec.mass,
            spec.wing_area,
            spec.mass / spec.wing_area,
            spec.max_ias * 3.6,
            opp1_spec.name,
            opp2_spec.name
        );

        let mut promotions = 0u32;
        for generation in 1..=generations {
            let frac = (generation - 1) as f32 / generations.max(1) as f32;
            let sigma = 0.16 * (1.0 - 0.76 * frac);

            let mut candidates = Vec::with_capacity(pop_size);
            for k in 0..pop_size {
                let mate = if k % 3 == 0 && hof.len() > 1 {
                    Some(hof[(rng.next_u64() as usize) % hof.len()])
                } else {
                    None
                };
                let parent = if k < pop_size * 3 / 4 {
                    champ
                } else {
                    hof[(rng.next_u64() as usize) % hof.len()]
                };
                candidates.push(mutate_params(parent, mate, sigma, &mut rng));
            }

            let opp1_p = champions[opp1_idx];
            let opp2_p = champions[opp2_idx];
            let gen_seed = 200_000 + (p_idx as u64) * 50_000 + (generation as u64) * 1009;

            let scored: Vec<(f32, AiPolicyParams)> = std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(candidates.len());
                for (idx, cand) in candidates.into_iter().enumerate() {
                    let sp = Arc::clone(&spec);
                    let o1 = Arc::clone(&opp1_spec);
                    let o2 = Arc::clone(&opp2_spec);
                    let ch = champ;
                    handles.push(scope.spawn(move || {
                        let sb = gen_seed + (idx as u64) * 97;
                        let vs_self_ch = eval_matchup(&sp, cand, ch, 1, sb);
                        let vs_o1 = eval_pair(&sp, &o1, cand, opp1_p, 1, sb + 13);
                        let vs_o2 = eval_pair(&sp, &o2, cand, opp2_p, 1, sb + 29);
                        let mirror = eval_matchup(&sp, cand, cand, 1, sb + 47);

                        let strength = 0.45 * vs_self_ch.combat_strength_a()
                            + 0.275 * vs_o1.combat_strength_a()
                            + 0.275 * vs_o2.combat_strength_a();
                        let fit = 1.50 * strength + 1.05 * mirror.mirror_quality();
                        (fit, cand)
                    }));
                }
                handles.into_iter().map(|h| h.join().unwrap()).collect()
            });
            total_fights += (pop_size as u64) * 40;

            let mut ranked = scored;
            ranked.sort_by(|a, b| b.0.total_cmp(&a.0));

            // Paired Common-Random-Numbers confirmation against current Champion + Cross-roster + Mirror!
            let v_seed = 950_000 + (p_idx as u64) * 40_000 + (generation as u64) * 3571;
            let ch_o1 = eval_pair_parallel(&spec, &opp1_spec, champ, opp1_p, 2, v_seed + 11);
            let ch_o2 = eval_pair_parallel(&spec, &opp2_spec, champ, opp2_p, 2, v_seed + 23);
            let ch_mir = eval_matchup_parallel(&spec, champ, champ, 2, v_seed + 37);
            let ch_score = 0.75 * (ch_o1.combat_strength_a() + ch_o2.combat_strength_a())
                + 1.05 * ch_mir.mirror_quality();
            total_fights += 60;

            for &(_, cand) in ranked.iter().take(2) {
                let vs_ch = eval_matchup_parallel(&spec, cand, champ, 2, v_seed);
                let c_o1 = eval_pair_parallel(&spec, &opp1_spec, cand, opp1_p, 2, v_seed + 11);
                let c_o2 = eval_pair_parallel(&spec, &opp2_spec, cand, opp2_p, 2, v_seed + 23);
                let c_mir = eval_matchup_parallel(&spec, cand, cand, 2, v_seed + 37);
                total_fights += 80;

                let c_score = 0.75 * (c_o1.combat_strength_a() + c_o2.combat_strength_a())
                    + 1.05 * c_mir.mirror_quality();
                let safe = vs_ch.crashes_a == 0
                    && (c_mir.crashes_a + c_mir.crashes_b == 0)
                    && c_mir.collisions <= 1;

                if safe && vs_ch.combat_strength_a() >= 0.02 && c_score > ch_score + 0.02 {
                    champ = cand;
                    promotions += 1;
                    if hof.len() < 7 {
                        hof.push(cand);
                    } else {
                        hof[2 + ((generation as usize) % 5)] = cand;
                    }
                    println!(
                        "  Gen {:>2}/{generations} [PROMOTED #{promotions}] vs_ch={:+.2} cross={:+.2}/{:+.2} mir={:.2} (dur={:.0}s rev={:.2} close={:.0}% ias={:.0}km/h)",
                        generation,
                        vs_ch.combat_strength_a(),
                        c_o1.combat_strength_a(),
                        c_o2.combat_strength_a(),
                        c_mir.mirror_quality(),
                        c_mir.avg_duration,
                        c_mir.avg_reversals,
                        c_mir.avg_close_ratio * 100.0,
                        c_mir.avg_ias_kmh,
                    );
                    break;
                }
            }
        }
        champions[p_idx] = champ;
    }

    // --- FINAL UNSEEN-SEED MIRROR + 5x5 CROSS-AIRCRAFT CHAMPIONSHIP MATRIX ---
    println!("\n=== FINAL 5-AIRCRAFT MIRROR BENCHMARK (40 unseen fights each) ===");
    let mut mirror_suites = Vec::with_capacity(n_planes);
    for i in 0..n_planes {
        let st = eval_matchup_parallel(&specs[i], champions[i], champions[i], 4, 700_000 + i as u64 * 101);
        total_fights += 40;
        print_suite(&format!("{} MIRROR", specs[i].name), &st);
        print_maneuver_breakdown(&specs[i].name, &st);
        mirror_suites.push(st);
    }

    println!("\n=== CHAMPION EVOLVED AIRCRAFT TRAIT COMPARISON ===");
    println!(
        "{:<19} {:>7} {:>6} {:>6} {:>7} {:>7} {:>6} {:>6} {:>6} {:>7} {:>6} {:>6}",
        "Aircraft", "CrnIAS", "AoA%", "BnZE", "ZoomSpd", "LeadG", "HYoYo", "LYoYo", "Sciss", "MergeR", "FireR", "ErrDeg"
    );
    for i in 0..n_planes {
        let p = champions[i];
        println!(
            "{:<19} {:>5.0}k  {:>5.0}% {:>5.0}m {:>5.0}k  {:>6.2} {:>5.0}d {:>5.0}d {:>5.0}m {:>6.0}m {:>5.0}m {:>5.2}d",
            specs[i].name,
            p.corner_ias * 3.6,
            p.sustained_aoa_frac * 100.0,
            p.bnz_energy_adv,
            p.zoom_exit_ias * 3.6,
            p.lead_pursuit_gain,
            p.high_yoyo_off_nose_deg,
            p.low_yoyo_off_nose_deg,
            p.scissors_range,
            p.merge_lead_turn_range,
            p.gun_fire_range,
            p.gun_fire_err_deg,
        );
    }

    println!("\n=== 5x5 CROSS-AIRCRAFT CHAMPIONSHIP MATRIX (Row vs Col, 20 swapped fights/cell) ===");
    print!("{:<19}", "Row \\ Col");
    for i in 0..n_planes {
        print!(" {:>12}", &specs[i].name[..specs[i].name.len().min(11)]);
    }
    println!();
    for i in 0..n_planes {
        print!("{:<19}", specs[i].name);
        for j in 0..n_planes {
            if i == j {
                print!(" {:>12}", "  [mirror]  ");
            } else {
                let st = eval_pair_parallel(
                    &specs[i],
                    &specs[j],
                    champions[i],
                    champions[j],
                    2,
                    810_000 + (i as u64) * 31 + (j as u64) * 997,
                );
                total_fights += 20;
                print!(
                    " {:>4.0}%/{:<4.0}% ",
                    st.a_wins as f32 / st.matches as f32 * 100.0,
                    st.b_wins as f32 / st.matches as f32 * 100.0
                );
            }
        }
        println!();
    }

    println!("\n=== RUST GENOMES FOR `AiPolicyParams::for_plane(plane_id)` ===");
    for i in 0..n_planes {
        println!("\n// {} ({})", specs[i].name, ids[i]);
        print_rust_params(&champions[i]);
    }
    println!(
        "\nCompleted {total_fights} multi-aircraft 6-DoF dogfights in {:.2}s ({:.0} fights/s).",
        t0.elapsed().as_secs_f32(),
        total_fights as f32 / t0.elapsed().as_secs_f32().max(0.001)
    );
}

/// Entrypoint for `--train-ai`: runs headless multi-generation self-play
/// evolutionary training and prints full before/after benchmark telemetry.
pub fn run_cli_training() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--sim-campaign") {
        run_campaign_balance_sim(&args);
        return;
    }
    if args.iter().any(|a| a == "--train-all") {
        run_multi_plane_training();
        return;
    }
    let t0 = Instant::now();
    let generations = arg_u32("--gens", 20);
    let pop_size = arg_u32("--pop", 20) as usize;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    let spec = Arc::new(AircraftSpec::from_config(
        &openthunder::plane_config::default_planes()
            .into_iter()
            .find(|c| c.name == "P-40E Warhawk")
            .expect("P-40E Warhawk spec"),
    ));

    println!(
        "=== FLIGHT ROGUELIKE 6-DoF SELF-PLAY BFM ARENA (threads={threads}, gens={generations}, pop={pop_size}) ==="
    );

    let v1 = AiPolicyParams::v1_legacy();
    let seed_p = AiPolicyParams::textbook_seed();
    let current_trained = AiPolicyParams::trained();

    println!("\n--- Initial Baselines (40 fights per suite, 5 BFM scenarios x 4 swapped rounds) ---");
    let v1_mirror = eval_matchup_parallel(&spec, v1, v1, 4, 1001);
    let seed_vs_v1 = eval_matchup_parallel(&spec, seed_p, v1, 4, 2002);
    let trained_vs_v1 = eval_matchup_parallel(&spec, current_trained, v1, 4, 3003);
    let trained_mirror = eval_matchup_parallel(&spec, current_trained, current_trained, 4, 4004);
    print_suite("v1_legacy MIRROR", &v1_mirror);
    print_maneuver_breakdown("v1_legacy", &v1_mirror);
    print_suite("textbook_seed vs v1_legacy", &seed_vs_v1);
    print_suite("trained vs v1_legacy", &trained_vs_v1);
    print_suite("trained MIRROR", &trained_mirror);
    print_maneuver_breakdown("trained", &trained_mirror);

    // Self-play league state seeded with the current trained champion & textbook prior.
    let mut champion = current_trained;
    let mut hof: Vec<AiPolicyParams> = vec![v1, seed_p, current_trained];
    let mut rng = Rng::new(0x2026_1224_BF41);
    let mut total_fights = 160u64;

    println!("\n--- Multi-Generation Self-Play Evolution ---");
    for generation in 1..=generations {
        let frac = (generation - 1) as f32 / generations.max(1) as f32;
        let sigma = 0.16 * (1.0 - 0.78 * frac);

        let mut candidates = Vec::with_capacity(pop_size);
        for k in 0..pop_size {
            let mate = if k % 3 == 0 && hof.len() > 1 {
                Some(hof[(rng.next_u64() as usize) % hof.len()])
            } else {
                None
            };
            let parent = if k < pop_size * 3 / 4 {
                champion
            } else {
                hof[(rng.next_u64() as usize) % hof.len()]
            };
            candidates.push(mutate_params(parent, mate, sigma, &mut rng));
        }

        let hof_opponent = hof[(generation as usize) % hof.len()];
        let gen_seed = 100_000 + (generation as u64) * 7919;

        // Evaluate all candidates in parallel across CPU cores!
        let scored: Vec<(f32, f32, f32, AiPolicyParams)> = std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(candidates.len());
            for (idx, cand) in candidates.into_iter().enumerate() {
                let spec_ref = Arc::clone(&spec);
                let champ_copy = champion;
                let hof_copy = hof_opponent;
                let v1_copy = v1;
                handles.push(scope.spawn(move || {
                    let s_base = gen_seed + (idx as u64) * 131;
                    // 10 fights vs current champion, 10 vs HoF, 10 vs v1, 10 mirror self-play = 40 fights/candidate
                    let vs_champ = eval_matchup(&spec_ref, cand, champ_copy, 1, s_base);
                    let vs_hof = eval_matchup(&spec_ref, cand, hof_copy, 1, s_base + 17);
                    let vs_v1 = eval_matchup(&spec_ref, cand, v1_copy, 1, s_base + 37);
                    let mirror = eval_matchup(&spec_ref, cand, cand, 1, s_base + 59);

                    let strength = 0.42 * vs_champ.combat_strength_a()
                        + 0.23 * vs_hof.combat_strength_a()
                        + 0.35 * vs_v1.combat_strength_a();
                    let mir = mirror.mirror_quality();
                    let fitness = 1.65 * strength + 1.10 * mir;
                    (fitness, strength, mir, cand)
                }));
            }
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        total_fights += (pop_size as u64) * 40;

        // Pick top 2 finalists for Common-Random-Number paired confirmation
        // (evaluates BOTH candidate and current champion on the EXACT same seeds
        // so upward sampling noise can never lock out stronger generations!).
        let mut ranked = scored;
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));

        let mut promoted = false;
        let v_seed = 900_000 + (generation as u64) * 3571;
        let champ_vs_v1 = eval_matchup_parallel(&spec, champion, v1, 3, v_seed + 19);
        let champ_mirror = eval_matchup_parallel(&spec, champion, champion, 3, v_seed + 41);
        let champ_paired =
            1.75 * champ_vs_v1.combat_strength_a() + 1.10 * champ_mirror.mirror_quality();
        total_fights += 60;

        for &(_, _, _, cand) in ranked.iter().take(2) {
            let vs_champ = eval_matchup_parallel(&spec, cand, champion, 3, v_seed);
            let vs_v1 = eval_matchup_parallel(&spec, cand, v1, 3, v_seed + 19);
            let mirror = eval_matchup_parallel(&spec, cand, cand, 3, v_seed + 41);
            total_fights += 90;

            let cand_paired = 1.75 * vs_v1.combat_strength_a() + 1.10 * mirror.mirror_quality();
            let clean_safety = vs_champ.crashes_a == 0
                && (mirror.crashes_a + mirror.crashes_b == 0)
                && mirror.collisions <= 1;
            let beats_champ = vs_champ.combat_strength_a() >= 0.02
                && vs_v1.combat_strength_a() >= champ_vs_v1.combat_strength_a() - 0.08;

            if clean_safety && beats_champ && cand_paired > champ_paired + 0.02 {
                champion = cand;
                if hof.len() < 8 {
                    hof.push(cand);
                } else {
                    let slot = 2 + ((generation as usize) % 6);
                    hof[slot] = cand;
                }
                promoted = true;
                println!(
                    "Gen {:>2}/{generations} [PROMOTED] sigma={:.3} | vs_champ={:+.2} vs_v1={:+.2} mir={:.2} (dur={:.1}s rev={:.2} man={:.1} close={:.0}% col={}) | paired {:.3}->{:.3}",
                    generation,
                    sigma,
                    vs_champ.combat_strength_a(),
                    vs_v1.combat_strength_a(),
                    mirror.mirror_quality(),
                    mirror.avg_duration,
                    mirror.avg_reversals,
                    mirror.avg_distinct_maneuvers,
                    mirror.avg_close_ratio * 100.0,
                    mirror.collisions,
                    champ_paired,
                    cand_paired
                );
                break;
            }
        }
        if !promoted && (generation == 1 || generation % 4 == 0 || generation == generations) {
            println!(
                "Gen {:>2}/{generations} [hold]     sigma={:.3} | best_cand_fit={:.3} champ_paired={:.3}",
                generation, sigma, ranked[0].0, champ_paired
            );
        }
    }

    // --- Final 60-match Unseen-Seed Championship Verification ---
    println!("\n=== FINAL UNSEEN-SEED BENCHMARK (60 fights per suite, 5 scenarios x 6 swapped rounds) ===");
    let final_vs_v1 = eval_matchup_parallel(&spec, champion, v1, 6, 777_001);
    let final_vs_seed = eval_matchup_parallel(&spec, champion, seed_p, 6, 777_101);
    let final_mirror = eval_matchup_parallel(&spec, champion, champion, 6, 777_201);
    total_fights += 180;

    print_suite("CHAMPION vs v1_legacy", &final_vs_v1);
    print_suite("CHAMPION vs textbook_seed", &final_vs_seed);
    print_suite("CHAMPION MIRROR (self-play)", &final_mirror);
    print_maneuver_breakdown("CHAMPION MIRROR", &final_mirror);

    // Per-scenario mirror breakdown so we can inspect every BFM regime!
    println!("\n--- Per-Scenario CHAMPION Mirror Self-Play Breakdown (12 fights each) ---");
    for (idx, &sc) in Scenario::ALL.iter().enumerate() {
        let mut reps = Vec::with_capacity(12);
        for r in 0..6u64 {
            let sd = 888_000 + (idx as u64) * 503 + r * 997;
            reps.push(simulate_dogfight(&spec, sc, champion, champion, sd, false));
            reps.push(simulate_dogfight(&spec, sc, champion, champion, sd, true));
        }
        let st = SuiteStats::from_reports(&reps);
        print_suite(sc.name(), &st);
    }

    print_rust_params(&champion);
    println!(
        "\nCompleted {total_fights} full 6-DoF 1v1 dogfights in {:.2}s ({:.0} fights/s).",
        t0.elapsed().as_secs_f32(),
        total_fights as f32 / t0.elapsed().as_secs_f32().max(0.001)
    );
}

// ============================================================================
// Headless Full 11-Stop 3-Act Roguelike Autopilot Campaign Simulator (`--sim-campaign`)
// ============================================================================

struct CampaignRunResult {
    start_plane: &'static str,
    final_plane: String,
    won: bool,
    rooms_cleared: u32,
    events_visited: u32,
    kills: u32,
    pilot_snipes: u32,
    bailouts: u32,
    airframe_kills: u32,
    total_combat_secs: f32,
    mods_installed: usize,
    spaded: bool,
    died_col: Option<usize>,
    died_encounter: Option<String>,
    died_reason: Option<&'static str>,
    trace: Vec<String>,
}

struct RoomSimOutcome {
    won: bool,
    reason: &'static str,
    ac: Aircraft,
    dmg: DamageModel,
    dur_s: f32,
    kills: u32,
    pilot_snipes: u32,
    bailouts: u32,
    airframe_kills: u32,
}

fn simulate_roguelike_room(
    run: &crate::roguelike::RoguelikeRun,
    registry: &std::collections::HashMap<String, AircraftSpec>,
    seed: u64,
) -> RoomSimOutcome {
    let mut rng = Rng::new(seed ^ 0x51A7_C0DE_u64);
    let mut player_spec = registry
        .get(&run.player_plane)
        .or_else(|| registry.get("P-36A Hawk"))
        .unwrap()
        .clone();
    run.apply_upgrades_to_spec(&mut player_spec);

    let enc = run.active_encounter.as_ref().expect("combat requires an encounter");
    let env = run.briefing.evaluate_encounter(
        &player_spec, run.buffs.next_room_alt_bonus_m, &enc.enemies,
        |name| registry.get(name).cloned(),
    );
    let (p_pos, p_rot, p_spd) = (env.player_pos, env.player_rot, env.entry_speed_mps);
    let mut p_params = AiPolicyParams::for_plane(&player_spec.name);
    p_params.gun_fire_err_deg = (p_params.gun_fire_err_deg + 1.2).min(4.4);
    p_params.def_threat_range = p_params.def_threat_range.min(420.0);
    p_params.def_threat_cone_deg = p_params.def_threat_cone_deg.min(13.0);
    p_params.overshoot_trap_range = p_params.overshoot_trap_range.min(190.0);
    p_params.overshoot_throttle = p_params.overshoot_throttle.max(0.88);

    let mut player = SimFighter::new(
        player_spec.clone(),
        p_pos,
        p_rot,
        p_spd,
        p_params,
        seed.wrapping_mul(6364136223846793005).wrapping_add(3),
        &player_spec.name,
    );
    player.dmg = DamageModel::new(player_spec.max_health);
    run.apply_carryover_to_player(&mut player.ac, &mut player.dmg);

    let mut enemies: Vec<SimFighter> = Vec::new();
    for (idx, slot) in enc.enemies.iter().enumerate() {
        let Some(mut e_spec) = registry.get(slot.plane_name).cloned() else {
            continue;
        };
        e_spec.max_health *= slot.hp_mult;
        e_spec.max_power *= slot.power_mult;
        e_spec.static_thrust *= slot.power_mult;
        e_spec.roll_rate *= slot.roll_mult;
        let spread_m = slot.gun_spread_mult();
        let eff_dmg_m = slot.effective_gun_damage_mult(&e_spec);
        for g in &mut e_spec.guns {
            g.damage *= eff_dmg_m;
            g.spread *= spread_m;
        }
        let est = &env.enemies[idx];
        let (e_pos, e_rot, e_spd) = (est.pos, est.rot, est.speed_mps);
        let e_params = slot.ai_params(&e_spec.name);
        let mut ef = SimFighter::new(
            e_spec.clone(),
            e_pos,
            e_rot,
            e_spd,
            e_params,
            seed.wrapping_mul(1442695040888963407)
                .wrapping_add((idx as u64 + 1) * 9973),
            &slot.callsign_ascii,
        );
        ef.dmg = DamageModel::new(e_spec.max_health);
        enemies.push(ef);
    }

    let tally_kills = |enemies: &[SimFighter]| -> (u32, u32, u32, u32) {
        let mut total = 0;
        let mut snipes = 0;
        let mut bails = 0;
        let mut airframe = 0;
        for e in enemies {
            if e.is_roguelike_enemy_dead() || e.ai.downed {
                total += 1;
                if e.dmg.is_pilot_dead() {
                    snipes += 1;
                } else if e.dmg.bailed_out {
                    bails += 1;
                } else {
                    airframe += 1;
                }
            }
        }
        (total, snipes, bails, airframe)
    };

    let mut bullets: Vec<SimBullet> = Vec::new();
    let mut dummy_shots = 0u32;
    let mut t = 0.0_f32;
    let max_room_secs = 280.0;
    let mut locked_idx: Option<usize> = None;
    let completed = |enemies: &[SimFighter], pos: Vec3| {
        let down = |e: &SimFighter| e.is_roguelike_enemy_dead() || e.ai.downed;
        let mut nearest = f32::INFINITY;
        let mut kills = 0;
        for e in enemies {
            if down(e) { kills += 1; } else { nearest = nearest.min(pos.distance(e.tf.translation)); }
        }
        run.objective.complete(kills, enemies.len(), enemies.first().is_some_and(down), nearest)
    };

    while t < max_room_secs {
        if player.is_dead() {
            let (kills, snipes, bails, airf) = tally_kills(&enemies);
            let reason = if player.dmg.is_pilot_dead() {
                "PILOT_SNIPED"
            } else if player.dmg.bailed_out {
                match player.dmg.bailout_reason {
                    crate::damage::BailoutReason::StructuralLoss => "BAIL_WING_TAIL",
                    crate::damage::BailoutReason::UnrecoverableDive => "BAIL_DIVE",
                    crate::damage::BailoutReason::FireEscape => "BAIL_FIRE",
                    crate::damage::BailoutReason::DeadEngineGlide => "BAIL_ENGINE",
                    _ => "PLAYER_BAILED",
                }
            } else if player.ac.on_ground && player.dmg.overall_integrity() > 0.55 {
                "CRASH"
            } else {
                "KILLED"
            };
            return RoomSimOutcome {
                won: false,
                reason,
                ac: player.ac,
                dmg: player.dmg,
                dur_s: t,
                kills,
                pilot_snipes: snipes,
                bailouts: bails,
                airframe_kills: airf,
            };
        }
        if completed(&enemies, player.tf.translation) {
            let (kills, snipes, bails, airf) = tally_kills(&enemies);
            return RoomSimOutcome {
                won: true,
                reason: "WIN",
                ac: player.ac,
                dmg: player.dmg,
                dur_s: t,
                kills,
                pilot_snipes: snipes,
                bailouts: bails,
                airframe_kills: airf,
            };
        }

        let p_pos_cur = player.tf.translation;
        let p_fwd_cur = player.tf.rotation * Vec3::NEG_Z;
        let best_idx = enemies
            .iter()
            .enumerate()
            .filter(|(_, e)| !e.is_roguelike_enemy_dead() && !e.ai.downed)
            .min_by(|(ia, a), (ib, b)| {
                let score = |idx: usize, f: &SimFighter| -> f32 {
                    let to_b = f.tf.translation - p_pos_cur;
                    let dist = to_b.length().max(1.0);
                    let dir = to_b / dist;
                    let b_fwd = f.tf.rotation * Vec3::NEG_Z;
                    let aiming = b_fwd.angle_between(-dir);
                    let behind = p_fwd_cur.dot(dir) < -0.20;
                    let priority = idx == 0 && run.objective == crate::roguelike::Objective::Intercept;
                    let mut s = if priority { dist * 0.55 } else { dist };
                    if locked_idx == Some(idx) {
                        s *= 0.70;
                    }
                    if f.dmg.overall_integrity() < 0.72 {
                        s *= 0.65;
                    }
                    if dist < 560.0 && behind && aiming < 28.0_f32.to_radians() {
                        s *= 0.45;
                    }
                    s
                };
                score(*ia, a).total_cmp(&score(*ib, b))
            })
            .map(|(i, _)| i);

        let Some(tgt_i) = best_idx else {
            let (kills, snipes, bails, airf) = tally_kills(&enemies);
            return RoomSimOutcome {
                won: true,
                reason: "WIN",
                ac: player.ac,
                dmg: player.dmg,
                dur_s: t,
                kills,
                pilot_snipes: snipes,
                bailouts: bails,
                airframe_kills: airf,
            };
        };
        if locked_idx != Some(tgt_i) {
            player.ai.has_target_vel = false;
            player.ai.has_lead_dir = false;
            player.ai.target_accel_smooth = Vec3::ZERO;
            locked_idx = Some(tgt_i);
        }

        let p_incoming = bullets.iter().any(|b| {
            b.owner != 0 && b.pos.distance_squared(p_pos_cur) < 20.0 * 20.0
        });
        player.ai.order = crate::ai::FlightOrder::for_player(
            run.objective,
            enemies.iter().any(|e| e.is_roguelike_enemy_dead() || e.ai.downed),
        );
        let p_snap = player.target_snapshot();
        let tgt_snap = enemies[tgt_i].target_snapshot();

        step_fighter_ai(
            &mut player.ai,
            &player.tf,
            &mut player.ac,
            &player.dmg,
            tgt_snap,
            p_incoming,
            player.tf.translation.y.max(0.0),
            t,
            SIM_DT,
        );
        let want_fire = player.ac.trigger && !player.ac.gun_overheated && player.ac.gun_heat <= 0.86;
        crate::combat::step_gun_heat(&mut player.ac, want_fire, SIM_DT);
        player.ac.trigger = want_fire && !player.ac.gun_overheated;

        for (i, e) in enemies.iter_mut().enumerate() {
            if e.is_roguelike_enemy_dead() || e.ai.downed {
                e.ac.trigger = false;
                continue;
            }
            let e_inc = bullets.iter().any(|b| {
                b.owner == 0 && b.pos.distance_squared(e.tf.translation) < 65.0 * 65.0
            });
            step_fighter_ai(
                &mut e.ai,
                &e.tf,
                &mut e.ac,
                &e.dmg,
                p_snap,
                e_inc,
                e.tf.translation.y.max(0.0),
                t,
                SIM_DT,
            );
            let want_fire = e.ac.trigger;
            crate::combat::step_gun_heat(&mut e.ac, want_fire, SIM_DT);
            e.ac.trigger = want_fire && !e.ac.gun_overheated;
            fire_sim_guns(e, (i + 1) as u8, SIM_DT, &mut rng, &mut bullets, &mut dummy_shots);
        }
        fire_sim_guns(&mut player, 0, SIM_DT, &mut rng, &mut bullets, &mut dummy_shots);

        step_aircraft_physics(&mut player.tf, &mut player.ac, &mut player.dmg, 0.0, SIM_DT);
        player
            .dmg
            .step_survival_and_bailout(&player.tf, &player.ac, 0.0, SIM_DT, true);
        for e in &mut enemies {
            if !e.is_roguelike_enemy_dead() {
                step_aircraft_physics(&mut e.tf, &mut e.ac, &mut e.dmg, 0.0, SIM_DT);
                e.dmg
                    .step_survival_and_bailout(&e.tf, &e.ac, 0.0, SIM_DT, true);
            }
        }

        let mut bi = 0;
        while bi < bullets.len() {
            let p0 = bullets[bi].pos;
            let mut v = bullets[bi].vel;
            v += Vec3::NEG_Y * COMBAT_GRAVITY * SIM_DT;
            v *= 1.0 - COMBAT_DRAG * v.length() * SIM_DT;
            let p1 = p0 + v * SIM_DT;
            bullets[bi].pos = p1;
            bullets[bi].vel = v;
            bullets[bi].life -= SIM_DT;
            let owner = bullets[bi].owner;
            let dmg_amt = bullets[bi].damage;

            if bullets[bi].life <= 0.0 || p1.y < 0.0 {
                bullets.swap_remove(bi);
                continue;
            }

            let mut hit = false;
            if owner != 0 {
                if let Some(th) = segment_hits_box(&player.tf, p0, p1, HIT_HALF_EXTENTS) {
                    let pt = p0.lerp(p1, th);
                    let sec = classify_hit(&player.tf, pt);
                    player.dmg.apply_damage(sec, dmg_amt);
                    hit = true;
                }
            } else {
                for e in &mut enemies {
                    if e.is_roguelike_enemy_dead() {
                        continue;
                    }
                    if let Some(th) = segment_hits_box(&e.tf, p0, p1, HIT_HALF_EXTENTS) {
                        let pt = p0.lerp(p1, th);
                        let sec = classify_hit(&e.tf, pt);
                        e.dmg.apply_damage(sec, dmg_amt);
                        hit = true;
                        break;
                    }
                }
            }

            if hit {
                bullets.swap_remove(bi);
            } else {
                bi += 1;
            }
        }

        t += SIM_DT;
    }

    let (kills, snipes, bails, airf) = tally_kills(&enemies);
    let cleared = completed(&enemies, player.tf.translation);
    let no_ammo = player.ac.ammo.iter().sum::<u32>() == 0;
    let reason = if cleared {
        "WIN"
    } else if no_ammo {
        "AMMO_TIMEOUT"
    } else {
        "TIMEOUT"
    };
    RoomSimOutcome {
        won: cleared,
        reason,
        ac: player.ac,
        dmg: player.dmg,
        dur_s: t,
        kills,
        pilot_snipes: snipes,
        bailouts: bails,
        airframe_kills: airf,
    }
}

fn simulate_full_campaign(
    start_plane: &'static str,
    seed: u64,
    registry: &std::collections::HashMap<String, AircraftSpec>,
) -> CampaignRunResult {
    use crate::roguelike::{RoguelikeRun, RoomTier, RunPhase};

    let mut run =
        RoguelikeRun::new_campaign(true, start_plane.to_string(), seed, RunPhase::OpeningEvent);
    let mut trace = Vec::new();
    let mut step_idx = 0u64;
    let mut total_snipes = 0u32;
    let mut total_bails = 0u32;
    let mut total_airf = 0u32;
    let mut total_combat_secs = 0.0_f32;

    // 1. Resolve Opening Positive Blessing Event (3 choices)
    if run.phase == RunPhase::OpeningEvent {
        let pick_idx = (seed as usize) % 3;
        let choice_name = run
            .active_event
            .as_ref()
            .and_then(|e| e.choices.get(pick_idx))
            .map(|c| c.title_ascii.clone())
            .unwrap_or_default();
        run.apply_event_choice(pick_idx);
        trace.push(format!("Opening Blessing -> {choice_name}"));
    }

    while !matches!(run.phase, RunPhase::RunVictory | RunPhase::RunDefeat) {
        if run.phase == RunPhase::RouteMap {
            let reach = run.reachable_nodes();
            if reach.is_empty() {
                break;
            }
            // Smart Slay-the-Spire player routing across Ireland / Corsica / North Africa -> Berlin!
            let pick = if run.current_node.is_none() {
                // Rotate starting theater across Ireland (0), Corsica (1), North Africa (2)!
                reach[(seed as usize) % reach.len()]
            } else if let Some(&fix) = reach
                .iter()
                .find(|&&id| run.map.nodes[id].tier == RoomTier::RepairHangar && run.hull_percent() < 86)
            {
                fix
            } else if let Some(&shop) = reach
                .iter()
                .find(|&&id| run.map.nodes[id].tier == RoomTier::BlackMarket && run.gold >= 95)
            {
                shop
            } else if let Some(&fix) = reach
                .iter()
                .find(|&&id| run.map.nodes[id].tier == RoomTier::RepairHangar && run.active_aircraft().can_upgrade_tier())
            {
                fix
            } else {
                reach[(step_idx as usize) % reach.len()]
            };

            let col = run.map.nodes[pick].col;
            let tier = run.map.nodes[pick].tier;
            let region = run.map.nodes[pick].region_ascii.clone();
            run.enter_map_node(pick);

            match run.phase {
                RunPhase::RandomEvent => {
                    let evt_title = run
                        .active_event
                        .as_ref()
                        .map(|e| e.title_ascii.clone())
                        .unwrap_or_default();
                    let n_choices = run.active_event.as_ref().map_or(1, |e| e.choices.len());
                    let pick_c = if run.hull_percent() < 65 && n_choices >= 2 { 1 } else { 0 };
                    let c_title = run
                        .active_event
                        .as_ref()
                        .and_then(|e| e.choices.get(pick_c))
                        .map(|c| c.title_ascii.clone())
                        .unwrap_or_default();
                    run.apply_event_choice(pick_c);
                    trace.push(format!("Stop {col:02} [{region}] Event: {evt_title} -> {c_title}"));
                }
                RunPhase::RepairHangar => {
                    // Prefer upgrading the strongest flagship's full Mod Tier unless heavily damaged!
                    let best = run
                        .squadron
                        .iter()
                        .max_by(|a, b| {
                            ((a.tech_rank() as f32) * 140.0 + a.br() * 80.0 + (a.mod_tier as f32) * 30.0)
                                .total_cmp(&((b.tech_rank() as f32) * 140.0 + b.br() * 80.0 + (b.mod_tier as f32) * 30.0))
                        })
                        .map(|a| (a.uid, a.plane_name.clone(), a.hull_percent(&run.buffs), a.can_upgrade_tier()));
                    if let Some((uid, name, hp, can_upg)) = best {
                        if hp < 80 {
                            run.hangar_repair_aircraft(uid);
                            trace.push(format!("Stop {col:02} [{region}] Repair Hangar -> Full 100% Repair ({name})"));
                        } else if can_upg {
                            run.hangar_upgrade_aircraft(uid);
                            let t_lbl = run
                                .squadron
                                .iter()
                                .find(|a| a.uid == uid)
                                .map(|a| a.tier_label(false))
                                .unwrap_or("");
                            trace.push(format!(
                                "Stop {col:02} [{region}] Repair Hangar -> Full Mod Tier ({name} -> {t_lbl})"
                            ));
                        } else {
                            if !run.hangar_repair_aircraft(uid) {
                                run.leave_repair_hangar();
                            }
                            trace.push(format!("Stop {col:02} [{region}] Repair Hangar -> Inspect ({name})"));
                        }
                    } else {
                        run.leave_repair_hangar();
                    }
                }
                RunPhase::BlackMarket => {
                    let mut bought = Vec::new();
                    // 1. Buy the highest-BR plane offered if it upgrades our squadron ceiling & affordable!
                    let cur_max = run.max_owned_br();
                    if let Some((bi, name, price)) = run
                        .shop
                        .plane_offers
                        .iter()
                        .enumerate()
                        .filter(|(_, o)| !o.purchased && o.br > cur_max + 0.1 && run.gold >= o.price)
                        .max_by(|a, b| a.1.br.total_cmp(&b.1.br))
                        .map(|(i, o)| (i, o.plane_name, o.price))
                    {
                        if run.shop_buy_plane(bi) {
                            bought.push(format!("Buy {name}({price}G)"));
                        }
                    }
                    // 2. Buy full Mod Tier upgrades for our top flagship while affordable!
                    for _ in 0..2 {
                        if let Some((uid, name, tier)) = run
                            .squadron
                            .iter()
                            .filter(|a| a.can_upgrade_tier())
                            .max_by(|a, b| {
                                (a.br() * 100.0 + (a.mod_tier as f32) * 35.0)
                                    .total_cmp(&(b.br() * 100.0 + (b.mod_tier as f32) * 35.0))
                            })
                            .map(|a| (a.uid, a.plane_name.clone(), a.mod_tier))
                        {
                            let cost = RoguelikeRun::shop_upgrade_cost(tier);
                            if run.gold >= cost && run.shop_buy_upgrade(uid) {
                                bought.push(format!("TierUp {name}->T{}({cost}G)", tier + 1));
                            } else {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    run.leave_black_market();
                    trace.push(format!(
                        "Stop {col:02} [{region}] Black Market -> {} (gold left: {}G)",
                        if bought.is_empty() { "Window shopped".into() } else { bought.join(" + ") },
                        run.gold
                    ));
                }
                _ => {}
            }

            if run.phase == RunPhase::Briefing {
                // Choose altitude & approach angle in Briefing (slightly higher alt for Boss/MiniBoss!)
                run.briefing.alt_frac = if tier == RoomTier::Skirmish { 0.35 } else { 0.60 };
                run.briefing.azimuth_deg = 0.0;
                run.launch_from_briefing();
            }

            // Headless combat skips the camera shot and uses the same briefing geometry.
            if run.phase == RunPhase::BossIntro {
                run.phase = RunPhase::InCombat;
            }
            if run.phase == RunPhase::InCombat {
                let enc_title = run
                    .active_encounter
                    .as_ref()
                    .map(|e| e.title_ascii.clone())
                    .unwrap_or_default();
                let res = simulate_roguelike_room(&run, registry, seed.wrapping_add(step_idx * 7919 + 17));
                total_combat_secs += res.dur_s;
                total_snipes += res.pilot_snipes;
                total_bails += res.bailouts;
                total_airf += res.airframe_kills;
                let hp_left = (res.dmg.overall_integrity() * 100.0).round() as i32;

                if !res.won {
                    trace.push(format!(
                        "Stop {col:02} [{region}] {enc_title} -> {} ({:.1}s, kills={}, plane={})",
                        res.reason, res.dur_s, res.kills, run.player_plane
                    ));
                    return CampaignRunResult {
                        start_plane,
                        final_plane: run.player_plane.clone(),
                        won: false,
                        rooms_cleared: run.rooms_cleared,
                        events_visited: run.events_visited,
                        kills: run.kills + res.kills,
                        pilot_snipes: total_snipes,
                        bailouts: total_bails,
                        airframe_kills: total_airf,
                        total_combat_secs,
                        mods_installed: run.active_aircraft().installed_mods.len(),
                        spaded: run.is_spaded(),
                        died_col: Some(col),
                        died_encounter: Some(enc_title),
                        died_reason: Some(res.reason),
                        trace,
                    };
                }

                trace.push(format!(
                    "Stop {col:02} [{region}] {enc_title} -> WIN ({:.1}s, HP={hp_left}%, kills={} [snipe={} bail={} hull={}])",
                    res.dur_s, res.kills, res.pilot_snipes, res.bailouts, res.airframe_kills
                ));
                run.on_room_cleared(&res.ac, &res.dmg, res.kills);
            }
        }

        if run.phase == RunPhase::PostCombatReward {
            if let Some(grant) = run.pending_miniboss_grant.clone() {
                run.acknowledge_miniboss_grant();
                trace.push(format!(
                    "   -> +{}G & MINI-BOSS DIRECT PROMOTION: {} -> {} [Rank {}] (Squadron: {}, Gold: {}G)",
                    run.last_gold_earned,
                    grant.from_plane,
                    grant.granted_plane,
                    grant.granted_rank,
                    run.squadron.len(),
                    run.gold
                ));
            } else if run.hangar_full() {
                run.skip_post_combat_plane();
                trace.push("   -> Hangar full, salvaged parts (+20G)".into());
            } else if let Some((best_i, offer)) = run
                .reward_choices
                .iter()
                .enumerate()
                .max_by(|a, b| {
                    // Prefer SameLineNext first so we advance cleanly along our main tech line!
                    let sa = a.1.br + if a.1.origin == crate::roguelike::DropOrigin::SameLineNext { 1.5 } else { 0.0 };
                    let sb = b.1.br + if b.1.origin == crate::roguelike::DropOrigin::SameLineNext { 1.5 } else { 0.0 };
                    sa.total_cmp(&sb)
                })
                .map(|(i, o)| (i, o.clone()))
            {
                run.claim_post_combat_plane(best_i);
                trace.push(format!(
                    "   -> +{}G & Collected {} [Rank {} · BR {:.1}] (Squadron: {}, Gold: {}G)",
                    run.last_gold_earned,
                    offer.plane_name,
                    offer.tech_rank,
                    offer.br,
                    run.squadron.len(),
                    run.gold
                ));
            } else {
                run.skip_post_combat_plane();
            }
        }

        step_idx += 1;
        if step_idx > 24 {
            break;
        }
    }

    CampaignRunResult {
        start_plane,
        final_plane: run.player_plane.clone(),
        won: run.phase == RunPhase::RunVictory,
        rooms_cleared: run.rooms_cleared,
        events_visited: run.events_visited,
        kills: run.kills,
        pilot_snipes: total_snipes,
        bailouts: total_bails,
        airframe_kills: total_airf,
        total_combat_secs,
        mods_installed: run.active_aircraft().installed_mods.len(),
        spaded: run.is_spaded(),
        died_col: None,
        died_encounter: None,
        died_reason: None,
        trace,
    }
}

fn run_campaign_balance_sim(args: &[String]) {
    let runs_per_plane: usize = args
        .iter()
        .position(|a| a == "--runs")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(10).max(1);

    let registry: Arc<std::collections::HashMap<String, AircraftSpec>> = Arc::new(
        openthunder::plane_config::default_planes()
            .iter()
            .map(|c| {
                let s = AircraftSpec::from_config(c);
                (s.name.clone(), s)
            })
            .collect(),
    );

    let t0 = std::time::Instant::now();
    let planes = crate::roguelike::STARTER_PLANES;
    let paired = args.iter().any(|arg| arg == "--paired");
    let mut jobs: Vec<(&'static str, u64)> = Vec::new();
    for (pi, &plane) in planes.iter().enumerate() {
        for r in 0..runs_per_plane {
            let seed = 2026_1224_u64
                .wrapping_add(if paired { 0 } else { (pi as u64) * 100_003 })
                .wrapping_add((r as u64) * 7_919);
            jobs.push((plane, seed));
        }
    }

    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(jobs.len().max(1));
    let chunk_size = jobs.len().div_ceil(threads);
    let mut results: Vec<CampaignRunResult> = Vec::with_capacity(jobs.len());

    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(threads);
        for chunk in jobs.chunks(chunk_size) {
            let reg = Arc::clone(&registry);
            handles.push(scope.spawn(move || {
                chunk
                    .iter()
                    .map(|&(plane, seed)| simulate_full_campaign(plane, seed, &reg))
                    .collect::<Vec<_>>()
            }));
        }
        for h in handles {
            results.extend(h.join().unwrap());
        }
    });

    println!(
        "\n=== WWII EUROPE SQUADRON ROGUELIKE BENCHMARK ({} runs in {:.2}s) ===",
        results.len(),
        t0.elapsed().as_secs_f32()
    );

    for &plane in &planes {
        let sub: Vec<&CampaignRunResult> =
            results.iter().filter(|r| r.start_plane == plane).collect();
        let wins = sub.iter().filter(|r| r.won).count();
        let avg_rooms =
            sub.iter().map(|r| r.rooms_cleared as f32).sum::<f32>() / sub.len().max(1) as f32;
        let avg_evts =
            sub.iter().map(|r| r.events_visited as f32).sum::<f32>() / sub.len().max(1) as f32;
        let avg_kills =
            sub.iter().map(|r| r.kills as f32).sum::<f32>() / sub.len().max(1) as f32;
        let avg_min = sub
            .iter()
            .filter(|r| r.won)
            .map(|r| r.total_combat_secs / 60.0)
            .sum::<f32>()
            / wins.max(1) as f32;
        let spaded = sub.iter().filter(|r| r.spaded).count();
        let first = sub.iter().filter(|r| r.rooms_cleared > 0).count();
        let stalls = sub.iter().filter(|r| matches!(r.died_reason, Some("TIMEOUT" | "AMMO_TIMEOUT"))).count();
        println!(
            "  {plane:<18} | Clear: {:>2}/{:<2} ({:>5.1}%) | Combats:{:>4.1} Evts:{:>3.1} | Kills:{:>4.1} | WinCombat:{:>4.1}m | Spaded: {} | First: {first} | Stalled: {stalls}",
            wins,
            sub.len(),
            wins as f32 / sub.len().max(1) as f32 * 100.0,
            avg_rooms,
            avg_evts,
            avg_kills,
            avg_min,
            spaded
        );
    }

    let total_wins = results.iter().filter(|r| r.won).count();
    let tot_snipes: u32 = results.iter().map(|r| r.pilot_snipes).sum();
    let tot_bails: u32 = results.iter().map(|r| r.bailouts).sum();
    let tot_airf: u32 = results.iter().map(|r| r.airframe_kills).sum();
    let tot_k = (tot_snipes + tot_bails + tot_airf).max(1) as f32;
    let avg_win_combat_m = results
        .iter()
        .filter(|r| r.won)
        .map(|r| r.total_combat_secs / 60.0)
        .sum::<f32>()
        / total_wins.max(1) as f32;

    println!(
        "\nOVERALL CLEAR RATE: {}/{} ({:.1}%) | Avg Win Combat Time: {:.1} min (est total w/ UI: ~{:.1} min)",
        total_wins,
        results.len(),
        total_wins as f32 / results.len().max(1) as f32 * 100.0,
        avg_win_combat_m,
        avg_win_combat_m + 3.0
    );
    println!(
        "KILL MECHANIC BREAKDOWN: Pilot Snipes {:.1}% ({}) | Active Bailouts {:.1}% ({}) | Airframe/Crash {:.1}% ({})",
        tot_snipes as f32 / tot_k * 100.0,
        tot_snipes,
        tot_bails as f32 / tot_k * 100.0,
        tot_bails,
        tot_airf as f32 / tot_k * 100.0,
        tot_airf
    );

    let mut col_deaths = [0usize; crate::roguelike::MAP_COLUMNS];
    let mut enc_deaths: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut reason_counts: std::collections::HashMap<&'static str, usize> =
        std::collections::HashMap::new();
    for r in &results {
        if let Some(c) = r.died_col {
            if c < col_deaths.len() {
                col_deaths[c] += 1;
            }
        }
        if let Some(ref enc) = r.died_encounter {
            *enc_deaths.entry(enc.clone()).or_insert(0) += 1;
        }
        if let Some(rsn) = r.died_reason {
            *reason_counts.entry(rsn).or_insert(0) += 1;
        }
    }
    println!(
        "Deaths by Col [0..{}]: {:?} | Reasons: {:?}",
        col_deaths.len() - 1, col_deaths, reason_counts
    );
    let mut sorted_enc: Vec<(String, usize)> = enc_deaths.into_iter().collect();
    sorted_enc.sort_by(|a, b| b.1.cmp(&a.1));
    println!("Top Killer Encounters:");
    for (enc, cnt) in sorted_enc.iter().take(6) {
        println!("  {:>2}x  {enc}", cnt);
    }

    if let Some(sample) = results
        .iter()
        .find(|r| r.won)
        .or_else(|| results.iter().max_by_key(|r| r.rooms_cleared))
    {
        println!(
            "\n--- Sample Full 11-Stop Europe Run ({} -> {}, won={}, kills={}, combat={:.1}m, mods={}) ---",
            sample.start_plane,
            sample.final_plane,
            sample.won,
            sample.kills,
            sample.total_combat_secs / 60.0,
            sample.mods_installed
        );
        for line in &sample.trace {
            println!("  {line}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p40e_spec() -> AircraftSpec {
        AircraftSpec::from_config(
            &openthunder::plane_config::default_planes()
                .into_iter()
                .find(|c| c.name == "P-40E Warhawk")
                .unwrap(),
        )
    }

    #[test]
    fn passive_player_gets_shot_down_quickly_with_unified_hp_model() {
        use crate::roguelike::{RoguelikeRun, RunPhase};

        let run = RoguelikeRun::new_campaign(true, "P-36A Hawk".into(), 99, RunPhase::InCombat);
        let mut player_spec = AircraftSpec::from_config(
            &openthunder::plane_config::default_planes()
                .into_iter()
                .find(|c| c.name == "P-36A Hawk")
                .unwrap(),
        );
        let base_hp = player_spec.max_health;
        run.apply_upgrades_to_spec(&mut player_spec);
        // Stock player aircraft MUST share the EXACT same base max_health as AI aircraft!
        assert!(
            (player_spec.max_health - base_hp).abs() < 0.01,
            "Player base HP ({}) must match AI base HP ({})",
            player_spec.max_health,
            base_hp
        );

        let mut enemy_spec = AircraftSpec::from_config(
            &openthunder::plane_config::default_planes()
                .into_iter()
                .find(|c| c.name == "He 112 B-0")
                .unwrap(),
        );
        // Apply Act I Skirmish enemy scaling (the weakest early-game enemy!)
        let slot = crate::roguelike::EncounterEnemy {
            plane_name: "He 112 B-0",
            callsign_zh: "He 112".into(),
            callsign_ascii: "He 112".into(),
            rank: crate::roguelike::EnemyRank::Regular,
            alt_offset_m: 0.0,
            stagger_m: 0.0,
            lateral_m: 0.0,
            hp_mult: 1.0,
            power_mult: 1.0,
            roll_mult: 1.0,
            gun_damage_mult: 1.0,
            ai_skill: 0.55,
        };
        let eff_dmg = slot.effective_gun_damage_mult(&enemy_spec);
        let spread = slot.gun_spread_mult();
        for g in &mut enemy_spec.guns {
            g.damage *= eff_dmg;
            g.spread *= spread;
        }

        // Player flies straight & level ("放水") with Act I enemy 360m directly on its 6!
        let mut player = SimFighter::new(
            player_spec,
            Vec3::new(0.0, 1400.0, -360.0),
            Quat::IDENTITY,
            110.0,
            AiPolicyParams::for_plane("P-36A Hawk"),
            101,
            "P-36A Hawk",
        );
        let mut enemy = SimFighter::new(
            enemy_spec,
            Vec3::new(0.0, 1400.0, 0.0),
            Quat::IDENTITY,
            115.0,
            slot.ai_params("He 112 B-0"),
            202,
            "He 112 B-0",
        );

        let mut rng = Rng::new(777);
        let mut bullets: Vec<SimBullet> = Vec::new();
        let mut shots = 0u32;
        let mut killed_at = None;
        for step in 0..(14.0 / SIM_DT) as u32 {
            let t = step as f32 * SIM_DT;
            // Player holds straight level flight with zero evasion ("放水")!
            player.ac.controls = Default::default();
            player.ac.throttle = 0.78;
            player.ac.trigger = false;

            let p_snap = player.target_snapshot();
            step_fighter_ai(
                &mut enemy.ai,
                &enemy.tf,
                &mut enemy.ac,
                &enemy.dmg,
                p_snap,
                false,
                1400.0,
                t,
                SIM_DT,
            );
            fire_sim_guns(&mut enemy, 1, SIM_DT, &mut rng, &mut bullets, &mut shots);
            step_aircraft_physics(&mut player.tf, &mut player.ac, &mut player.dmg, 0.0, SIM_DT);
            step_aircraft_physics(&mut enemy.tf, &mut enemy.ac, &mut enemy.dmg, 0.0, SIM_DT);
            player.dmg.step_survival_and_bailout(&player.tf, &player.ac, 0.0, SIM_DT, true);

            let mut bi = 0;
            while bi < bullets.len() {
                let p0 = bullets[bi].pos;
                let mut v = bullets[bi].vel;
                v += Vec3::NEG_Y * COMBAT_GRAVITY * SIM_DT;
                v *= 1.0 - COMBAT_DRAG * v.length() * SIM_DT;
                let p1 = p0 + v * SIM_DT;
                bullets[bi].pos = p1;
                bullets[bi].vel = v;
                bullets[bi].life -= SIM_DT;
                if bullets[bi].life <= 0.0 || p1.y < 0.0 {
                    bullets.swap_remove(bi);
                    continue;
                }
                if let Some(th) = segment_hits_box(&player.tf, p0, p1, HIT_HALF_EXTENTS) {
                    let sec = classify_hit(&player.tf, p0.lerp(p1, th));
                    player.dmg.apply_damage(sec, bullets[bi].damage);
                    bullets.swap_remove(bi);
                } else {
                    bi += 1;
                }
            }
            if player.dmg.is_out_of_action() || player.ac.on_ground {
                killed_at = Some(t);
                break;
            }
        }
        assert!(
            killed_at.is_some_and(|t| t <= 12.0),
            "Passive player flying straight in front of Act I enemy MUST be shot down cleanly (killed_at={killed_at:?}, remaining_hp={:.0}%)",
            player.dmg.overall_integrity() * 100.0
        );
    }

    #[test]
    fn headless_self_play_match_runs_cleanly_without_ground_crashes() {
        let spec = p40e_spec();
        let p = AiPolicyParams::trained();
        let report = simulate_dogfight(&spec, Scenario::HeadOnMerge, p, p, 42, false);
        assert!(
            report.min_alt_a > 120.0 && report.min_alt_b > 120.0,
            "mirror fighters should stay safely airborne: min_alt=({:.1}, {:.1})",
            report.min_alt_a,
            report.min_alt_b
        );
        assert!(
            report.outcome != MatchOutcome::CrashA
                && report.outcome != MatchOutcome::CrashB
                && report.outcome != MatchOutcome::MutualCollision,
            "unexpected crash/collision: {:?}",
            report.outcome
        );
        assert!(
            report.distinct_maneuvers_avg() >= 3.0,
            "should perform varied BFM maneuvers, got {:.1}",
            report.distinct_maneuvers_avg()
        );
    }

    #[test]
    #[ignore]
    fn bench_autopilot_campaign() {
        run_campaign_balance_sim(&["--sim-campaign".into(), "--runs".into(), "20".into()]);
    }
}
