//! War Thunder-style per-section aircraft damage model with cockpit Pilot
//! vitality, in-flight fire propagation, and physical unrecoverable-flight
//! active bailout evaluation (shared by live 3D play & headless AI arena).

use bevy::prelude::*;

use openthunder::keybinds::{DAMAGE_ENGINE, DAMAGE_LEFT_WING, DAMAGE_TAIL, REPAIR};

use crate::aircraft::{Aircraft, PlayerControlled};
use crate::flight::Bindings;

/// The damageable sections of an aircraft (5 structural airframe sections + Pilot).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AircraftPart {
    Fuselage,
    LeftWing,
    RightWing,
    Engine,
    Tail,
    Pilot,
}

impl AircraftPart {
    /// Keep this in sync with the enum variants above.
    pub const ALL: [AircraftPart; 6] = [
        AircraftPart::Fuselage,
        AircraftPart::LeftWing,
        AircraftPart::RightWing,
        AircraftPart::Engine,
        AircraftPart::Tail,
        AircraftPart::Pilot,
    ];

    /// The 5 airframe structural sections (excluding Pilot) for hull % averages.
    pub const AIRFRAME: [AircraftPart; 5] = [
        AircraftPart::Fuselage,
        AircraftPart::LeftWing,
        AircraftPart::RightWing,
        AircraftPart::Engine,
        AircraftPart::Tail,
    ];

    /// Index into [`DamageModel::parts`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// Inverse of [`AircraftPart::index`], for decoding network messages.
    pub fn from_index(index: usize) -> Option<Self> {
        AircraftPart::ALL.get(index).copied()
    }

    pub fn label(self) -> &'static str {
        match self {
            AircraftPart::Fuselage => "Fuselage",
            AircraftPart::LeftWing => "Left wing",
            AircraftPart::RightWing => "Right wing",
            AircraftPart::Engine => "Engine",
            AircraftPart::Tail => "Tail",
            AircraftPart::Pilot => "Pilot",
        }
    }
}

/// Cause of an aircraft being knocked out or abandoned in combat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BailoutReason {
    #[default]
    None,
    /// Direct cockpit hit killed the pilot — instant confirmed kill!
    PilotDead,
    /// Fuselage disintegrated in mid-air.
    AirframeDestroyed,
    /// Wing or tail torn off -> uncontrollable spin, pilot bailed out!
    StructuralLoss,
    /// Damaged aircraft diving past minimum pull-up margin -> pilot bailed out!
    UnrecoverableDive,
    /// Uncontrolled engine/fuel fire forced pilot to bail out!
    FireEscape,
    /// Engine dead and unable to sustain flight / glide safely -> pilot bailed out!
    DeadEngineGlide,
    /// Player manually hit [J] to bail out of a stricken aircraft.
    ManualBailout,
}

impl BailoutReason {
    pub fn label_zh(self) -> &'static str {
        match self {
            BailoutReason::None => "",
            BailoutReason::PilotDead => "飞行员阵亡",
            BailoutReason::AirframeDestroyed => "机体解体",
            BailoutReason::StructuralLoss => "断翼失控 · 已跳伞",
            BailoutReason::UnrecoverableDive => "无法拉起 · 紧急跳伞",
            BailoutReason::FireEscape => "座舱起火 · 弃机跳伞",
            BailoutReason::DeadEngineGlide => "引擎熄火失能 · 已跳伞",
            BailoutReason::ManualBailout => "主动跳伞逃生",
        }
    }

    pub fn label_ascii(self) -> &'static str {
        match self {
            BailoutReason::None => "",
            BailoutReason::PilotDead => "PILOT KNOCKED OUT",
            BailoutReason::AirframeDestroyed => "AIRFRAME DESTROYED",
            BailoutReason::StructuralLoss => "WING/TAIL LOST - BAILED OUT",
            BailoutReason::UnrecoverableDive => "UNRECOVERABLE - BAILED OUT",
            BailoutReason::FireEscape => "ON FIRE - BAILED OUT",
            BailoutReason::DeadEngineGlide => "DEAD ENGINE - BAILED OUT",
            BailoutReason::ManualBailout => "BAILED OUT",
        }
    }
}

/// Hit points for a single section.
#[derive(Clone, Copy, Debug)]
pub struct PartState {
    pub health: f32,
    pub max_health: f32,
}

impl PartState {
    fn new(max_health: f32) -> Self {
        Self {
            health: max_health,
            max_health,
        }
    }

    /// 0.0 = destroyed, 1.0 = pristine.
    pub fn integrity(&self) -> f32 {
        if self.max_health <= 0.0 {
            0.0
        } else {
            (self.health / self.max_health).clamp(0.0, 1.0)
        }
    }

    pub fn is_destroyed(&self) -> bool {
        self.health <= 0.0
    }
}

/// Per-section damage, fire, pilot vitality & active bailout state for one aircraft.
#[derive(Component, Clone, Debug)]
pub struct DamageModel {
    pub parts: [PartState; AircraftPart::ALL.len()],
    /// True once engine/fuel fire ignites from severe hits.
    pub on_fire: bool,
    /// Seconds the current in-flight fire has burned.
    pub fire_timer: f32,
    /// True once the pilot has actively bailed out with a parachute.
    pub bailed_out: bool,
    /// Exact cause of kill or bailout.
    pub bailout_reason: BailoutReason,
    /// Accumulated seconds in an unrecoverable flight regime (triggers bailout).
    pub unrecoverable_secs: f32,
    /// Incoming damage multiplier applied to cockpit Pilot hits (`<1.0` = armored cockpit).
    pub pilot_damage_mult: f32,
    pub invulnerable: bool,
    /// Stalinium frame perk: auto-extinguishes fires and intercepts one fatal structural hit.
    pub stalinium_guard: bool,
    pub stalinium_saved: bool,
    pub stalinium_flash: f32,
}

impl DamageModel {
    pub fn new(max_health: f32) -> Self {
        let mut parts = AircraftPart::ALL.map(|_| PartState::new(max_health));
        // Pilot vitality is distinct from airframe HP: vulnerable to accurate
        // cockpit bursts or heavy cannon snipes, without instakilling on 1 stray 7.7mm.
        let pilot_hp = (max_health * 0.26).clamp(18.0, 48.0);
        parts[AircraftPart::Pilot.index()] = PartState::new(pilot_hp);
        Self {
            parts,
            on_fire: false,
            fire_timer: 0.0,
            bailed_out: false,
            bailout_reason: BailoutReason::None,
            unrecoverable_secs: 0.0,
            pilot_damage_mult: 1.0,
            invulnerable: false,
            stalinium_guard: false,
            stalinium_saved: false,
            stalinium_flash: 0.0,
        }
    }

    pub fn part(&self, part: AircraftPart) -> &PartState {
        &self.parts[part.index()]
    }

    /// 0.0 = destroyed, 1.0 = pristine.
    pub fn integrity(&self, part: AircraftPart) -> f32 {
        self.part(part).integrity()
    }

    pub fn is_destroyed(&self, part: AircraftPart) -> bool {
        self.part(part).is_destroyed()
    }

    /// True when the pilot inside the cockpit has been killed!
    pub fn is_pilot_dead(&self) -> bool {
        self.is_destroyed(AircraftPart::Pilot)
    }

    /// True when the aircraft is permanently neutralized in combat:
    /// Pilot killed, Pilot bailed out, OR Fuselage disintegrated.
    /// Notice: merely damaging the engine or clipping a wing is NOT an instant win —
    /// the enemy stays alive until pilot-sniped, structurally destroyed, bails out
    /// when unrecoverable, or crashes into terrain!
    pub fn is_out_of_action(&self) -> bool {
        self.is_pilot_dead() || self.bailed_out || self.is_destroyed(AircraftPart::Fuselage)
    }

    /// Apply `amount` damage (in hit points) to a section, clamped at 0.
    pub fn apply_damage(&mut self, part: AircraftPart, amount: f32) {
        if self.invulnerable || (part == AircraftPart::Pilot && self.pilot_damage_mult == 0.) { return; }
        let scaled = if part == AircraftPart::Pilot {
            amount * self.pilot_damage_mult.clamp(0.25, 2.0)
        } else {
            amount
        };
        let state = &mut self.parts[part.index()];
        state.health = (state.health - scaled.max(0.0)).max(0.0);

        // Stalinium frame: intercept one catastrophic structural kill/wing/tail loss per sortie!
        if self.stalinium_guard
            && !self.stalinium_saved
            && matches!(
                part,
                AircraftPart::Fuselage
                    | AircraftPart::LeftWing
                    | AircraftPart::RightWing
                    | AircraftPart::Tail
            )
            && state.is_destroyed()
        {
            self.stalinium_saved = true;
            self.stalinium_flash = 3.0;
            self.invulnerable = true;
            for p in AircraftPart::AIRFRAME {
                let ps = &mut self.parts[p.index()];
                ps.health = ps.health.max(ps.max_health * 0.28);
            }
            self.on_fire = false;
            self.fire_timer = 0.0;
            self.unrecoverable_secs = 0.0;
            self.bailout_reason = BailoutReason::None;
            return;
        }

        if part == AircraftPart::Pilot && state.is_destroyed() && !self.bailed_out {
            self.bailout_reason = BailoutReason::PilotDead;
        } else if part == AircraftPart::Fuselage && state.is_destroyed() && !self.bailed_out {
            if self.bailout_reason == BailoutReason::None {
                self.bailout_reason = BailoutReason::AirframeDestroyed;
            }
        }
        // Severe engine or fuel-tank fuselage damage can ignite an in-flight fire!
        if (part == AircraftPart::Engine && self.integrity(AircraftPart::Engine) < 0.14)
            || (part == AircraftPart::Fuselage && self.integrity(AircraftPart::Fuselage) < 0.16)
        {
            self.on_fire = true;
        }
    }

    pub fn repair_all(&mut self) {
        for state in &mut self.parts {
            state.health = state.max_health;
        }
        self.on_fire = false;
        self.fire_timer = 0.0;
        self.bailed_out = false;
        self.bailout_reason = BailoutReason::None;
        self.unrecoverable_secs = 0.0;
    }

    /// Emergency field nano-repair: heal every section (including pilot) by `frac` of max HP and put out fire.
    pub fn repair_fraction(&mut self, frac: f32) {
        for state in &mut self.parts {
            state.health = (state.health + state.max_health * frac).min(state.max_health);
        }
        self.on_fire = false;
        self.fire_timer = 0.0;
        self.unrecoverable_secs = 0.0;
    }

    /// Average integrity across the 5 airframe structural sections.
    pub fn overall_integrity(&self) -> f32 {
        let sum: f32 = AircraftPart::AIRFRAME
            .iter()
            .map(|&p| self.integrity(p))
            .sum();
        sum / AircraftPart::AIRFRAME.len() as f32
    }

    /// Evaluate whether the aircraft is physically unable to pull up / sustain flight.
    /// Used both for AI active bailout and player emergency bailout HUD alerts.
    pub fn evaluate_unrecoverable(
        &self,
        transform: &Transform,
        aircraft: &Aircraft,
        terrain_y: f32,
    ) -> Option<BailoutReason> {
        let agl = (transform.translation.y - terrain_y).max(0.0);
        let wing_lost =
            self.is_destroyed(AircraftPart::LeftWing) || self.is_destroyed(AircraftPart::RightWing);
        let tail_lost = self.is_destroyed(AircraftPart::Tail);
        let eng_dead = self.is_destroyed(AircraftPart::Engine);
        let wing_hp = 0.5
            * (self.integrity(AircraftPart::LeftWing) + self.integrity(AircraftPart::RightWing));
        let tail_hp = self.integrity(AircraftPart::Tail);
        let sink_rate = (-aircraft.velocity.y).max(0.0);

        // Estimate physical pull-up acceleration remaining given wing/tail integrity & airspeed.
        let speed_auth = (aircraft.ias / 68.0).clamp(0.15, 1.0);
        let avail_pull_accel = (36.0 * wing_hp.min(tail_hp) * speed_auth * speed_auth).max(4.5);
        let min_pullup_alt = (sink_rate * sink_rate) / (2.0 * avail_pull_accel) + 55.0;

        // 1. Catastrophic wing or tail severed -> uncontrollable spin/tumble.
        if wing_lost || tail_lost {
            return Some(BailoutReason::StructuralLoss);
        }
        // 2. Critically crippled aircraft plunging past physical pull-up altitude -> must bail NOW!
        // Only triggers when flight controls / lift are genuinely too damaged to recover
        // (never bails out of a flyable fighter executing a deliberate dive!).
        let critically_crippled = wing_hp < 0.22 || tail_hp < 0.20 || (eng_dead && agl < 200.0);
        if critically_crippled && sink_rate > 28.0 && agl < min_pullup_alt.min(260.0) {
            return Some(BailoutReason::UnrecoverableDive);
        }
        // 3. Sustained out-of-control fire eating through a crippled airframe.
        if self.on_fire
            && self.fire_timer >= 5.0
            && (self.integrity(AircraftPart::Fuselage) < 0.18
                || (eng_dead && self.integrity(AircraftPart::Fuselage) < 0.35))
        {
            return Some(BailoutReason::FireEscape);
        }
        // 4. Dead engine with stalled / hopeless low-altitude glide energy.
        if eng_dead && (aircraft.ias < 54.0 || (agl < 260.0 && sink_rate > 6.0)) {
            return Some(BailoutReason::DeadEngineGlide);
        }
        None
    }

    /// Step fire burn damage & physical unrecoverable-flight active bailout!
    /// Returns `true` ONLY on the exact frame the pilot freshly bails out (to spawn
    /// the 3D parachute & HUD callout).
    pub fn step_survival_and_bailout(
        &mut self,
        transform: &Transform,
        aircraft: &Aircraft,
        terrain_y: f32,
        dt: f32,
        allow_auto_bailout: bool,
    ) -> bool {
        if self.invulnerable || dt <= 0.0 || self.is_out_of_action() {
            return false;
        }

        // In-flight fire burns engine & fuselage gradually; high-speed dives or cutting throttle can blow out fires.
        if self.on_fire {
            self.fire_timer += dt;
            self.parts[AircraftPart::Engine.index()].health =
                (self.parts[AircraftPart::Engine.index()].health - 4.2 * dt).max(0.0);
            self.parts[AircraftPart::Fuselage.index()].health =
                (self.parts[AircraftPart::Fuselage.index()].health - 3.6 * dt).max(0.0);
            if self.is_destroyed(AircraftPart::Fuselage) {
                if self.stalinium_guard && !self.stalinium_saved {
                    self.stalinium_saved = true;
                    self.stalinium_flash = 3.0;
                    self.invulnerable = true;
                    for p in AircraftPart::AIRFRAME {
                        let ps = &mut self.parts[p.index()];
                        ps.health = ps.health.max(ps.max_health * 0.28);
                    }
                    self.on_fire = false;
                    self.fire_timer = 0.0;
                    self.unrecoverable_secs = 0.0;
                    return false;
                }
                self.bailout_reason = BailoutReason::AirframeDestroyed;
                return false;
            }
            if self.stalinium_guard && self.fire_timer >= 1.5 {
                self.on_fire = false;
                self.fire_timer = 0.0;
            } else if (aircraft.ias > 128.0 || aircraft.throttle < 0.25)
                && self.integrity(AircraftPart::Fuselage) > 0.20
                && self.fire_timer > 2.8
            {
                self.on_fire = false;
                self.fire_timer = 0.0;
            }
        }

        let unrec = self.evaluate_unrecoverable(transform, aircraft, terrain_y);
        let agl = (transform.translation.y - terrain_y).max(0.0);
        let eng_dead = self.is_destroyed(AircraftPart::Engine);

        if let Some(reason) = unrec {
            self.unrecoverable_secs += dt;
            let reaction_needed = match reason {
                // Immediate emergency bailout when genuinely plunging past pull-up margin!
                BailoutReason::UnrecoverableDive => 0.65,
                BailoutReason::FireEscape => 0.55,
                // Wing/tail torn off: brief ~1.3s spin before pilot clears canopy (faster if low).
                BailoutReason::StructuralLoss => if agl < 220.0 { 0.35 } else { 1.30 },
                // Dead engine low energy / stalling: ~1.8s realization before hitting the silk.
                BailoutReason::DeadEngineGlide => 1.80,
                _ => 1.0,
            };
            if allow_auto_bailout && self.unrecoverable_secs >= reaction_needed {
                self.bailed_out = true;
                self.bailout_reason = reason;
                return true;
            }
        } else if eng_dead {
            // Engine dead at high altitude: enemy glides and fights briefly, but if unpowered
            // descent persists > 8.5s without thrust, pilot abandons the doomed airframe!
            self.unrecoverable_secs += dt * 0.45;
            if allow_auto_bailout && self.unrecoverable_secs >= 4.0 {
                self.bailed_out = true;
                self.bailout_reason = BailoutReason::DeadEngineGlide;
                return true;
            }
        } else {
            self.unrecoverable_secs = (self.unrecoverable_secs - dt * 1.5).max(0.0);
        }

        false
    }

    /// Manually trigger pilot bailout (e.g. player presses `J`).
    pub fn trigger_manual_bailout(&mut self) -> bool {
        if self.is_out_of_action() {
            return false;
        }
        self.bailed_out = true;
        self.bailout_reason = BailoutReason::ManualBailout;
        true
    }
}

pub struct DamagePlugin;

impl Plugin for DamagePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, debug_damage_input);
    }
}

/// Temporary "weapons": press 1/2/3 to chew up a section, 0 to repair.
fn debug_damage_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    bindings: Res<Bindings>,
    menu: Res<crate::menu::GameMenu>,
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    mut query: Query<&mut DamageModel, With<PlayerControlled>>,
) {
    if menu.open || run.as_deref().is_some_and(|r| r.active) {
        return;
    }
    let Ok(mut damage) = query.single_mut() else {
        return;
    };

    if bindings.just_pressed(&keys, &mouse, DAMAGE_LEFT_WING) {
        damage.apply_damage(AircraftPart::LeftWing, 35.0);
    }
    if bindings.just_pressed(&keys, &mouse, DAMAGE_ENGINE) {
        damage.apply_damage(AircraftPart::Engine, 35.0);
    }
    if bindings.just_pressed(&keys, &mouse, DAMAGE_TAIL) {
        damage.apply_damage(AircraftPart::Tail, 35.0);
    }
    if bindings.just_pressed(&keys, &mouse, REPAIR) {
        damage.repair_all();
    }
}
