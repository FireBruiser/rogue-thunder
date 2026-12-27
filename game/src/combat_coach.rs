//! Pilot-facing advice. Geometry is evaluated every frame, but the sentence
//! and the small instrument readouts have their own, slower update rates.
use super::{AiAction, Aircraft, DamageModel, FighterAi};
use crate::{combat::GRAVITY, ui_theme::*};
use bevy::prelude::*;

const READ_SECONDS: f32 = 3.2;
const CONFIRM_SECONDS: f32 = 0.5;
const SAMPLE_SECONDS: f32 = 0.6;
const REVERSAL_SECONDS: f32 = 4.0;
const ROLL_FLOOR: f32 = 450.;
const DIVE_FLOOR: f32 = 760.;

#[derive(Clone, Copy, Debug)]
pub struct TacticalSituation {
    entity: Entity,
    pub range_m: f32,
    pub closure_mps: f32,
    pub aspect_deg: f32,
    pub off_nose_deg: f32,
    pub enemy_aim_at_us_deg: f32,
    pub(super) alt_diff_m: f32,
    pub(super) speed_diff_kmh: f32,
    pub(super) energy_diff_m: f32,
    lateral: f32,
}

impl TacticalSituation {
    pub(super) fn measure(
        entity: Entity,
        own: &Transform,
        plane: &Aircraft,
        enemy: &Transform,
        other: &Aircraft,
    ) -> Self {
        let offset = enemy.translation - own.translation;
        let range_m = offset.length().max(1.);
        let dir = offset / range_m;
        let nose = own.rotation * Vec3::NEG_Z;
        // A bank or a barrel roll must not swap left and right on the HUD.
        let right = nose.cross(Vec3::Y).normalize_or_zero();
        let aspect_deg = (enemy.rotation * Vec3::NEG_Z)
            .angle_between(dir)
            .to_degrees();
        Self {
            entity,
            range_m,
            closure_mps: (plane.velocity - other.velocity).dot(dir), // positive = getting closer
            aspect_deg,
            off_nose_deg: nose.angle_between(dir).to_degrees(),
            enemy_aim_at_us_deg: 180. - aspect_deg,
            alt_diff_m: -offset.y,
            speed_diff_kmh: (plane.ias - other.ias) * 3.6,
            energy_diff_m: -offset.y
                + (plane.velocity.length_squared() - other.velocity.length_squared())
                    / (2. * GRAVITY),
            lateral: dir.dot(right),
        }
    }

    fn head_on(self) -> bool {
        self.range_m < 420.
            && self.closure_mps > 65.
            && self.off_nose_deg < 32.
            && self.enemy_aim_at_us_deg < 32.
    }

    fn on_tail(self) -> bool {
        let cone = if self.range_m < 500. { 34. } else { 22. };
        self.off_nose_deg > 95. && self.range_m < 1050. && self.enemy_aim_at_us_deg < cone
    }

    fn ahead_and_exposed(self) -> bool {
        self.off_nose_deg < 72. && self.enemy_aim_at_us_deg > 55. && self.range_m < 850.
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Priority {
    Routine,
    Caution,
    Opportunity,
    Defense,
    Recovery,
    Collision,
    Terrain,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Cue {
    PullUp,
    DodgeLeft,
    DodgeRight,
    EaseOff,
    RecoverLevel,
    RecoverDive,
    BreakLeft,
    BreakRight,
    Barrel,
    Scissors,
    SplitS,
    Evade,
    Reverse,
    Exit,
    NoAmmo,
    Cool,
    Offset,
    Extend,
    Merge,
    Zoom,
    Dive,
    HighYoYo,
    Lag,
    Track,
    #[default]
    Pursue,
}

impl Cue {
    fn priority(self) -> Priority {
        use Cue::*;
        use Priority::*;
        match self {
            PullUp => Terrain,
            DodgeLeft | DodgeRight => Collision,
            EaseOff | RecoverLevel | RecoverDive => Recovery,
            BreakLeft | BreakRight | Barrel | Scissors | SplitS | Evade => Defense,
            Reverse => Opportunity,
            NoAmmo | Cool | Exit | Merge => Caution,
            _ => Routine,
        }
    }

    pub(super) fn color(self) -> Color {
        use Cue::*;
        match self {
            PullUp | DodgeLeft | DodgeRight | EaseOff | Evade | NoAmmo => ACCENT_RED,
            BreakLeft | BreakRight | Barrel | Scissors | SplitS | RecoverLevel | RecoverDive
            | Offset | Cool => ACCENT_ORANGE,
            Reverse => ACCENT_GREEN,
            Exit | Extend | Zoom => ACCENT_CYAN,
            _ => PAPER,
        }
    }

    #[rustfmt::skip]
    pub(super) fn text(self, cjk: bool) -> (&'static str, &'static str) {
        use Cue::*;
        let (zh, tip, en, fallback) = match self {
            PullUp => ("立即拉起", "贴近地面，先滚平机翼，再平稳拉起", "Pull up", "Level wings and pull clear of terrain"),
            DodgeLeft => ("左偏避撞", "迎头接近，向左错开，擦肩后再回转", "Dodge left", "Pass left, turn back once clear"),
            DodgeRight => ("右偏避撞", "迎头接近，向右错开，擦肩后再回转", "Dodge right", "Pass right, turn back once clear"),
            EaseOff => ("高速改出", "接近限速，收油缓拉，速度下降再转", "Slow down", "Cut power and ease out of the dive"),
            RecoverLevel => ("低空保速", "速度不足，松杆加油，稳住高度再转", "Gain speed", "Ease off, add power, stay level"),
            RecoverDive => ("浅降增速", "松杆加油，斜向浅降，提速后再回转", "Shallow dive", "Unload, dip the nose, then turn"),
            BreakLeft => ("向左急转", "后方被咬，压左翼拉杆，等敌冲前再反转", "Break left", "Bank left and pull. Reverse if passed"),
            BreakRight => ("向右急转", "后方被咬，压右翼拉杆，等敌冲前再反转", "Break right", "Bank right and pull. Reverse if passed"),
            Barrel => ("桶滚诱超", "追兵逼近，轻拉带滚，等它冲前再反咬", "Barrel roll", "Pull and roll. Cut in after the pass"),
            Scissors => ("滚转剪刀", "近距交错，斜拉滚转，错身后切向敌尾", "Scissors", "Roll up, cross, then turn behind"),
            SplitS => ("半滚倒转", "高度充足，滚到倒飞，下拉半圈再改平", "Split-S", "Roll inverted, pull through, level"),
            Evade => ("侧转避弹", "遭到射击，侧倾拉杆，脱离弹线再转回", "Evade", "Bank and pull out of the line of fire"),
            Reverse => ("抢尾反击", "追兵已冲到前方，加油转向敌尾", "Reverse", "Attacker ahead. Power up, turn in"),
            Exit => ("突围返航", "改平加速，与所有追兵拉开到 1.2 公里", "Disengage", "Extend to 1.2 km from all pursuers"),
            NoAmmo => ("弹药耗尽", "避开对头，保持速度拉开距离", "Guns empty", "Avoid the merge and extend"),
            Cool => ("枪管过热", "松开扳机，跟住敌尾，等枪管冷却", "Cool guns", "Release trigger and trail the target"),
            Offset => ("侧向拉开", "敌高我低，侧转保速，等敌俯冲再切入", "Offset", "Stay fast. Turn in as they dive"),
            Extend => ("拉距增速", "松杆加油拉开距离，速度恢复再回转", "Extend", "Unload and accelerate before turning"),
            Merge => ("错身抢弯", "迎头接近，先偏离敌机航线，再切向敌尾", "Offset pass", "Offset first, then turn behind"),
            Zoom => ("跃升脱离", "借余速斜爬，拉开后再回头俯冲", "Zoom climb", "Climb away, turn back once clear"),
            Dive => ("俯冲截击", "从高处切入，掠过后拉起，别跟着盘旋", "Dive pass", "Dive in, zoom out after the pass"),
            HighYoYo => ("高悠悠", "接近太快，斜拉升减速，再压回敌尾", "High yo-yo", "Climb to slow, roll back onto tail"),
            Lag => ("后置追踪", "机头指向敌尾后方，避免冲到它前面", "Lag pursuit", "Aim behind the tail to avoid passing"),
            Track => ("稳住瞄准", "跟住提前圈，变绿后再短点射", "Track lead", "Follow the lead pip. Burst on green"),
            Pursue => ("切向敌尾", "从侧后方接近，跟住转弯，别急着开火", "Pursue", "Close from the rear quarter, hold fire"),
        };
        if cjk { (zh, tip) } else { (en, fallback) }
    }
}

#[derive(Default)]
pub(super) struct Coach {
    pub(super) cue: Cue,
    pub(super) sample: Option<TacticalSituation>,
    sample_age: f32,
    held: f32,
    pending: Cue,
    pending_age: f32,
    pursuer: Option<Entity>,
    pursuit_age: f32,
}

impl Coach {
    /// The aim reticle can be locked to the mission target or a damaged enemy.
    /// Keep a separate watch on attackers and remember who actually passed us.
    fn focus(
        &mut self,
        dt: f32,
        locked: TacticalSituation,
        contacts: impl Iterator<Item = TacticalSituation>,
    ) -> TacticalSituation {
        self.pursuit_age += dt;
        let mut previous = None;
        let mut danger = None;
        let mut best = f32::INFINITY;
        for contact in std::iter::once(locked).chain(contacts) {
            let same = Some(contact.entity) == self.pursuer;
            if same && self.pursuit_age <= REVERSAL_SECONDS {
                previous = Some(contact);
            }
            let score = if contact.head_on() {
                contact.range_m - 2000.
            } else if contact.on_tail() {
                // Prefer a well-aimed attacker. Don't bounce between two similar threats.
                contact.range_m + contact.enemy_aim_at_us_deg * 9. - if same { 120. } else { 0. }
            } else {
                continue;
            };
            if score < best {
                danger = Some(contact);
                best = score;
            }
        }
        if previous.is_none() {
            self.pursuer = None;
        }
        if let Some(contact) = danger {
            if contact.on_tail() {
                self.pursuer = Some(contact.entity);
                self.pursuit_age = 0.;
            }
            return contact;
        }
        previous
            .filter(|c| c.ahead_and_exposed() || (c.range_m < 850. && c.off_nose_deg > 90.))
            .unwrap_or(locked)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn step(
        &mut self,
        dt: f32,
        locked: TacticalSituation,
        own: &Transform,
        plane: &Aircraft,
        brain: &FighterAi,
        agl: f32,
        bots: &[(Entity, &Transform, &Aircraft, &DamageModel, &FighterAi)],
    ) {
        // Air starts have velocity immediately, but IAS is populated by FlightSet
        // after this system. Never latch a bogus low-speed warning on spawn.
        if plane.ias == 0. && plane.velocity.length_squared() > 1. {
            return;
        }
        let others = bots
            .iter()
            .filter(|(id, _, _, damage, ai)| {
                *id != locked.entity && !ai.downed && !damage.is_out_of_action()
            })
            .map(|(id, tf, ac, _, _)| TacticalSituation::measure(*id, own, plane, tf, ac));
        let contact = self.focus(dt, locked, others);
        let next = self.recommend(contact, contact.entity == locked.entity, plane, brain, agl);
        self.present(dt, contact, next, agl);
    }

    fn recommend(
        &self,
        c: TacticalSituation,
        locked: bool,
        plane: &Aircraft,
        brain: &FighterAi,
        agl: f32,
    ) -> Cue {
        use Cue::*;
        let p = &brain.params;
        let plan = brain.planned.map(|m| m.action);
        let suggests = |action| locked && (brain.current == action || plan == Some(action));
        let slow = plane.ias < p.min_fight_ias
            || plane.alpha >= plane.spec.stall_aoa
            || plane.alpha <= -plane.spec.stall_aoa_neg;
        let exiting = brain.order == crate::ai::FlightOrder::BreakAway;
        // The pilot AI already predicts pull-out distance from sink and attitude.
        if agl < 155.
            || brain.current == AiAction::TerrainPullUp
            || plan == Some(AiAction::TerrainPullUp)
        {
            return PullUp;
        }
        if c.head_on() {
            return if c.lateral > 0.06
                || (c.lateral.abs() <= 0.06 && suggests(AiAction::HeadonBreakLeft))
            {
                DodgeLeft
            } else {
                DodgeRight
            };
        }
        if plane.ias > plane.spec.max_ias * 0.94 {
            return EaseOff;
        }
        if slow {
            return if agl > DIVE_FLOOR {
                RecoverDive
            } else {
                RecoverLevel
            };
        }

        let roll_ok = plane.ias < plane.spec.aileron_effective_speed * 1.15;
        let can_roll = roll_ok && plane.ias > p.min_fight_ias + 8. && agl > ROLL_FLOOR;
        if c.on_tail() {
            // Barrel rolls make sense only against a rapidly overtaking attacker.
            // Never bleed speed just because the shadow pilot rolled the dice.
            let trap_range = if suggests(AiAction::BarrelRoll) {
                360.
            } else {
                280.
            };
            if !exiting && can_roll && c.range_m < trap_range && c.closure_mps > 18. {
                return Barrel;
            }
            if suggests(AiAction::SplitS)
                && can_roll
                && agl > p.split_s_min_agl.max(900.)
                && c.range_m > 380.
                && plane.ias < p.corner_ias * 1.12
            {
                return SplitS;
            }
            if c.lateral.abs() < 0.12 {
                // Dead astern: keep the existing break or use the AI's committed side.
                if matches!(self.cue, BreakLeft | BreakRight) {
                    return self.cue;
                }
                if suggests(AiAction::BreakTurnLeft) {
                    return BreakLeft;
                }
                return BreakRight;
            }
            return if c.lateral < 0. {
                BreakLeft
            } else {
                BreakRight
            };
        }
        if brain.under_fire_timer > 1.5 {
            return Evade;
        }
        if exiting || brain.current == AiAction::Disengage {
            return Exit;
        }
        if !plane.ammo.iter().any(|&n| n > 0) {
            return NoAmmo;
        }
        if self.pursuer == Some(c.entity) && c.ahead_and_exposed() {
            return Reverse;
        }
        if c.range_m < p.merge_lead_turn_range.max(650.)
            && c.off_nose_deg < 40.
            && c.aspect_deg > 130.
            && c.closure_mps > 65.
        {
            return Merge;
        }
        if can_roll
            && suggests(AiAction::RollingScissors)
            && c.range_m < p.scissors_range
            && (55.0..135.).contains(&c.off_nose_deg)
            && (70.0..145.).contains(&c.aspect_deg)
            && plane.ias < p.corner_ias * 1.15
        {
            return Scissors;
        }
        if plane.gun_overheated {
            return Cool;
        }
        if c.range_m < p.lag_range_max && c.closure_mps > p.lag_closure_min && c.aspect_deg < 80. {
            return if suggests(AiAction::HighYoYo) && plane.ias >= p.corner_ias {
                HighYoYo
            } else {
                Lag
            };
        }
        if c.off_nose_deg < 24. && c.range_m < p.gun_enter_range && c.range_m >= 65. {
            return Track;
        }
        if c.energy_diff_m < -140. && c.alt_diff_m < -120. && c.aspect_deg > 75. {
            return Offset;
        }
        if (self.pursuer == Some(c.entity) && c.off_nose_deg > 90.)
            || (suggests(AiAction::Extend) && plane.ias < p.corner_ias)
            || (c.energy_diff_m < -140. && plane.ias < p.corner_ias && c.off_nose_deg > 60.)
        {
            return Extend;
        }
        if suggests(AiAction::ZoomClimb) && plane.ias > p.corner_ias {
            return Zoom;
        }
        if suggests(AiAction::DiveAttack) && c.alt_diff_m > p.bnz_alt_adv && agl > DIVE_FLOOR {
            return Dive;
        }
        if suggests(AiAction::LagPursuit) && c.off_nose_deg < 70. {
            return Lag;
        }
        Pursue
    }

    fn present(&mut self, dt: f32, contact: TacticalSituation, next: Cue, agl: f32) {
        use Cue::*;
        use Priority::*;
        self.held += dt;
        self.sample_age += dt;
        if self.pending != next {
            self.pending = next;
            self.pending_age = 0.;
        }
        self.pending_age += dt;
        let changed = self.sample.is_none_or(|s| s.entity != contact.entity);
        let current = self.cue.priority();
        let priority = next.priority();
        // Escalations and a real crossing are time-critical. Drop stale directions
        // promptly, but don't flip left/right as a pursuer weaves near dead six.
        let immediate = self.sample.is_none()
            || priority > current
            || (next == Reverse && current == Defense)
            || (changed && (current >= Opportunity || priority >= Opportunity))
            || (matches!(self.cue, RecoverDive | Dive | SplitS) && agl <= DIVE_FLOOR)
            || (matches!(self.cue, Barrel | Scissors) && agl <= ROLL_FLOOR);
        let expired = match self.cue {
            PullUp | DodgeLeft | DodgeRight | EaseOff | RecoverDive | RecoverLevel => {
                self.held >= 1.2 || priority == Defense
            }
            Barrel | Scissors | SplitS | Evade => true,
            BreakLeft | BreakRight => priority < Defense,
            Reverse => !contact.ahead_and_exposed(),
            Track => contact.off_nose_deg > 60. || contact.range_m > 1350.,
            Merge => contact.off_nose_deg > 90. || contact.closure_mps < 0.,
            _ => false,
        };
        let confirmed = self.pending_age >= CONFIRM_SECONDS;
        let switch = next != self.cue
            && (immediate
                || (confirmed && (self.held >= READ_SECONDS || expired))
                || (next == Barrel && self.pending_age >= 0.2 && self.held >= 1.2));
        if switch {
            self.cue = next;
            self.held = 0.;
        }
        if switch || changed || self.sample_age >= SAMPLE_SECONDS {
            self.sample = Some(contact);
            self.sample_age = 0.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cue::*, *};
    use crate::{ai::PlannedMove, aircraft::AircraftSpec};

    fn aircraft() -> (Aircraft, FighterAi) {
        let cfg = openthunder::plane_config::default_planes()
            .into_iter()
            .find(|c| c.name == "P-40E Warhawk")
            .unwrap();
        let mut plane = Aircraft::new(AircraftSpec::from_config(&cfg));
        plane.ias = 85.;
        plane.velocity = Vec3::NEG_Z * plane.ias;
        (plane, FighterAi::new(cfg.name, 42, false))
    }

    fn encounter(plane: &Aircraft, x: f32, z: f32, gain: f32) -> TacticalSituation {
        let mut other = plane.clone();
        other.velocity += Vec3::NEG_Z * gain;
        other.ias += gain;
        TacticalSituation::measure(
            Entity::from_bits(1),
            &Transform::IDENTITY,
            plane,
            &Transform::from_xyz(x, 0., z),
            &other,
        )
    }

    #[test]
    fn rear_geometry_overrules_gun_attack_but_plan_breaks_a_dead_six_tie() {
        let (plane, mut ai) = aircraft();
        ai.current = AiAction::GunAttack;
        ai.planned = Some(PlannedMove {
            action: AiAction::BreakTurnLeft,
            execute_in: 0.3,
            side: -1,
        });
        let cue = |x| {
            Coach::default().recommend(encounter(&plane, x, 400., 10.), true, &plane, &ai, 1200.)
        };
        assert_eq!(cue(-110.), BreakLeft);
        assert_eq!(cue(110.), BreakRight);
        assert_eq!(cue(0.), BreakLeft);
    }

    #[test]
    fn positive_closure_and_maneuvering_room_are_required_for_a_trap() {
        let (mut plane, mut ai) = aircraft();
        ai.current = AiAction::BarrelRoll;
        let fast = encounter(&plane, -40., 200., 42.);
        let opening = encounter(&plane, -40., 200., -42.);
        assert!(fast.closure_mps > 40. && opening.closure_mps < -40.);
        let coach = Coach::default();
        assert_eq!(coach.recommend(fast, true, &plane, &ai, 1100.), Barrel);
        assert_eq!(
            coach.recommend(opening, true, &plane, &ai, 1100.),
            BreakLeft
        );
        assert_eq!(coach.recommend(fast, true, &plane, &ai, 330.), BreakLeft);
        plane.ias = ai.params.min_fight_ias - 1.;
        assert_eq!(coach.recommend(fast, true, &plane, &ai, 1100.), RecoverDive);
        assert_eq!(coach.recommend(fast, true, &plane, &ai, 340.), RecoverLevel);
        assert_eq!(coach.recommend(fast, true, &plane, &ai, 100.), PullUp);
    }

    #[test]
    fn reversal_requires_the_same_attacker_to_cross_and_lose_aim() {
        let (plane, ai) = aircraft();
        let mut coach = Coach::default();
        let tail = encounter(&plane, -40., 200., 42.);
        let ahead = encounter(&plane, -55., -220., 42.);
        let locked = TacticalSituation {
            entity: Entity::from_bits(2),
            ..ahead
        };
        assert_eq!(
            coach.focus(0.1, locked, [tail].into_iter()).entity,
            tail.entity
        );
        assert_ne!(coach.recommend(locked, true, &plane, &ai, 1200.), Reverse);
        let aimed = TacticalSituation {
            enemy_aim_at_us_deg: 23.,
            ..ahead
        };
        assert_ne!(coach.recommend(aimed, true, &plane, &ai, 1200.), Reverse);
        let focus = coach.focus(0.5, locked, [ahead].into_iter());
        assert_eq!(coach.recommend(focus, false, &plane, &ai, 1200.), Reverse);
        let second = TacticalSituation {
            entity: Entity::from_bits(3),
            ..tail
        };
        assert_eq!(
            coach.focus(0.1, locked, [ahead, second].into_iter()).entity,
            second.entity
        );
        let later = TacticalSituation {
            entity: second.entity,
            ..ahead
        };
        coach.focus(REVERSAL_SECONDS + 0.1, locked, [later].into_iter());
        assert!(coach.pursuer.is_none());
    }

    #[test]
    fn air_start_waits_for_real_ias_and_samples_readouts_independently() {
        let (mut plane, ai) = aircraft();
        let mut coach = Coach::default();
        let front = encounter(&plane, 60., -1200., 0.);
        plane.ias = 0.;
        coach.step(0.02, front, &Transform::IDENTITY, &plane, &ai, 1400., &[]);
        assert!(coach.sample.is_none());
        plane.ias = 84.;
        coach.step(0.02, front, &Transform::IDENTITY, &plane, &ai, 1400., &[]);
        assert_eq!(coach.cue, Pursue);
        let closer = TacticalSituation {
            range_m: 1150.,
            ..front
        };
        coach.step(0.3, closer, &Transform::IDENTITY, &plane, &ai, 1400., &[]);
        assert_eq!(coach.sample.unwrap().range_m, front.range_m);
        coach.step(0.31, closer, &Transform::IDENTITY, &plane, &ai, 1400., &[]);
        assert_eq!(coach.sample.unwrap().range_m, closer.range_m);
    }

    #[test]
    fn split_s_and_scissors_require_the_plan_and_matching_geometry() {
        let (mut plane, mut ai) = aircraft();
        let coach = Coach::default();
        plane.ias = ai.params.corner_ias;
        let behind = encounter(&plane, 105., 500., 5.);
        ai.planned = Some(PlannedMove {
            action: AiAction::SplitS,
            execute_in: 0.4,
            side: 1,
        });
        assert_eq!(coach.recommend(behind, true, &plane, &ai, 1450.), SplitS);
        assert_eq!(coach.recommend(behind, true, &plane, &ai, 530.), BreakRight);
        assert_eq!(
            coach.recommend(behind, false, &plane, &ai, 1450.),
            BreakRight
        );
        ai.current = AiAction::RollingScissors;
        ai.planned = None;
        let crossing = encounter(&plane, 150., 5., 0.);
        assert_eq!(coach.recommend(crossing, true, &plane, &ai, 950.), Scissors);
        assert_ne!(coach.recommend(crossing, true, &plane, &ai, 300.), Scissors);
    }

    #[test]
    fn higher_opponent_calls_for_an_offset_but_collision_preempts_it() {
        let (plane, mut ai) = aircraft();
        ai.current = AiAction::DiveAttack;
        let mut other = plane.clone();
        other.velocity = -plane.velocity;
        let approach = |x, y, z| {
            TacticalSituation::measure(
                Entity::from_bits(1),
                &Transform::IDENTITY,
                &plane,
                &Transform::from_xyz(x, y, z)
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
                &other,
            )
        };
        let mut coach = Coach::default();
        let high = approach(0., 400., -1600.);
        let close = approach(40., 0., -300.);
        coach.step(0.02, high, &Transform::IDENTITY, &plane, &ai, 1100., &[]);
        assert_eq!(coach.cue, Offset);
        coach.step(0.02, close, &Transform::IDENTITY, &plane, &ai, 1100., &[]);
        assert_eq!(coach.cue, DodgeLeft);
        assert_eq!(coach.sample.unwrap().range_m, close.range_m);
    }

    #[test]
    fn exit_and_gun_state_never_demand_a_shot() {
        let (mut plane, mut ai) = aircraft();
        let mut coach = Coach::default();
        let front = encounter(&plane, 15., -350., 5.);
        assert_eq!(coach.recommend(front, true, &plane, &ai, 1100.), Track);
        plane.gun_overheated = true;
        assert_eq!(coach.recommend(front, true, &plane, &ai, 1100.), Cool);
        plane.ammo.fill(0);
        assert_eq!(coach.recommend(front, true, &plane, &ai, 1100.), NoAmmo);
        coach.pursuer = Some(front.entity);
        ai.order = crate::ai::FlightOrder::BreakAway;
        assert_eq!(coach.recommend(front, true, &plane, &ai, 1100.), Exit);
        ai.planned = Some(PlannedMove {
            action: AiAction::TerrainPullUp,
            execute_in: 0.6,
            side: 1,
        });
        assert_eq!(coach.recommend(front, true, &plane, &ai, 500.), PullUp);
    }

    #[test]
    fn readable_hold_filters_chatter_but_not_immediate_danger_or_a_reversal() {
        let (plane, _) = aircraft();
        let mut coach = Coach::default();
        let front = encounter(&plane, 20., -400., 0.);
        let tail = encounter(&plane, 60., 300., 12.);
        coach.present(0.02, front, Pursue, 1200.);
        for _ in 0..30 {
            coach.present(0.1, front, Track, 1200.);
            assert_eq!(coach.cue, Pursue);
        }
        for _ in 0..15 {
            coach.present(0.2, front, Lag, 1200.);
            coach.present(0.2, front, Track, 1200.);
            assert_eq!(coach.cue, Pursue);
        }
        coach.present(0.35, front, Track, 1200.);
        assert_eq!(coach.cue, Track);
        coach.present(0.01, tail, BreakRight, 1200.);
        assert_eq!(coach.cue, BreakRight);
        coach.present(0.2, tail, BreakLeft, 1200.);
        assert_eq!(coach.cue, BreakRight);
        coach.present(0.01, front, Reverse, 1200.);
        assert_eq!(coach.cue, Reverse);
        coach.present(0.01, front, PullUp, 100.);
        assert_eq!(coach.cue, PullUp);
    }
}
