//! Flight model, War Thunder-style Mouse-Aim Instructor, keyboard takeover,
//! and rigid-body integration.
//!
//! # Flight model (War Thunder Air RB aligned)
//!
//! * **Atmosphere**: ISA troposphere/stratosphere density, pressure & speed of sound.
//! * **Aerodynamics**: Cambered asymmetric airfoil (`cl0`, `cl_slope`, `cl_max`/`cl_min`,
//!   separate positive/negative critical AoA, smooth post-stall lift drop + post-stall
//!   drag rise), parasitic + induced + Mach drag, flap & gear drag, sideslip side-force.
//! * **Propulsion**: Supercharged piston engine with WT ram-air (`ram_air_factor`),
//!   WEP manifold-pressure critical altitude shift (`wep_manifold_ratio`), and
//!   Gagg-Farrar altitude power curve (`engine_friction`).
//! * **Controls**: Per-axis WT stiffening (`*EffectiveSpeed`, `*PowerLoss`) + Mach
//!   compressibility, control-surface actuator slew rate (`control_slew_rate`, WT `MaxDv`),
//!   weathervane stability, prop torque, and per-part damage degradation.
//!
//! # Mouse-Aim Instructor & Keyboard Takeover
//!
//! * World-space aim stored as canonical horizon-level spherical angles `(yaw, pitch)`
//!   (impossible to flip over the vertical poles on fast mouse swipes).
//! * Decision layer modeled directly on War Thunder's `Instructor.MouseAim` block
//!   (`localDirYawPitchRotYZMax0`, `autoBankLevelMult`, `rollAndPullUpWishDir*`,
//!   `allowedRollRateCoeff`, `rollTimeMult`, `dirXZFactorPitch0`) + stopping-envelope
//!   braking and exact weathervane stability inversion.
//! * **War Thunder keyboard ownership rule**:
//!   - Holding **Pitch (`W`/`S`) or Yaw (`Q`/`E`)** yields all three axes to the
//!     keyboard (Instructor stops fighting your bank angle mid-turn/mid-loop).
//!   - Holding **Roll (`A`/`D`) alone** yields roll only; the Instructor continues
//!     steering pitch & yaw to hold the nose on the mouse aim circle through 360° of roll.
//!   - Holding **`C` (Free Look)** freezes the aim target in world space while the
//!     Instructor keeps flying the plane toward it.

use std::f32::consts::PI;

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, Window};

use openthunder::keybinds::{
    FLAPS_DOWN, FLAPS_UP, GEAR, Keybinds, PITCH_DOWN, PITCH_DOWN_ALT, PITCH_UP, PITCH_UP_ALT,
    RESET, ROLL_LEFT, ROLL_RIGHT, THROTTLE_DOWN, THROTTLE_UP, TOGGLE_SNAP, WEP, YAW_LEFT,
    YAW_RIGHT,
};

use crate::aircraft::{
    Aircraft, AircraftSpec, Controls, FlapSetting, PlayerControlled, START_POSITION,
};
use crate::camera::{
    FreeLook, MAX_PITCH, ZoomState, angles_from_dir, dir_from_angles, wrap_angle,
};
use crate::damage::{AircraftPart, DamageModel};
use crate::menu::GameMenu;
use crate::world::Ground;

/// Extra zero-lift drag when the landing gear is fully extended.
const GEAR_DRAG: f32 = 0.020;
/// Height of the aircraft's belly above the ground with the gear retracted (m).
const BELLY_HEIGHT: f32 = 0.7;
/// Extra height the wheels hold the aircraft at when extended (m).
const WHEEL_HEIGHT: f32 = 1.1;
/// Descent rate (m/s) a landing can absorb before it starts damaging the plane.
const HARD_LANDING_SPEED: f32 = 3.5;
/// Radians of 3rd-person aim/camera orbit per pixel of mouse movement.
const AIM_SENSITIVITY: f32 = 0.0022;

/// Canonical key names -> Bevy key codes. The same names are validated by the
/// launcher against `openthunder::keybinds::SUPPORTED_KEYS`.
const KEY_TABLE: &[(&str, KeyCode)] = &[
    ("A", KeyCode::KeyA),
    ("B", KeyCode::KeyB),
    ("C", KeyCode::KeyC),
    ("D", KeyCode::KeyD),
    ("E", KeyCode::KeyE),
    ("F", KeyCode::KeyF),
    ("G", KeyCode::KeyG),
    ("H", KeyCode::KeyH),
    ("I", KeyCode::KeyI),
    ("J", KeyCode::KeyJ),
    ("K", KeyCode::KeyK),
    ("L", KeyCode::KeyL),
    ("M", KeyCode::KeyM),
    ("N", KeyCode::KeyN),
    ("O", KeyCode::KeyO),
    ("P", KeyCode::KeyP),
    ("Q", KeyCode::KeyQ),
    ("R", KeyCode::KeyR),
    ("S", KeyCode::KeyS),
    ("T", KeyCode::KeyT),
    ("U", KeyCode::KeyU),
    ("V", KeyCode::KeyV),
    ("W", KeyCode::KeyW),
    ("X", KeyCode::KeyX),
    ("Y", KeyCode::KeyY),
    ("Z", KeyCode::KeyZ),
    ("0", KeyCode::Digit0),
    ("1", KeyCode::Digit1),
    ("2", KeyCode::Digit2),
    ("3", KeyCode::Digit3),
    ("4", KeyCode::Digit4),
    ("5", KeyCode::Digit5),
    ("6", KeyCode::Digit6),
    ("7", KeyCode::Digit7),
    ("8", KeyCode::Digit8),
    ("9", KeyCode::Digit9),
    ("ArrowUp", KeyCode::ArrowUp),
    ("ArrowDown", KeyCode::ArrowDown),
    ("ArrowLeft", KeyCode::ArrowLeft),
    ("ArrowRight", KeyCode::ArrowRight),
    ("Space", KeyCode::Space),
    ("Enter", KeyCode::Enter),
    ("Tab", KeyCode::Tab),
    ("Escape", KeyCode::Escape),
    ("Backspace", KeyCode::Backspace),
    ("ShiftLeft", KeyCode::ShiftLeft),
    ("ShiftRight", KeyCode::ShiftRight),
    ("ControlLeft", KeyCode::ControlLeft),
    ("ControlRight", KeyCode::ControlRight),
    ("AltLeft", KeyCode::AltLeft),
    ("AltRight", KeyCode::AltRight),
];

/// Converts a canonical key name into a Bevy [`KeyCode`].
pub fn keycode_from_name(name: &str) -> Option<KeyCode> {
    KEY_TABLE
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, code)| *code)
}

/// A single bound input: a keyboard key or a mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Key(KeyCode),
    Mouse(MouseButton),
}

/// Converts a canonical binding name (`"A"`, `"ArrowUp"`, `"MouseRight"`, ...)
/// into a [`Binding`].
pub fn binding_from_name(name: &str) -> Option<Binding> {
    match name {
        "MouseLeft" => Some(Binding::Mouse(MouseButton::Left)),
        "MouseRight" => Some(Binding::Mouse(MouseButton::Right)),
        "MouseMiddle" => Some(Binding::Mouse(MouseButton::Middle)),
        other => keycode_from_name(other).map(Binding::Key),
    }
}

/// Keybinds resolved to [`Binding`]s, ready for the input systems.
#[derive(Resource)]
pub struct Bindings {
    codes: Vec<Option<Binding>>,
    names: Vec<String>,
    snap_area: f32,
}

impl Bindings {
    pub fn from_config(config: &Keybinds) -> Self {
        Self {
            codes: config
                .keys
                .iter()
                .map(|name| binding_from_name(name))
                .collect(),
            names: config.keys.clone(),
            snap_area: config.value(openthunder::keybinds::SNAP_AREA).to_radians(),
        }
    }

    pub fn snap_area(&self) -> f32 {
        self.snap_area
    }

    pub fn get(&self, index: usize) -> Option<Binding> {
        self.codes.get(index).copied().flatten()
    }

    pub fn pressed(
        &self,
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
        index: usize,
    ) -> bool {
        match self.get(index) {
            Some(Binding::Key(code)) => keys.pressed(code),
            Some(Binding::Mouse(button)) => mouse.pressed(button),
            None => false,
        }
    }

    pub fn just_pressed(
        &self,
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
        index: usize,
    ) -> bool {
        match self.get(index) {
            Some(Binding::Key(code)) => keys.just_pressed(code),
            Some(Binding::Mouse(button)) => mouse.just_pressed(button),
            None => false,
        }
    }

    pub fn name(&self, index: usize) -> &str {
        self.names.get(index).map(String::as_str).unwrap_or("?")
    }
}

/// Tracks the world-space mouse-aim direction and War Thunder Instructor state.
///
/// The canonical orientation is stored as spherical horizon-level angles
/// `(yaw, pitch)` — identical to a standard third-person 3D camera — so fast
/// mouse sweeps can never flip over the vertical poles or couple horizontal
/// movement into vertical drift. `target` is kept synchronised as the unit
/// world direction vector.
#[derive(Resource)]
pub struct MouseAim {
    pub engaged: bool,
    pub target: Vec3,
    /// World-space yaw around `+Y` (radians, wrapped to `[-PI, PI]`).
    pub yaw: f32,
    /// World-space pitch (radians, clamped to `[-MAX_PITCH, MAX_PITCH]`).
    pub pitch: f32,
    /// Optional aim snap assist (off by default to match War Thunder; toggled with `H`).
    pub snap: bool,
    /// WT mouse-stillness accumulator `0.0..=1.0`: grows while the mouse rests
    /// so the instructor smoothly widens the wing-levelling zone on target.
    pub still: f32,
    /// Snapshot of `target` from our own angle writes, used to detect external
    /// test mutations of `target` and keep `(yaw, pitch)` consistent.
    synced_target: Vec3,
}

impl Default for MouseAim {
    fn default() -> Self {
        Self {
            engaged: false,
            target: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            snap: false,
            still: 1.0,
            synced_target: Vec3::ZERO,
        }
    }
}

impl MouseAim {
    /// Engage mouse-aim pointing along `dir` (world space).
    pub fn engage_along(&mut self, dir: Vec3) {
        let (yaw, pitch) = angles_from_dir(dir);
        self.engaged = true;
        self.set_angles(yaw, pitch);
        self.still = 1.0;
    }

    /// Update spherical aim angles and keep `target` in sync.
    pub fn set_angles(&mut self, yaw: f32, pitch: f32) {
        self.yaw = wrap_angle(yaw);
        self.pitch = pitch.clamp(-MAX_PITCH, MAX_PITCH);
        self.target = dir_from_angles(self.yaw, self.pitch);
        self.synced_target = self.target;
    }

    /// Return the current world-space `(yaw, pitch)`. If a caller wrote `target`
    /// directly (e.g. unit tests), extract angles from `target` seamlessly.
    pub fn world_angles(&self) -> (f32, f32) {
        if self.target != Vec3::ZERO
            && (self.synced_target == Vec3::ZERO
                || self.target.normalize_or_zero().angle_between(self.synced_target) > 1e-4)
        {
            angles_from_dir(self.target)
        } else {
            (self.yaw, self.pitch)
        }
    }

    /// Synchronise `(yaw, pitch)` if `target` was mutated externally.
    fn sync_if_external(&mut self) {
        if self.target != Vec3::ZERO
            && (self.synced_target == Vec3::ZERO
                || self.target.normalize_or_zero().angle_between(self.synced_target) > 1e-4)
        {
            let (yaw, pitch) = angles_from_dir(self.target);
            self.set_angles(yaw, pitch);
        }
    }
}

/// System set for the flight simulation. Camera and HUD order after it so they
/// observe the aircraft's final transform for the current frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct FlightSet;

pub struct FlightPlugin;

impl Plugin for FlightPlugin {
    fn build(&self, app: &mut App) {
        let config = Keybinds::load_or_create();
        app.insert_resource(Bindings::from_config(&config))
            .init_resource::<MouseAim>()
            .add_systems(
                Update,
                (
                    read_player_input,
                    reset_aircraft,
                    flight_dynamics.after(read_player_input),
                )
                    .in_set(FlightSet),
            );
    }
}

/// ISA standard atmosphere `(air_density kg/m^3, static_pressure Pa, speed_of_sound m/s)`.
pub fn isa_atmosphere(altitude: f32) -> (f32, f32, f32) {
    let h = altitude.max(0.0);
    let temp = (288.15 - 0.0065 * h).max(216.65);
    let pressure = if h <= 11_000.0 {
        101_325.0 * (temp / 288.15).powf(5.2561)
    } else {
        22_632.0 * (-(h - 11_000.0) / 6_341.62).exp()
    };
    let density = pressure / (287.05 * temp);
    let speed_of_sound = (1.4 * 287.05 * temp).sqrt();
    (density, pressure, speed_of_sound)
}

/// Asymmetric cambered airfoil lift coefficient + post-stall drag delta `(cl, cd_stall)`,
/// matching War Thunder's `FlapsPolar0` (`Cl0`, `lineClCoeff`, `alphaCritHigh/Low`, `ClCritHigh/Low`).
fn aero_lift_and_stall_drag(alpha: f32, spec: &AircraftSpec) -> (f32, f32) {
    let pos_stall = spec.stall_aoa;
    let neg_stall = spec.stall_aoa_neg;
    if alpha >= -neg_stall && alpha <= pos_stall {
        let cl = (spec.cl0 + spec.cl_slope * alpha).clamp(spec.cl_min, spec.cl_max);
        (cl, 0.0)
    } else if alpha > pos_stall {
        let stall_cl = (spec.cl0 + spec.cl_slope * pos_stall).min(spec.cl_max);
        let after_cl = stall_cl * 0.58;
        let overshoot = ((alpha - pos_stall) / 0.25).clamp(0.0, 1.0);
        let smooth = overshoot * overshoot * (3.0 - 2.0 * overshoot);
        let cl = stall_cl + (after_cl - stall_cl) * smooth;
        let cd_stall = 0.35 * overshoot * overshoot;
        (cl, cd_stall)
    } else {
        let stall_cl = (spec.cl0 - spec.cl_slope * neg_stall).max(spec.cl_min);
        let after_cl = stall_cl * 0.65;
        let overshoot = ((-alpha - neg_stall) / 0.25).clamp(0.0, 1.0);
        let smooth = overshoot * overshoot * (3.0 - 2.0 * overshoot);
        let cl = stall_cl + (after_cl - stall_cl) * smooth;
        let cd_stall = 0.35 * overshoot * overshoot;
        (cl, cd_stall)
    }
}

/// Engine power fraction at `(altitude, tas, wep)`: supercharged piston model
/// with WT ram-air intake pressure boost (`ram_air_factor`), WEP manifold ratio
/// (`wep_manifold_ratio`), and Gagg-Farrar altitude power falloff above critical altitude.
fn engine_power_factor_at(altitude: f32, tas: f32, wep: bool, spec: &AircraftSpec) -> f32 {
    let (rho, pressure, _) = isa_atmosphere(altitude);
    let (rho_crit_mil, _, _) = isa_atmosphere(spec.critical_altitude);
    let q = 0.5 * rho * tas * tas;
    let rho_intake = rho * (1.0 + spec.ram_air_factor * q / pressure.max(1.0));
    let rho_crit = rho_crit_mil * if wep { spec.wep_manifold_ratio } else { 1.0 };
    if rho_intake >= rho_crit {
        1.0
    } else {
        let fric = spec.engine_friction.clamp(0.0, 0.5);
        (((rho_intake / rho_crit) - fric) / (1.0 - fric)).clamp(0.0, 1.0)
    }
}

/// Static (zero-ram, military power) engine power fraction at altitude.
#[cfg(test)]
fn engine_power_factor(altitude: f32, spec: &AircraftSpec) -> f32 {
    engine_power_factor_at(altitude, 0.0, false, spec)
}

/// Per-axis control authority (low-speed airflow build-up + WT high-speed IAS
/// power-law stiffening + transonic Mach compressibility).
#[derive(Clone, Copy, Debug)]
pub(crate) struct AxisAuthority {
    pitch: f32,
    yaw: f32,
    roll: f32,
}

fn axis_authority(
    ias: f32,
    mach: f32,
    ref_speed: f32,
    effective_speed: f32,
    power_loss: f32,
    mach_crit: f32,
    mach_max: f32,
) -> f32 {
    let low_speed = (ias / ref_speed.max(1.0)).clamp(0.0, 1.0);
    let ias_stiff = if ias > effective_speed && effective_speed > 1.0 {
        (effective_speed / ias).powf(power_loss).clamp(0.15, 1.0)
    } else {
        1.0
    };
    let mach_onset = (mach_crit - 0.12).max(0.45);
    let mach_stiff = if mach > mach_onset {
        let t = ((mach - mach_onset) / (mach_max - mach_onset).max(0.05)).clamp(0.0, 1.0);
        (1.0 - 0.85 * t * t).clamp(0.15, 1.0)
    } else {
        1.0
    };
    low_speed * ias_stiff.min(mach_stiff)
}

fn control_authorities(ias: f32, mach: f32, spec: &AircraftSpec) -> AxisAuthority {
    AxisAuthority {
        pitch: axis_authority(
            ias,
            mach,
            spec.control_ref_speed,
            spec.elevator_effective_speed,
            spec.elevator_power_loss,
            spec.mach_crit,
            spec.stiffening_mach,
        ),
        yaw: axis_authority(
            ias,
            mach,
            spec.control_ref_speed * 0.75,
            spec.rudder_effective_speed,
            spec.rudder_power_loss,
            spec.mach_crit,
            spec.stiffening_mach,
        ),
        roll: axis_authority(
            ias,
            mach,
            spec.control_ref_speed,
            spec.aileron_effective_speed,
            spec.aileron_power_loss,
            spec.mach_crit,
            spec.stiffening_mach,
        ),
    }
}

/// Roll control authority helper (also used by tests).
#[cfg(test)]
fn control_authority(ias: f32, mach: f32, spec: &AircraftSpec) -> f32 {
    control_authorities(ias, mach, spec).roll
}

/// Align `MouseAim` smoothly to the aircraft's current nose direction without
/// azimuth jumps when passing directly through the vertical ±90° poles.
fn sync_mouse_aim_to_nose(mouse_aim: &mut MouseAim, nose: Vec3) {
    let d = nose.normalize_or_zero();
    if d.length_squared() < 1e-6 {
        return;
    }
    let horiz = d.x.hypot(d.z);
    let (yaw, pitch) = if horiz > 0.02 {
        angles_from_dir(d)
    } else {
        (
            mouse_aim.yaw,
            if d.y >= 0.0 { MAX_PITCH } else { -MAX_PITCH },
        )
    };
    mouse_aim.engaged = true;
    mouse_aim.set_angles(yaw, pitch);
    mouse_aim.still = 0.0;
}

/// Reads keyboard + mouse, updates `MouseAim`, and runs the War Thunder
/// Mouse-Aim Instructor + keyboard takeover rules.
#[allow(clippy::too_many_arguments)]
fn read_player_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    bindings: Res<Bindings>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    mut mouse_aim: ResMut<MouseAim>,
    menu: Res<GameMenu>,
    spawn_state: Option<Res<crate::spawn_menu::SpawnState>>,
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    assist: Option<Res<crate::pilot_assist::PilotAssistState>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut free_look: ResMut<FreeLook>,
    zoom: Res<ZoomState>,
    mut query: Query<(&Transform, &mut Aircraft), With<PlayerControlled>>,
) {
    let Ok((transform, mut aircraft)) = query.single_mut() else {
        return;
    };
    if let Ok(window) = windows.single() {
        if !window.focused {
            aircraft.controls = Controls::default();
            return;
        }
    }
    let ui_blocked = menu.open
        || spawn_state.as_deref().is_some_and(|s| s.choosing)
        || run.as_deref().is_some_and(|r| r.is_ui_open());
    if ui_blocked {
        aircraft.controls = Controls::default();
        return;
    }
    // When AI Autopilot takes over (`Tab`), preserve the AI's commanded controls,
    // throttle, WEP and flaps directly without overwriting them with manual input.
    if assist.as_deref().is_some_and(|a| a.is_autopilot()) {
        return;
    }
    if aircraft.blackout >= 1.0 || aircraft.redout >= 1.0 {
        aircraft.controls = Controls::default();
        return;
    }

    let dt = time.delta_secs();
    let spec = aircraft.spec.clone();

    if bindings.just_pressed(&keys, &mouse, TOGGLE_SNAP) {
        mouse_aim.snap = !mouse_aim.snap;
        info!(
            "Aim snap assist {}",
            if mouse_aim.snap { "on" } else { "off" }
        );
    }

    mouse_aim.sync_if_external();
    let nose = transform.rotation * Vec3::NEG_Z;
    let prev_target = if mouse_aim.target != Vec3::ZERO {
        mouse_aim.target
    } else {
        nose
    };

    // --- Mouse input: standard 3rd-person world-space spherical orbit ---
    // Ignored while C (free-look) is held, on its press/release boundary frame, or
    // while the camera is still swinging back from a rear/side free-look angle, so
    // looking behind and releasing C never drags or corrupts the flight aim target.
    let mut mouse_moved = false;
    if !free_look.suppresses_mouse_aim() && mouse_motion.delta != Vec2::ZERO {
        if !mouse_aim.engaged {
            mouse_aim.engage_along(nose);
        }
        let sensitivity = AIM_SENSITIVITY * zoom.sensitivity_scale();
        let new_yaw = mouse_aim.yaw - mouse_motion.delta.x * sensitivity;
        let new_pitch = mouse_aim.pitch - mouse_motion.delta.y * sensitivity;
        mouse_aim.set_angles(new_yaw, new_pitch);
        mouse_moved = true;
    } else if mouse_aim.engaged && mouse_aim.target == Vec3::ZERO {
        mouse_aim.engage_along(nose);
    }

    // Update WT mouse-stillness accumulator: only build stillness when the mouse
    // is stationary AND the nose is already close to the aim target (AC8 WAR's
    // "never pre-level wings mid-approach" rule), so large turns hold full bank
    // until arrival and then level out cleanly.
    let aim_omega = if mouse_moved && dt > 1e-4 {
        prev_target.angle_between(mouse_aim.target) / dt
    } else {
        0.0
    };
    let aim_err = if mouse_aim.engaged && mouse_aim.target != Vec3::ZERO {
        nose.angle_between(mouse_aim.target)
    } else {
        0.0
    };
    if aim_err > 5.0_f32.to_radians() || aim_omega > 0.08 {
        mouse_aim.still = (mouse_aim.still - 4.0 * dt - 25.0 * aim_omega * dt).clamp(0.0, 1.0);
    } else {
        mouse_aim.still = (mouse_aim.still + 0.8 * dt).clamp(0.0, 1.0);
    }

    // --- Throttle ---
    let throttle_up = bindings.pressed(&keys, &mouse, THROTTLE_UP);
    let mut throttle = aircraft.throttle;
    if throttle_up {
        throttle += 0.7 * dt;
    }
    if bindings.pressed(&keys, &mouse, THROTTLE_DOWN) {
        throttle -= 0.7 * dt;
    }
    aircraft.throttle = throttle.clamp(0.0, 1.0);

    // --- Flaps ---
    if bindings.just_pressed(&keys, &mouse, FLAPS_DOWN) {
        aircraft.flaps = aircraft.flaps.more();
    }
    if bindings.just_pressed(&keys, &mouse, FLAPS_UP) {
        aircraft.flaps = aircraft.flaps.less();
    }

    // --- Landing gear ---
    if bindings.just_pressed(&keys, &mouse, GEAR) {
        aircraft.gear_down = !aircraft.gear_down;
    }

    // --- War Emergency Power ---
    let want_wep = spec.has_wep
        && aircraft.throttle >= 0.99
        && (throttle_up || bindings.pressed(&keys, &mouse, WEP));
    aircraft.wep = if aircraft.wep {
        want_wep && aircraft.wep_heat < 0.999
    } else {
        want_wep && aircraft.wep_heat < 0.5
    };

    // --- Keyboard pitch / roll / yaw (manual override) ---
    let mut keyboard_pitch: f32 = 0.0;
    let mut keyboard_roll: f32 = 0.0;
    let mut keyboard_yaw: f32 = 0.0;
    if bindings.pressed(&keys, &mouse, PITCH_UP) || bindings.pressed(&keys, &mouse, PITCH_UP_ALT) {
        keyboard_pitch += 1.0;
    }
    if bindings.pressed(&keys, &mouse, PITCH_DOWN)
        || bindings.pressed(&keys, &mouse, PITCH_DOWN_ALT)
    {
        keyboard_pitch -= 1.0;
    }
    if bindings.pressed(&keys, &mouse, ROLL_LEFT) {
        keyboard_roll -= 1.0;
    }
    if bindings.pressed(&keys, &mouse, ROLL_RIGHT) {
        keyboard_roll += 1.0;
    }
    if bindings.pressed(&keys, &mouse, YAW_LEFT) {
        keyboard_yaw -= 1.0;
    }
    if bindings.pressed(&keys, &mouse, YAW_RIGHT) {
        keyboard_yaw += 1.0;
    }

    let manual_pitch = keyboard_pitch.abs() > 0.01;
    let manual_roll = keyboard_roll.abs() > 0.01;
    let manual_yaw = keyboard_yaw.abs() > 0.01;

    // --- War Thunder >90° Free-Look Keyboard Recenter ---
    // When looking past 90° away from the nose/aim in Free Look (`C`) and pulling/
    // maneuvering with keyboard pitch/yaw (`W/S`, `ArrowUp/ArrowDown`, `Q/E`),
    // re-anchor `MouseAim` onto the aircraft's new nose so releasing `C` returns
    // the camera to the new heading instead of snapping back to the pre-maneuver
    // nose (and so the Instructor never yanks the aircraft back toward the old aim).
    if free_look.active && (manual_pitch || manual_yaw) {
        let look_dir = dir_from_angles(free_look.yaw, free_look.pitch);
        let past_90_from_nose = look_dir.dot(nose) < 0.0;
        let past_90_from_aim = mouse_aim.engaged
            && mouse_aim.target != Vec3::ZERO
            && look_dir.dot(mouse_aim.target.normalize_or_zero()) < 0.0;
        if past_90_from_nose || past_90_from_aim {
            free_look.recenter_to_nose = true;
        }
    }
    if free_look.recenter_to_nose
        && (manual_pitch || manual_yaw || (free_look.boundary_frame && !free_look.active))
    {
        sync_mouse_aim_to_nose(&mut mouse_aim, nose);
    }
    if !free_look.active && !free_look.returning {
        free_look.recenter_to_nose = false;
    }

    // --- Signed 1g aerodynamic auto-trim ---
    // Trims for the exact component of gravity along body-up (`body_up.y`):
    // +1g wings-level, 0g at 90 deg knife-edge (no unintended sideways pull!),
    // and -1g inverted (no diving into the earth!).
    let speed = aircraft.velocity.length();
    let (density, _, speed_of_sound) = isa_atmosphere(transform.translation.y);
    let q = 0.5 * density * speed * speed;
    if speed > 10.0 && q > 1.0 {
        let body_up = transform.rotation * Vec3::Y;
        let cl_needed = (spec.mass * 9.81 * body_up.y) / (q * spec.wing_area);
        let alpha_needed = ((cl_needed - spec.cl0) / spec.cl_slope)
            .clamp(-spec.stall_aoa_neg * 0.85, spec.stall_aoa * 0.85);
        let blend = (1.0 - (-8.0 * dt).exp()).clamp(0.0, 1.0);
        aircraft.trim_alpha += (alpha_needed - aircraft.trim_alpha) * blend;
    }

    // --- Current per-axis authority for the Instructor's plant inversion ---
    let effective_speed = if speed > 1.0 { speed } else { spec.cruise_speed };
    let ias = effective_speed * (density / 1.225).sqrt();
    let mach = effective_speed / speed_of_sound;
    let auth = control_authorities(ias, mach, &spec);

    // --- War Thunder Mouse-Aim Instructor ---
    // Note: Instructor stays active during C free-look (flying toward the frozen
    // world-space aim target) just like War Thunder!
    let (aim_pitch, aim_roll, aim_yaw) = if mouse_aim.engaged && mouse_aim.target != Vec3::ZERO {
        wt_instructor_controls(
            transform.rotation,
            aircraft.angular_velocity,
            aircraft.alpha,
            aircraft.beta,
            aircraft.trim_alpha,
            mouse_aim.target,
            mouse_aim.still,
            manual_roll && !manual_pitch && !manual_yaw,
            mouse_aim.snap,
            bindings.snap_area(),
            &spec,
            auth,
        )
    } else {
        (0.0, 0.0, 0.0)
    };

    // --- War Thunder Keyboard Ownership Rule ---
    // * Pitch (W/S) or Yaw (Q/E) held -> keyboard owns ALL THREE axes (holds your
    //   bank angle cleanly during turns/loops without the Instructor rolling back).
    // * Roll (A/D) alone held -> keyboard owns ROLL ONLY; Instructor continues
    //   steering pitch & yaw to pin the nose onto the mouse aim circle through 360 deg.
    // * No flight keys held -> Instructor owns all three axes.
    let (pitch, roll, yaw) = if manual_pitch || manual_yaw {
        (keyboard_pitch, keyboard_roll, keyboard_yaw)
    } else if manual_roll {
        (aim_pitch, keyboard_roll, aim_yaw)
    } else {
        (aim_pitch, aim_roll, aim_yaw)
    };

    // --- War Thunder Instructor AoA & G-load protection + prop torque trim ---
    aircraft.controls = finalize_instructor_controls(pitch, roll, yaw, &aircraft, &spec, auth, 0.95);
}

/// Apply War Thunder Instructor envelope protection (AoA & G-load feathering)
/// plus automatic propeller-torque counter-roll trim. Shared by player & AI pilots.
///
/// `max_aoa_frac` defaults to `0.95` (full instantaneous pull); Boyd E-M
/// sustained-turn AI maneuvers pass a lower fraction (`0.55..0.80`) to avoid
/// bleeding all airspeed into high-AoA induced drag.
pub(crate) fn finalize_instructor_controls(
    mut pitch: f32,
    mut roll: f32,
    yaw: f32,
    aircraft: &Aircraft,
    spec: &AircraftSpec,
    auth: AxisAuthority,
    max_aoa_frac: f32,
) -> Controls {
    // Full elevator authority right up to ~80% of target AoA cap, then smooth
    // feathering to zero at `max_aoa_frac * stall_aoa`.
    let aoa_cap_frac = max_aoa_frac.clamp(0.45, 0.95);
    if pitch > 0.0 {
        let aoa_limit = spec.stall_aoa * aoa_cap_frac;
        let aoa_onset = aoa_limit * 0.80;
        let stall_margin =
            ((aoa_limit - aircraft.alpha) / (aoa_limit - aoa_onset).max(0.02)).clamp(0.0, 1.0);
        let g_onset = spec.g_limit * 0.85;
        let g_limit = spec.g_limit * 0.94;
        let g_margin =
            ((g_limit - aircraft.g_load) / (g_limit - g_onset).max(0.5)).clamp(0.0, 1.0);
        pitch *= if aircraft.kit.unlocked { g_margin } else { stall_margin.min(g_margin) };
    } else if pitch < 0.0 {
        let neg_onset = spec.stall_aoa_neg * 0.78;
        let neg_limit = spec.stall_aoa_neg * 0.95;
        let stall_margin =
            ((neg_limit + aircraft.alpha) / (neg_limit - neg_onset).max(0.02)).clamp(0.0, 1.0);
        let neg_g_limit = -spec.g_limit * 0.45;
        let neg_g_onset = neg_g_limit * 0.82;
        let g_margin =
            ((aircraft.g_load - neg_g_limit) / (neg_g_onset - neg_g_limit).max(0.5)).clamp(0.0, 1.0);
        pitch *= if aircraft.kit.unlocked { g_margin } else { stall_margin.min(g_margin) };
    }

    let torque = prop_torque(
        spec.prop_torque,
        aircraft.throttle,
        aircraft.wep,
        spec.wep_multiplier,
        aircraft.ias,
    );
    let roll_denom = (spec.roll_rate * auth.roll).max(0.25);
    roll += torque / roll_denom;

    Controls {
        pitch: pitch.clamp(-1.0, 1.0),
        roll: roll.clamp(-1.0, 1.0),
        yaw: yaw.clamp(-1.0, 1.0),
    }
}

/// Update signed 1g aerodynamic auto-trim and fly any aircraft toward a desired
/// world direction using the exact same War Thunder Instructor as the player,
/// with an optional Boyd E-M AoA cap (`max_aoa_frac`, `0.95` = max pull).
pub(crate) fn instructor_fly_toward(
    transform: &Transform,
    aircraft: &mut Aircraft,
    desired_dir: Vec3,
    roll_override: Option<f32>,
    max_aoa_frac: f32,
    dt: f32,
) -> Controls {
    let speed = aircraft.velocity.length();
    let (density, _, speed_of_sound) = isa_atmosphere(transform.translation.y);
    let q = 0.5 * density * speed * speed;
    if speed > 10.0 && q > 1.0 {
        let body_up = transform.rotation * Vec3::Y;
        let cl_needed = (aircraft.spec.mass * 9.81 * body_up.y) / (q * aircraft.spec.wing_area);
        let alpha_needed = ((cl_needed - aircraft.spec.cl0) / aircraft.spec.cl_slope).clamp(
            -aircraft.spec.stall_aoa_neg * 0.85,
            aircraft.spec.stall_aoa * 0.85,
        );
        let blend = (1.0 - (-8.0 * dt).exp()).clamp(0.0, 1.0);
        aircraft.trim_alpha += (alpha_needed - aircraft.trim_alpha) * blend;
    }

    let spec = &aircraft.spec;
    let effective_speed = if speed > 1.0 { speed } else { spec.cruise_speed };
    let ias = effective_speed * (density / 1.225).sqrt();
    let mach = effective_speed / speed_of_sound;
    let auth = control_authorities(ias, mach, spec);

    let (aim_pitch, aim_roll, aim_yaw) = wt_instructor_controls(
        transform.rotation,
        aircraft.angular_velocity,
        aircraft.alpha,
        aircraft.beta,
        aircraft.trim_alpha,
        desired_dir,
        0.0,
        roll_override.is_some(),
        false,
        0.5,
        spec,
        auth,
    );
    let roll = roll_override.unwrap_or(aim_roll);
    finalize_instructor_controls(aim_pitch, roll, aim_yaw, aircraft, spec, auth, max_aoa_frac)
}

/// Propeller torque-roll rate (rad/s): strongest at high power and low speed.
fn prop_torque(coefficient: f32, throttle: f32, wep: bool, wep_multiplier: f32, ias: f32) -> f32 {
    let wep_factor = if wep { wep_multiplier } else { 1.0 };
    coefficient * throttle * wep_factor * (1.0 - (ias / 150.0).clamp(0.0, 1.0))
}

/// Current bank angle in radians; positive means rolled right (right wing down).
#[cfg(test)]
fn current_bank(rotation: Quat) -> f32 {
    let right = rotation * Vec3::X;
    let up = rotation * Vec3::Y;
    (-right.dot(Vec3::Y)).atan2(up.dot(Vec3::Y))
}

/// Critically damped stopping-envelope rate for a single axis.
/// Accelerates at full authority when far away and brakes smoothly to zero
/// error without overshoot or slow trailing tails.
fn stopping_rate(error: f32, max_rate: f32, accel: f32, lag: f32, capture_time: f32) -> f32 {
    let dist = error.abs();
    if dist < 1e-5 || max_rate <= 1e-4 {
        return 0.0;
    }
    let delay_v = accel * lag;
    let stoppable = ((delay_v * delay_v + 2.0 * accel * dist).sqrt() - delay_v).max(0.0);
    let linear = dist / capture_time.max(0.05);
    error.signum() * max_rate.min(stoppable).min(linear)
}

/// War Thunder Mouse-Aim Instructor (`p40e_fm.blk` `Instructor.MouseAim` +
/// Patent US8770979B2 + AC8 WAR stopping-envelope & path-lock synthesis).
///
/// Returns `(pitch, roll, yaw)` normalized controls in `[-1, 1]`:
/// `+pitch` = nose up, `+roll` = right wing down, `+yaw` = nose right.
#[allow(clippy::too_many_arguments)]
fn wt_instructor_controls(
    rotation: Quat,
    angular_velocity: Vec3,
    alpha: f32,
    beta: f32,
    trim_alpha: f32,
    desired_dir: Vec3,
    still: f32,
    roll_manual_hold: bool,
    snap: bool,
    snap_area: f32,
    spec: &AircraftSpec,
    auth: AxisAuthority,
) -> (f32, f32, f32) {
    let desired = desired_dir.normalize_or_zero();
    if desired.length_squared() < 0.5 {
        return (0.0, 0.0, 0.0);
    }

    // Body basis in world space (Bevy: -Z forward, +X right, +Y canopy-up).
    let fwd = rotation * Vec3::NEG_Z;
    let right = rotation * Vec3::X;
    let up = rotation * Vec3::Y;

    // Target direction & world-up expressed in body coordinates.
    let g_f = desired.dot(fwd);
    let g_r = desired.dot(right);
    let g_u = desired.dot(up);
    let w_f = fwd.y;
    let w_r = right.y;
    let w_u = up.y;

    // Signed body rates in control-axis convention (+pitch up, +yaw right, +roll right).
    let w_pitch = angular_velocity.x;
    let w_yaw = -angular_velocity.y;
    let w_roll = -angular_velocity.z;

    let eff_pitch = (spec.pitch_rate * auth.pitch).max(0.15);
    let eff_yaw = (spec.yaw_rate * auth.yaw).max(0.08);
    let eff_roll = (spec.roll_rate * auth.roll).max(0.20);
    let resp = spec.responsiveness.max(2.0);
    let lag = (1.0 / resp) * 0.55 + (0.5 / spec.control_slew_rate.max(2.0));

    // --- 1. War Thunder Roll Decision Layer (constants from `p40e_fm.blk`) ---
    // 25-deg carrot clamp for smooth roll geometry at large off-nose angles.
    let cos25 = 25.0_f32.to_radians().cos();
    let sin25 = 25.0_f32.to_radians().sin();
    let rho_true = g_r.hypot(g_u);
    let rear_antipode = g_f < 0.0 && rho_true < 0.06;
    let (d_r, d_u) = if rear_antipode {
        // Near dead 180° behind: hold current lift plane instead of letting tiny
        // 1° wobble flip the roll command left/right/inverted across the antipode.
        (0.0, sin25)
    } else if g_f < cos25 {
        if rho_true > 1e-6 {
            (sin25 * g_r / rho_true, sin25 * g_u / rho_true)
        } else {
            (0.0, sin25)
        }
    } else {
        (g_r, g_u)
    };
    let rho = d_r.hypot(d_u);

    let (mut tr, mut tu) = if rho > 1e-5 {
        (d_r / rho, d_u / rho)
    } else {
        (0.0, 1.0)
    };
    let w_lat = w_r.hypot(w_u);
    let (ur, uu) = if w_lat > 0.08 {
        (w_r / w_lat, w_u / w_lat)
    } else {
        (0.0, 1.0)
    };

    // Belly-side target: gentle push when close (<~17 deg in front cone), roll-over-and-pull
    // when far or behind (WT `rollAndPullUpWishDirYMin = -0.7`, `rollandPullUpWishDirMin = 0.3`).
    // In the rear hemisphere (`g_f < -0.15`, off the dead-180° antipode), always roll-and-pull
    // rather than trying to push negative-G through a >100° turn.
    let chord = Vec3::new(g_f - 1.0, g_r, g_u).normalize_or_zero();
    let chord_dot_w = chord.x * w_f + chord.y * w_r + chord.z * w_u;
    let far_off_nose = g_f < 0.0 || rho_true > 0.30;
    let roll_pull = !roll_manual_hold
        && g_u < 0.0
        && !rear_antipode
        && (g_f < -0.15 || (far_off_nose && chord_dot_w > -0.70));
    let push_mode = !roll_manual_hold && !roll_pull && g_u < -0.04 && !far_off_nose;
    if push_mode {
        tr = -tr;
        tu = -tu;
    }

    // Smooth WT lambda blend between sky-level (ur, uu) and turn lift plane (tr, tu).
    // `localDirYawPitchRotYZMax0 = 0.125`, `autoBankLevelMult = 0.30`.
    let lam_dead = 1.8_f32.to_radians().sin();
    let lam = if roll_pull || g_f < 0.0 {
        1.0
    } else {
        ((rho - lam_dead) / (0.125 + 0.30 * still)).clamp(0.0, 1.0)
    };
    let vr = ur + lam * (tr - ur);
    let vu = uu + lam * (tu - uu);
    let mut roll_err = vr.atan2(vu); // + = roll right
    // Commit to the current roll direction across the ±180° inverted-roll seam so
    // tiny lateral noise cannot reverse an in-progress split-S or rear-hemisphere roll.
    if roll_err.abs() > 165.0_f32.to_radians()
        && w_roll.abs() > 0.25
        && roll_err.signum() != w_roll.signum()
    {
        roll_err = w_roll.signum() * roll_err.abs();
    }

    // WT roll rate schedule (`allowedRollRateCoeff = 0.17, 0.3, 0.4, 1.5`, `rollTimeMult = 0.44`).
    let roll_coeff = if rho <= 0.17 {
        0.35
    } else if rho >= 0.40 {
        1.50
    } else {
        0.35 + (1.50 - 0.35) * (rho - 0.17) / (0.40 - 0.17)
    };
    let pmax_deg = eff_roll.to_degrees().max(25.0);
    let t_roll = if lam < 0.05 && !roll_pull {
        // Gentle, smooth wings-level recovery when settled on target.
        0.36
    } else {
        (0.44 * 90.0 / (pmax_deg * roll_coeff)).max(0.07)
    };
    let a_roll = eff_roll * resp * 0.85;
    let w_roll_stop = stopping_rate(roll_err, eff_roll, a_roll, lag, t_roll);
    let w_roll_des = if lam < 0.05 && !roll_pull {
        w_roll_stop.clamp(-1.6, 1.6)
    } else {
        w_roll_stop
    };
    let mut roll = ((w_roll_des + (w_roll_des - w_roll) * 0.55) / eff_roll).clamp(-1.0, 1.0);

    // --- 2. Pitch & Yaw Tracking with Roll-Lead, WT Pull-Gating & Path Lock ---
    // Pre-rotate the body target by `roll_lead * w_roll` so pitch/yaw anticipate
    // where the wings will be when the elevator/rudder deflection takes effect.
    let roll_lead = (0.14 * w_roll).clamp(-0.35, 0.35);
    let (sa, ca) = roll_lead.sin_cos();
    let ly = g_r * ca - g_u * sa;
    let lz = g_r * sa + g_u * ca;

    let theta = g_f.clamp(-1.0, 1.0).acos();
    let wf = ((g_f - 0.3) / 0.4).clamp(0.0, 1.0);
    let fx = g_f.max(0.02);
    let front_pitch = wf * lz.atan2(fx) + (1.0 - wf) * lz.clamp(-1.0, 1.0).asin();
    let front_yaw = wf * ly.atan2(fx) + (1.0 - wf) * ly.clamp(-1.0, 1.0).asin();
    let (mut pitch_err, yaw_err) = if g_f >= 0.0 {
        (front_pitch, front_yaw)
    } else {
        // Rear hemisphere (>90° off-nose): `asin(lz)` folds back toward 0° near 180°
        // behind. Project the true great-circle angle `theta` onto the body turn plane
        // so rear targets pull decisive positive G all the way through 180°.
        let lat_l = ly.hypot(lz);
        let (rear_pitch, rear_yaw) = if lat_l > 0.06 {
            (theta * (lz / lat_l), theta * (ly / lat_l))
        } else {
            (theta, 0.0)
        };
        let rear_blend = (-g_f / 0.25).clamp(0.0, 1.0);
        (
            front_pitch + (rear_pitch - front_pitch) * rear_blend,
            front_yaw + (rear_yaw - front_yaw) * rear_blend,
        )
    };

    // WT pull-gating (`dirXZFactorPitch0`) applied to the DESIRED PITCH RATE
    // (not just raw error, which still saturated pitch at 100% during 90 deg
    // turns at 40 deg bank!). Wait for the wings to roll into the turn plane
    // (`cos(roll_err)^3`) before pulling full elevator on large turns; below
    // ~7 deg off-nose (`rho <= 0.12`), gate is 1.0 for razor-sharp direct aiming.
    let mut pitch_rate_gate = 1.0_f32;
    if !roll_manual_hold {
        if roll_pull {
            pitch_err = pitch_err.max(0.0);
        } else if push_mode {
            pitch_err = pitch_err.min(0.0);
        } else if rho_true > 0.15 {
            pitch_err = pitch_err.max(-0.08);
        }

        let large_turn_blend = ((rho - 0.12) / 0.18).clamp(0.0, 1.0);
        let align = roll_err.cos().max(0.0);
        let aligned_gate = (align * align * align).max(0.04);
        pitch_rate_gate = if roll_pull {
            (align * align).max(0.02)
        } else {
            1.0 + (aligned_gate - 1.0) * large_turn_blend
        };
    }

    // Desired stopping-envelope rates for pitch and yaw.
    let a_pitch = eff_pitch * resp * 0.85;
    let a_yaw = eff_yaw * resp * 0.85;
    let mut w_pitch_des = stopping_rate(pitch_err, eff_pitch, a_pitch, lag, 0.15) * pitch_rate_gate;
    let mut w_yaw_des = stopping_rate(yaw_err, eff_yaw, a_yaw, lag, 0.18);

    // Path Lock (AC8 WAR insight): when both pitch and yaw have meaningful errors
    // in fine/medium aiming (< 20 deg), coordinate the faster axis to match the
    // slower axis's closing ratio so the nose travels straight to the circle
    // instead of tracing an L-shape.
    if theta < 20.0_f32.to_radians() && pitch_err.abs() > 0.005 && yaw_err.abs() > 0.005 {
        let ratio_p = w_pitch_des.abs() / pitch_err.abs();
        let ratio_y = w_yaw_des.abs() / yaw_err.abs();
        if ratio_p > ratio_y * 1.15 && ratio_y > 0.4 {
            w_pitch_des = pitch_err.signum() * (pitch_err.abs() * ratio_y).min(w_pitch_des.abs());
        } else if ratio_y > ratio_p * 1.15 && ratio_p > 0.4 {
            w_yaw_des = yaw_err.signum() * (yaw_err.abs() * ratio_p).min(w_yaw_des.abs());
        }
    }

    // Exact inversion of `flight_dynamics`'s rate & weathervane stability terms:
    // eliminates steady-state tracking droop during high-AoA turns and climbs
    // while remaining strictly inside real physical [-1, 1] control limits.
    let pitch_cmd_rate = w_pitch_des + (w_pitch_des - w_pitch) * 0.45;
    let pitch_stab_cancel = (spec.pitch_stability * (alpha - trim_alpha)) / spec.pitch_rate.max(0.2);
    let mut pitch = (pitch_cmd_rate / eff_pitch + pitch_stab_cancel).clamp(-1.0, 1.0);

    let yaw_cmd_rate = w_yaw_des + (w_yaw_des - w_yaw) * 0.45;
    let yaw_stab_cancel = (spec.yaw_stability * beta) / spec.yaw_rate.max(0.1);
    let mut yaw = (yaw_cmd_rate / eff_yaw - yaw_stab_cancel).clamp(-1.0, 1.0);

    // Optional OpenThunder aim snap assist (off by default).
    if snap {
        let full = snap_area.max(0.05);
        let start = full * 0.4;
        let t = ((theta - start) / (full - start)).clamp(0.0, 1.0);
        if t > 0.0 {
            let full_roll = if roll_err >= 0.0 { 1.0 } else { -1.0 };
            let full_pitch = if pitch_err >= 0.0 { 1.0 } else { -1.0 };
            let full_yaw = if yaw_err >= 0.0 { 1.0 } else { -1.0 };
            roll += (full_roll - roll) * t;
            pitch += (full_pitch - pitch) * t;
            yaw += (full_yaw - yaw) * t;
        }
    }

    (
        pitch.clamp(-1.0, 1.0),
        roll.clamp(-1.0, 1.0),
        yaw.clamp(-1.0, 1.0),
    )
}

/// Convenience wrapper for tests calling the instructor with default P-40E dynamics.
#[cfg(test)]
fn aim_controls(
    rotation: Quat,
    angular_velocity: Vec3,
    _angular_acceleration: Vec3,
    desired_dir: Vec3,
    snap: bool,
    snap_area: f32,
) -> (f32, f32, f32) {
    let spec = AircraftSpec::from_config(
        &openthunder::plane_config::default_planes()
            .into_iter()
            .find(|c| c.name == "P-40E Warhawk")
            .unwrap(),
    );
    let auth = AxisAuthority {
        pitch: 1.0,
        yaw: 1.0,
        roll: 1.0,
    };
    wt_instructor_controls(
        rotation,
        angular_velocity,
        0.0,
        0.0,
        0.0,
        desired_dir,
        0.0,
        false,
        snap,
        snap_area,
        &spec,
        auth,
    )
}

/// Reset the aircraft's systems (controls, WEP, pilot, ammo) and repair it.
pub(crate) fn reset_systems(aircraft: &mut Aircraft, damage: &mut DamageModel) {
    aircraft.angular_velocity = Vec3::ZERO;
    aircraft.angular_acceleration = Vec3::ZERO;
    aircraft.controls = Controls::default();
    aircraft.surface_controls = Controls::default();
    aircraft.trigger = false;
    aircraft.wep = false;
    aircraft.wep_heat = 0.0;
    aircraft.flaps = FlapSetting::Up;
    aircraft.flap_position = 0.0;
    aircraft.trim_alpha = aircraft.spec.trim_alpha;
    aircraft.blackout = 0.0;
    aircraft.redout = 0.0;
    aircraft.stamina = 1.0;
    aircraft.ammo = aircraft.spec.guns.iter().map(|gun| gun.ammo).collect();
    aircraft.fire_timer = vec![0.0; aircraft.spec.guns.len()];
    aircraft.gun_heat = 0.0;
    aircraft.gun_overheated = false;
    damage.repair_all();
}

/// Put the aircraft back in the air at the start position, fully repaired.
pub(crate) fn respawn(
    transform: &mut Transform,
    aircraft: &mut Aircraft,
    damage: &mut DamageModel,
) {
    reset_systems(aircraft, damage);
    *transform = Transform::from_translation(START_POSITION);
    aircraft.velocity = Vec3::NEG_Z * aircraft.spec.cruise_speed;
    aircraft.throttle = 0.8;
    aircraft.gear_down = false;
    aircraft.gear_position = 0.0;
    aircraft.on_ground = false;
}

/// Place the aircraft on the runway, stationary and gear down, ready to take off.
pub(crate) fn respawn_on_runway(
    transform: &mut Transform,
    aircraft: &mut Aircraft,
    damage: &mut DamageModel,
    ground: f32,
) {
    reset_systems(aircraft, damage);
    let rest = ground + BELLY_HEIGHT + WHEEL_HEIGHT;
    *transform = Transform::from_translation(Vec3::new(0.0, rest, 0.0));
    aircraft.velocity = Vec3::ZERO;
    aircraft.throttle = 0.0;
    aircraft.gear_down = true;
    aircraft.gear_position = 1.0;
    aircraft.on_ground = true;
}

/// Put the aircraft back in the air at the start position and re-centre mouse aim.
fn reset_aircraft(
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    bindings: Res<Bindings>,
    menu: Res<GameMenu>,
    mut mouse_aim: ResMut<MouseAim>,
    mut free_look: ResMut<FreeLook>,
    mut query: Query<(&mut Transform, &mut Aircraft, &mut DamageModel), With<PlayerControlled>>,
) {
    if menu.open || run.is_some_and(|r| r.active) || !bindings.just_pressed(&keys, &mouse, RESET) {
        return;
    }
    let Ok((mut transform, mut aircraft, mut damage)) = query.single_mut() else {
        return;
    };
    respawn(&mut transform, &mut aircraft, &mut damage);
    mouse_aim.engage_along(Vec3::NEG_Z);
    *free_look = FreeLook::default();
}

/// Advance a single control surface position toward `target` at `slew_rate` (1/s).
fn slew_surface(current: f32, target: f32, slew_rate: f32, dt: f32) -> f32 {
    let step = slew_rate.max(0.5) * dt;
    current + (target - current).clamp(-step, step)
}

/// Integrates one aircraft's full 6-DoF rigid-body aerodynamics, propulsion,
/// control actuators, structural limits, and ground interaction for a single
/// timestep `dt` (zero heap allocations — shared by live game and headless AI
/// self-play training arena).
pub(crate) fn step_aircraft_physics(
    transform: &mut Transform,
    aircraft: &mut Aircraft,
    damage: &mut DamageModel,
    terrain: f32,
    dt: f32,
) {
    let spec = &aircraft.spec;
    let rotation = transform.rotation;
    let forward = Aircraft::forward(rotation);
    let up = rotation * Vec3::Y;
    let right = rotation * Vec3::X;

    // --- Landing gear ---
    let gear_target = if aircraft.gear_down { 1.0 } else { 0.0 };
    let gear_step = 0.5 * dt;
    aircraft.gear_position += (gear_target - aircraft.gear_position).clamp(-gear_step, gear_step);
    let gear = aircraft.gear_position;

    let velocity = aircraft.velocity;
    let speed = velocity.length();

    // --- Damage effects ---
    let raw_engine_health = damage.integrity(AircraftPart::Engine);
    let destroyed = damage.is_destroyed(AircraftPart::Fuselage);
    let pilot_out = damage.is_out_of_action();
    if pilot_out {
        aircraft.controls = Controls::default();
        aircraft.throttle = 0.0;
        aircraft.wep = false;
        aircraft.trigger = false;
    }
    let raw_wing_health = 0.5
        * (damage.integrity(AircraftPart::LeftWing) + damage.integrity(AircraftPart::RightWing));
    let raw_tail_health = damage.integrity(AircraftPart::Tail);
    // Memory alloy halves aerodynamic degradation from battle damage.
    let alloy_mit = |h: f32| if aircraft.kit.alloy { 0.5 + 0.5 * h } else { h };
    let engine_health = alloy_mit(raw_engine_health);
    let wing_health = alloy_mit(raw_wing_health);
    let tail_health = alloy_mit(raw_tail_health);

    // --- ISA Atmosphere ---
    let altitude = transform.translation.y.max(0.0);
    let (air_density, _, speed_of_sound) = isa_atmosphere(altitude);
    let mach = speed / speed_of_sound;
    let ias = speed * (air_density / 1.225).sqrt();
    aircraft.ias = ias;

    // --- Airflow angles (in the body frame) ---
    let body_velocity = rotation.inverse() * velocity;
    let (alpha, beta) = if speed > 1.0 {
        (
            (-body_velocity.y).atan2(-body_velocity.z),
            body_velocity.x.atan2(-body_velocity.z),
        )
    } else {
        (0.0, 0.0)
    };
    aircraft.alpha = alpha;
    aircraft.beta = beta;
    aircraft.airspeed = speed;

    // --- Flaps ---
    let over_flap_limit = match aircraft.flaps {
        FlapSetting::Up => false,
        FlapSetting::Combat => ias > spec.flap_speed_limits[0],
        FlapSetting::Takeoff => ias > spec.flap_speed_limits[1],
        FlapSetting::Landing => ias > spec.flap_speed_limits[2],
    };
    let target_flap = if over_flap_limit {
        0.0
    } else {
        aircraft.flaps.factor()
    };
    let flap_step = 2.5 * dt;
    aircraft.flap_position += (target_flap - aircraft.flap_position).clamp(-flap_step, flap_step);
    let flap = aircraft.flap_position;

    // --- Aerodynamic coefficients (WT polar) ---
    let aspect_ratio = spec.wing_span * spec.wing_span / spec.wing_area;
    let (base_cl, stall_drag) = aero_lift_and_stall_drag(alpha, spec);
    let cl = base_cl + spec.cl_flap * flap;
    let induced_drag = cl * cl / (PI * spec.oswald * aspect_ratio);
    let mach_drag = if spec.is_jet && spec.stiffening_mach >= 1.15 {
        // Supersonic swept/delta wing wave drag: smooth transonic rise near M 1.05 + upper Mach wall.
        let transonic_bump = 0.024 * (-((mach - 1.05) / 0.24).powi(2)).exp();
        let wall_onset = (spec.stiffening_mach * 0.90).max(1.05);
        let upper_wall = if mach > wall_onset {
            (mach - wall_onset).powi(2) * 1.35
        } else {
            0.0
        };
        if mach > 0.78 {
            transonic_bump + upper_wall
        } else {
            0.0
        }
    } else if mach > spec.mach_crit {
        (mach - spec.mach_crit).powi(2) * 6.0
    } else {
        0.0
    };
    let cd = spec.cd0
        + induced_drag
        + stall_drag
        + spec.cd_flap * flap
        + GEAR_DRAG * gear
        + mach_drag
        + if destroyed { 0.6 } else { 0.0 };
    let dynamic_pressure = 0.5 * air_density * speed * speed;

    // --- Propulsion (Piston ISA supercharger + WT ram-air OR Jet turbofan + afterburner) ---
    let wep_factor = if aircraft.wep {
        spec.wep_multiplier
    } else {
        1.0
    };
    let thrust = if spec.is_jet {
        let alt_scale = (air_density / 1.225).powf(0.70);
        let ram_boost = 1.0 + 0.22 * mach.min(1.75);
        let avail_thrust = spec.static_thrust
            * alt_scale
            * ram_boost
            * wep_factor
            * engine_health
            * if destroyed { 0.0 } else { 1.0 };
        forward * (aircraft.throttle * avail_thrust)
    } else {
        let power_factor = engine_power_factor_at(altitude, speed, aircraft.wep, spec);
        let available_power = spec.max_power
            * power_factor
            * wep_factor
            * engine_health
            * if destroyed { 0.0 } else { 1.0 };
        let thrust_power = spec.prop_efficiency * available_power / speed.max(25.0);
        forward * (aircraft.throttle * thrust_power.min(spec.static_thrust))
    };

    // --- Forces ---
    let flow = velocity.normalize_or_zero();
    let lift_direction = (up - flow * up.dot(flow)).normalize_or_zero();
    let drag_direction = -flow;

    let lift =
        lift_direction * (dynamic_pressure * spec.wing_area * cl * (0.3 + 0.7 * wing_health));
    let drag = drag_direction * (dynamic_pressure * spec.wing_area * cd);
    let gravity = Vec3::NEG_Y * (spec.mass * 9.81);
    let side_force = right * (-beta * dynamic_pressure * spec.wing_area * 0.4 * tail_health);

    let boost = if aircraft.kit.boosting() { forward * (2000. * 9.80665) } else { Vec3::ZERO };
    let acceleration = (lift + drag + thrust + boost + gravity + side_force) / spec.mass;
    aircraft.velocity += acceleration * dt;
    transform.translation += aircraft.velocity * dt;

    // --- Control-surface actuators (WT `MaxDv` slew rate) ---
    aircraft.surface_controls = Controls {
        pitch: slew_surface(
            aircraft.surface_controls.pitch,
            aircraft.controls.pitch,
            spec.control_slew_rate * if aircraft.kit.unlocked { 3. } else { 1. },
            dt,
        ),
        roll: slew_surface(
            aircraft.surface_controls.roll,
            aircraft.controls.roll,
            spec.control_slew_rate,
            dt,
        ),
        yaw: slew_surface(
            aircraft.surface_controls.yaw,
            aircraft.controls.yaw,
            spec.control_slew_rate,
            dt,
        ),
    };

    // --- Per-axis rotation with WT control stiffening ---
    let auth = control_authorities(ias, mach, spec);
    let controls = aircraft.surface_controls;
    let mut target_rates = Vec3::new(
        controls.pitch * spec.pitch_rate * auth.pitch,
        -controls.yaw * spec.yaw_rate * auth.yaw,
        -controls.roll * spec.roll_rate * auth.roll,
    );

    let damping_authority = (ias / spec.control_ref_speed).clamp(0.0, 1.0);
    // This rate-based model represents aft CG through a reduced static margin.
    let margin = if aircraft.kit.unlocked { 0.12 } else { 1. };
    if aircraft.kit.unlocked { target_rates.x *= 2.35; }
    target_rates.x += -margin * spec.pitch_stability * (alpha - aircraft.trim_alpha) * auth.pitch;
    target_rates.x -= spec.pitch_damping * aircraft.angular_velocity.x * damping_authority;
    target_rates.y += -spec.yaw_stability * beta * auth.yaw * (0.4 + 0.6 * tail_health);
    target_rates.y -= spec.yaw_damping * aircraft.angular_velocity.y * damping_authority;
    target_rates.z -= spec.roll_damping * aircraft.angular_velocity.z * damping_authority;
    target_rates.z += prop_torque(
        spec.prop_torque,
        aircraft.throttle,
        aircraft.wep,
        spec.wep_multiplier,
        ias,
    );
    // Asymmetric wing damage roll torque (War Thunder Air RB P1-03): unequal
    // lift between intact and shredded wings rolls the aircraft toward the
    // damaged wing (`+z` = left wing down when LeftWing < RightWing).
    let wing_asym =
        (damage.integrity(AircraftPart::RightWing) - damage.integrity(AircraftPart::LeftWing))
            * if aircraft.kit.alloy { 0.5 } else { 1.0 };
    if !aircraft.on_ground && wing_asym.abs() > 0.01 {
        target_rates.z += wing_asym * 1.45 * damping_authority;
    }
    // Deep-stall wing drop: past critical AoA, asymmetric airflow + sideslip rolls a wing down.
    if alpha > spec.stall_aoa && !aircraft.on_ground {
        let excess = ((alpha - spec.stall_aoa) / 0.20).clamp(0.0, 1.0);
        let wing_drop_dir = if beta.abs() > 0.01 { beta.signum() } else { 1.0 };
        target_rates.z += wing_drop_dir * excess * 0.9 * damping_authority;
    }

    let responsiveness = spec.responsiveness * (0.35 + 0.65 * tail_health);
    let blend = (1.0 - (-responsiveness * dt).exp()).clamp(0.0, 1.0);
    let previous_angular_velocity = aircraft.angular_velocity;
    aircraft.angular_velocity = aircraft.angular_velocity.lerp(target_rates, blend);
    if aircraft.kit.unlocked {
        let pitch_blend = 1. - (-responsiveness * 2.6 * dt).exp();
        aircraft.angular_velocity.x = previous_angular_velocity.x + pitch_blend * (target_rates.x - previous_angular_velocity.x);
    }
    aircraft.angular_acceleration = if dt > 1e-4 {
        (aircraft.angular_velocity - previous_angular_velocity) / dt
    } else {
        Vec3::ZERO
    };

    let delta_rotation = Quat::from_scaled_axis(aircraft.angular_velocity * dt);
    transform.rotation = (transform.rotation * delta_rotation).normalize();

    // --- Telemetry ---
    let body_up = rotation * Vec3::Y;
    aircraft.g_load = lift.dot(body_up) / (spec.mass * 9.81);

    // --- WEP heat ---
    if aircraft.kit.pilot == Some(crate::rewards::Perk::RedComet) {
        aircraft.wep_heat = 0.0;
    } else if aircraft.wep {
        aircraft.wep_heat = (aircraft.wep_heat + dt / 25.0).min(1.0);
    } else {
        aircraft.wep_heat = (aircraft.wep_heat - dt / 20.0).max(0.0);
    }

    // --- Structural limits ---
    if !aircraft.kit.stalinium {
        let over_g = (aircraft.g_load.abs() - spec.g_limit).max(0.0);
        let over_ias = (ias - spec.max_ias).max(0.0);
        if over_g > 0.0 || over_ias > 0.0 {
            let amount = (over_g * 0.3 + over_ias * 0.01) * dt * 10.0;
            damage.apply_damage(AircraftPart::LeftWing, amount);
            damage.apply_damage(AircraftPart::RightWing, amount);
        }
    }

    // --- Ground interaction ---
    let rest_height = terrain + BELLY_HEIGHT + WHEEL_HEIGHT * gear;
    if transform.translation.y <= rest_height {
        if !aircraft.on_ground {
            let descent = -aircraft.velocity.y;
            let limit = HARD_LANDING_SPEED + WHEEL_HEIGHT * gear;
            if descent > limit {
                let over = descent - limit;
                let mut amount = over * over * 0.8;
                if gear < 0.5 {
                    amount += over * 4.0;
                }
                damage.apply_damage(AircraftPart::Fuselage, amount);
                damage.apply_damage(AircraftPart::LeftWing, amount * 0.6);
                damage.apply_damage(AircraftPart::RightWing, amount * 0.6);
            }
        }
        aircraft.on_ground = true;
        transform.translation.y = rest_height;
        if aircraft.velocity.y < 0.0 {
            aircraft.velocity.y = 0.0;
        }

        let rolling = if gear > 0.5 { 0.4 } else { 2.0 };
        let horizontal = Vec3::new(aircraft.velocity.x, 0.0, aircraft.velocity.z);
        let ground_speed = horizontal.length();
        if ground_speed > 0.0 {
            let scale = (ground_speed - rolling * dt).max(0.0) / ground_speed;
            aircraft.velocity.x *= scale;
            aircraft.velocity.z *= scale;
        }

        let (yaw, pitch, _) = transform.rotation.to_euler(EulerRot::YXZ);
        let pitch = pitch.clamp(-0.08, 0.25);
        transform.rotation = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
        let steer = -controls.yaw * 1.1 * (ground_speed / 45.0).clamp(0.0, 1.0) * dt;
        transform.rotate_local_y(steer);
        aircraft.angular_velocity.x = 0.0;
        aircraft.angular_velocity.z = 0.0;
    } else {
        aircraft.on_ground = false;
    }
}

/// Integrates the equations of motion for every simulated aircraft.
pub(crate) fn flight_dynamics(
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    time: Res<Time>,
    ground: Option<Res<Ground>>,
    mut query: Query<
        (&mut Transform, &mut Aircraft, &mut DamageModel, Has<PlayerControlled>),
        Or<(With<PlayerControlled>, With<crate::p0_probe::AiControlled>)>,
    >,
) {
    let dt = time.delta_secs().min(0.05);
    if dt <= 0.0 {
        return;
    }
    let stopped = run.is_some_and(|r| r.time_stopped());
    for (mut transform, mut aircraft, mut damage, player) in &mut query {
        if stopped && !player { continue; }
        let terrain = ground
            .as_deref()
            .map(|ground| ground.height_at(transform.translation.x, transform.translation.z))
            .unwrap_or(0.0);
        step_aircraft_physics(&mut transform, &mut aircraft, &mut damage, terrain, dt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use openthunder::keybinds::Keybinds;

    fn corsair() -> AircraftSpec {
        AircraftSpec::from_config(&openthunder::plane_config::default_planes()[0])
    }

    fn spec_named(name: &str) -> AircraftSpec {
        AircraftSpec::from_config(
            &openthunder::plane_config::default_planes()
                .into_iter()
                .find(|config| config.name == name)
                .unwrap(),
        )
    }

    fn input_app(bank_radians: f32) -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<MouseAim>()
            .init_resource::<crate::menu::GameMenu>()
            .init_resource::<crate::camera::FreeLook>()
            .init_resource::<crate::camera::ZoomState>()
            .insert_resource(Bindings::from_config(&Keybinds::default()))
            .add_systems(Update, read_player_input);

        let entity = app
            .world_mut()
            .spawn((
                Transform::from_rotation(Quat::from_rotation_z(-bank_radians)),
                Aircraft::new(corsair()),
                PlayerControlled,
            ))
            .id();
        (app, entity)
    }

    fn flight_app_with(spec: AircraftSpec, speed: f32) -> (App, Entity) {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<MouseAim>()
            .init_resource::<crate::menu::GameMenu>()
            .init_resource::<crate::camera::FreeLook>()
            .init_resource::<crate::camera::ZoomState>()
            .insert_resource(Bindings::from_config(&Keybinds::default()))
            .add_systems(Update, (read_player_input, flight_dynamics).chain());

        let mut aircraft = Aircraft::new(spec);
        aircraft.velocity = Vec3::NEG_Z * speed;
        aircraft.throttle = 0.9;
        let entity = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0)),
                aircraft,
                DamageModel::new(100.0),
                PlayerControlled,
            ))
            .id();
        (app, entity)
    }

    fn run_frames(app: &mut App, frames: usize) {
        for _ in 0..frames {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(0.02));
            app.update();
        }
    }

    fn roll_of(app: &App, entity: Entity) -> f32 {
        app.world().get::<Aircraft>(entity).unwrap().controls.roll
    }

    fn press_and_update(app: &mut App, key: KeyCode) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        app.update();
    }

    #[test]
    fn holding_roll_has_full_authority_while_banked() {
        let (mut app, entity) = input_app(0.5);
        press_and_update(&mut app, KeyCode::KeyD);
        assert!(
            roll_of(&app, entity) > 0.99,
            "D should command full right roll even while banked, got {}",
            roll_of(&app, entity)
        );
    }

    #[test]
    fn roll_keys_map_to_the_correct_direction() {
        let (mut app, entity) = input_app(0.0);
        press_and_update(&mut app, KeyCode::KeyD);
        assert!(roll_of(&app, entity) > 0.0, "D should roll right");

        let (mut app, entity) = input_app(0.0);
        press_and_update(&mut app, KeyCode::KeyA);
        assert!(roll_of(&app, entity) < 0.0, "A should roll left");
    }

    #[test]
    fn aim_controls_command_nothing_when_on_target() {
        let (pitch, roll, yaw) = aim_controls(
            Quat::IDENTITY,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::NEG_Z,
            false,
            0.5,
        );
        assert!(pitch.abs() < 1e-3, "pitch {pitch}");
        assert!(roll.abs() < 1e-3, "roll {roll}");
        assert!(yaw.abs() < 1e-3, "yaw {yaw}");
    }

    #[test]
    fn aim_controls_bank_toward_a_target_to_the_right() {
        let target = Quat::from_rotation_y(-0.5) * Vec3::NEG_Z;
        let (pitch, roll, yaw) =
            aim_controls(Quat::IDENTITY, Vec3::ZERO, Vec3::ZERO, target, false, 0.5);
        assert!(
            roll > 0.0,
            "target to the right should roll right, got {roll}"
        );
        assert!(yaw > 0.0, "target to the right should yaw right, got {yaw}");
        assert!(
            pitch.abs() < 0.2,
            "a level target should not pitch, got {pitch}"
        );
    }

    #[test]
    fn aim_controls_predict_the_rotation() {
        let target = Quat::from_rotation_y(-0.08) * Vec3::NEG_Z;
        let (_, still, _) =
            aim_controls(Quat::IDENTITY, Vec3::ZERO, Vec3::ZERO, target, false, 0.5);
        let (_, rolling, _) = aim_controls(
            Quat::IDENTITY,
            Vec3::new(0.0, 0.0, -3.0),
            Vec3::ZERO,
            target,
            false,
            0.5,
        );
        assert!(
            rolling < still,
            "rate braking should ease off ailerons: {rolling} vs {still}"
        );
    }

    #[test]
    fn aim_controls_level_the_wings_when_banked_and_on_target() {
        let rotation = Quat::from_rotation_z(-0.6);
        let forward = rotation * Vec3::NEG_Z;
        let (_, roll, _) = aim_controls(rotation, Vec3::ZERO, Vec3::ZERO, forward, false, 0.5);
        assert!(
            roll < 0.0,
            "on-target but banked right should roll left to level, got {roll}"
        );
    }

    #[test]
    fn current_bank_is_positive_for_a_right_bank() {
        assert!(current_bank(Quat::from_rotation_z(-0.6)) > 0.0);
        assert!(current_bank(Quat::from_rotation_z(0.6)) < 0.0);
    }

    #[test]
    fn aim_controls_use_the_rudder() {
        let target = Quat::from_rotation_y(-0.5) * Vec3::NEG_Z;
        let (_, _, yaw) = aim_controls(Quat::IDENTITY, Vec3::ZERO, Vec3::ZERO, target, false, 0.5);
        assert!(yaw >= 0.2, "aiming right should use the rudder, got {yaw}");
    }

    #[test]
    fn snap_assist_applies_full_force_near_the_edge() {
        let target = Quat::from_rotation_y(-0.5) * Vec3::NEG_Z;
        let (_, roll, _) = aim_controls(Quat::IDENTITY, Vec3::ZERO, Vec3::ZERO, target, true, 0.5);
        assert!(
            (roll - 1.0).abs() < 1e-3,
            "the snap should command full aileron, got {roll}"
        );

        let near = Quat::from_rotation_y(-0.02) * Vec3::NEG_Z;
        let (_, off, _) = aim_controls(Quat::IDENTITY, Vec3::ZERO, Vec3::ZERO, near, false, 0.5);
        let (_, on, _) = aim_controls(Quat::IDENTITY, Vec3::ZERO, Vec3::ZERO, near, true, 0.5);
        assert!((on - off).abs() < 1e-3, "near the centre the snap is inert");

        let (_, roll, _) = aim_controls(
            Quat::IDENTITY,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::NEG_Z,
            true,
            0.5,
        );
        assert!(roll.abs() < 1e-3, "on target the snap assist does nothing");
    }

    #[test]
    fn engine_makes_full_power_below_critical_altitude() {
        let spec = corsair();
        assert!((engine_power_factor(0.0, &spec) - 1.0).abs() < 1e-6);
        assert!((engine_power_factor(6_000.0, &spec) - 1.0).abs() < 1e-6);
        let high = engine_power_factor(9_000.0, &spec);
        assert!(
            high > 0.0 && high < 1.0,
            "power should fall off, got {high}"
        );
    }

    #[test]
    fn controls_stiffen_at_high_speed() {
        let spec = corsair();
        let cruise = control_authority(120.0, 0.35, &spec);
        let redline = control_authority(spec.max_ias, 0.80, &spec);
        assert!(cruise > 0.9, "cruise authority {cruise}");
        assert!(redline < 0.4, "redline authority {redline}");
        assert!(redline < cruise);
    }

    #[test]
    fn p40e_rudder_stiffens_earlier_than_elevator_and_aileron() {
        let spec = spec_named("P-40E Warhawk");
        // At 400 km/h (111 m/s IAS), rudder (> 220 km/h) is already heavily stiffened,
        // while elevator (< 420 km/h) and aileron (< 450 km/h) are at full authority.
        let auth = control_authorities(400.0 / 3.6, 0.33, &spec);
        assert!(auth.roll > auth.yaw && auth.pitch > auth.yaw, "aileron/elevator should keep more authority than rudder: {auth:?}");
        assert!(auth.pitch > 0.95 && auth.roll > 0.95);
        assert!(auth.yaw < 0.35, "rudder should stiffen by 400 km/h, got {}", auth.yaw);
    }

    #[test]
    fn controls_are_mushy_when_slow() {
        let spec = corsair();
        assert!(control_authority(30.0, 0.1, &spec) < 0.4);
    }

    #[test]
    fn propeller_torque_fades_with_speed() {
        let spec = corsair();
        let slow = prop_torque(spec.prop_torque, 1.0, false, spec.wep_multiplier, 20.0);
        let fast = prop_torque(spec.prop_torque, 1.0, false, spec.wep_multiplier, 200.0);
        assert!(slow > 0.0);
        assert!(
            fast.abs() < 1e-6,
            "torque should vanish at speed, got {fast}"
        );
        let wep = prop_torque(spec.prop_torque, 1.0, true, spec.wep_multiplier, 20.0);
        assert!(wep > slow, "WEP should increase torque");
    }

    #[test]
    fn roll_rates_are_realistic() {
        let roll = |spec: &AircraftSpec, ias: f32| {
            (spec.roll_rate * control_authority(ias, ias / 320.0, spec)).to_degrees()
        };

        let corsair = spec_named("F4U-4 Corsair");
        let spitfire = spec_named("Spitfire F Mk IXc");
        let bf109 = spec_named("Bf 109 G-6");
        let zero = spec_named("A6M3 Zero");

        // At moderate combat speed (320 km/h = 89 m/s), Spitfire & Zero out-roll Bf 109
        // while Corsair keeps strong roll authority across the entire envelope.
        assert!(roll(&spitfire, 89.0) > roll(&bf109, 89.0));
        // At high speed (540 km/h = 150 m/s), WT aileron stiffening compresses
        // Spitfire (321 km/h) and especially Zero (280 km/h), while Corsair (450 km/h, 1.5 loss)
        // dominates high-speed roll!
        assert!(roll(&corsair, 150.0) > roll(&bf109, 150.0));
        assert!(roll(&bf109, 150.0) > roll(&spitfire, 150.0));
        assert!(roll(&spitfire, 150.0) > roll(&zero, 150.0));

        for plane in [&corsair, &spitfire, &bf109, &zero] {
            let fast = roll(plane, 235.0);
            assert!(
                fast < roll(plane, 100.0) * 0.65,
                "{} should stiffen near the redline, got {fast:.0}°/s",
                plane.name
            );
        }
    }

    #[test]
    fn flap_limits_are_ordered_combat_takeoff_landing() {
        let spec = corsair();
        assert!(spec.cl_flap > 0.0 && spec.cd_flap > 0.0);
        assert!(spec.flap_speed_limits[0] > spec.flap_speed_limits[1]);
        assert!(spec.flap_speed_limits[1] > spec.flap_speed_limits[2]);
    }

    #[test]
    fn alt_pitch_keys_control_pitch() {
        let pitch_of =
            |app: &App, entity: Entity| app.world().get::<Aircraft>(entity).unwrap().controls.pitch;

        let (mut app, entity) = input_app(0.0);
        press_and_update(&mut app, KeyCode::ArrowUp);
        assert!(pitch_of(&app, entity) > 0.0, "Up should pitch up");

        let (mut app, entity) = input_app(0.0);
        press_and_update(&mut app, KeyCode::ArrowDown);
        assert!(pitch_of(&app, entity) < 0.0, "Down should pitch down");
    }

    #[test]
    fn wt_style_keys_pitch_with_w_s_and_throttle_with_shift_ctrl() {
        let pitch_of = |app: &App, entity: Entity| {
            app.world().get::<Aircraft>(entity).unwrap().controls.pitch
        };
        let (mut app, entity) = input_app(0.0);
        press_and_update(&mut app, KeyCode::KeyW);
        assert!(pitch_of(&app, entity) < 0.0, "W should push the nose down");
        let (mut app, entity) = input_app(0.0);
        press_and_update(&mut app, KeyCode::KeyS);
        assert!(pitch_of(&app, entity) > 0.0, "S should pull the nose up");

        let throttle_of = |app: &App, entity: Entity| {
            app.world().get::<Aircraft>(entity).unwrap().throttle
        };
        let (mut app, entity) = input_app(0.0);
        let before = throttle_of(&app, entity);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ShiftLeft);
        for _ in 0..8 {
            std::thread::sleep(std::time::Duration::from_millis(4));
            app.update();
            if throttle_of(&app, entity) > before {
                break;
            }
        }
        assert!(
            throttle_of(&app, entity) > before,
            "Shift should throttle up"
        );
        let (mut app, entity) = input_app(0.0);
        let before = throttle_of(&app, entity);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ControlLeft);
        for _ in 0..8 {
            std::thread::sleep(std::time::Duration::from_millis(4));
            app.update();
            if throttle_of(&app, entity) < before {
                break;
            }
        }
        assert!(
            throttle_of(&app, entity) < before,
            "Ctrl should throttle down"
        );
    }

    #[test]
    fn horizontal_mouse_motion_does_not_add_elevation_or_upward_drift() {
        let (mut app, _entity) = input_app(0.0);
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engage_along(Quat::from_rotation_x(0.3) * Vec3::NEG_Z);
        }
        let y0 = app.world().resource::<MouseAim>().target.y;
        for _ in 0..20 {
            app.world_mut()
                .resource_mut::<AccumulatedMouseMotion>()
                .delta = Vec2::new(90.0, 0.0);
            app.update();
            let y = app.world().resource::<MouseAim>().target.y;
            assert!(
                (y - y0).abs() < 1e-5,
                "horizontal mouse motion changed elevation {y0} -> {y}"
            );
        }
        let target = app.world().resource::<MouseAim>().target;
        assert!(
            target.x.abs() > 1e-3,
            "horizontal swipe should change the aim azimuth"
        );
    }

    #[test]
    fn mouse_up_raises_the_aim_after_a_180_degree_turn() {
        for heading in [Vec3::NEG_Z, Vec3::X, Vec3::Z, Vec3::NEG_X] {
            let (mut app, _entity) = input_app(0.0);
            {
                let mut aim = app.world_mut().resource_mut::<MouseAim>();
                aim.engage_along(heading);
            }
            app.world_mut()
                .resource_mut::<AccumulatedMouseMotion>()
                .delta = Vec2::new(0.0, -50.0);
            app.update();
            let target = app.world().resource::<MouseAim>().target;
            assert!(
                target.y > 0.01,
                "mouse up from heading {heading:?} should raise the aim, got {target:?}"
            );
        }
    }

    /// Regression test: a huge single-frame vertical mouse swipe must clamp
    /// cleanly at +/-MAX_PITCH and NEVER flip yaw by 180 degrees over the pole.
    #[test]
    fn fast_vertical_mouse_flick_never_flips_over_the_pole() {
        let (mut app, _entity) = input_app(0.0);
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engage_along(Vec3::NEG_Z);
        }
        let yaw_before = app.world().resource::<MouseAim>().yaw;
        // Massive upward mouse flick (2000 px in one frame!).
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(0.0, -2000.0);
        app.update();
        let aim = app.world().resource::<MouseAim>();
        assert!(
            (aim.yaw - yaw_before).abs() < 1e-4,
            "vertical flick must never flip yaw over the pole: {yaw_before} -> {}",
            aim.yaw
        );
        assert!(
            (aim.pitch - MAX_PITCH).abs() < 1e-4,
            "pitch should clamp cleanly at +MAX_PITCH, got {}",
            aim.pitch
        );
    }

    /// WT ownership rule: holding pitch (S) while banked 70 deg yields ALL THREE
    /// axes to the keyboard so the Instructor does NOT roll the wings back level.
    #[test]
    fn manual_pitch_holds_bank_without_instructor_rolling_against_player() {
        let (mut app, entity) = input_app(70.0_f32.to_radians());
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engage_along(Vec3::NEG_Z);
        }
        press_and_update(&mut app, KeyCode::KeyS);
        let controls = app.world().get::<Aircraft>(entity).unwrap().controls;
        assert!(controls.pitch > 0.9, "S should give full pull, got {}", controls.pitch);
        // Only tiny prop-torque trim is allowed on roll — definitely not instructor auto-level (-1.0).
        assert!(
            controls.roll.abs() < 0.25,
            "holding S while banked must not fight the bank angle with auto-level roll, got {}",
            controls.roll
        );
        assert!(
            controls.yaw.abs() < 1e-4,
            "holding S must yield rudder to keyboard, got {}",
            controls.yaw
        );
    }

    /// WT ownership rule: holding Roll (D) alone keeps Instructor pitch/yaw active
    /// so the nose stays steady on the aim circle through 90 deg knife-edge AND
    /// 180 deg inverted flight (no sideways yank, no diving into the ground!).
    #[test]
    fn manual_roll_only_executes_clean_360_roll_around_aim_without_diving() {
        let (mut app, entity) = flight_app_with(spec_named("P-40E Warhawk"), 120.0);
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engage_along(Vec3::NEG_Z);
        }
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyD);

        // Hold D for 2.0 seconds (rotates through 90 deg knife-edge and past 180 deg inverted).
        let mut max_nose_err_deg = 0.0_f32;
        for _ in 0..100 {
            run_frames(&mut app, 1);
            let tf = app.world().get::<Transform>(entity).unwrap();
            let nose = tf.rotation * Vec3::NEG_Z;
            let err = nose.angle_between(Vec3::NEG_Z).to_degrees();
            max_nose_err_deg = max_nose_err_deg.max(err);
        }
        let alt = app.world().get::<Transform>(entity).unwrap().translation.y;
        assert!(
            max_nose_err_deg < 6.0,
            "holding D should roll cleanly around the aim without yanking the nose off-axis (max error {max_nose_err_deg:.1} deg)"
        );
        assert!(
            alt > 985.0,
            "holding D through inverted must not dive into the ground (alt = {alt:.1} m)"
        );
    }

    /// Holding C (Free Look) freezes MouseAim in world space AND keeps the
    /// Instructor actively steering toward it (War Thunder behaviour).
    #[test]
    fn free_look_keeps_instructor_flying_toward_frozen_aim() {
        let (mut app, entity) = input_app(0.0);
        let aim_right = Quat::from_rotation_y(-0.5) * Vec3::NEG_Z;
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engage_along(aim_right);
        }
        app.world_mut().resource_mut::<FreeLook>().active = true;
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(-300.0, 100.0);
        app.update();

        // Aim target must remain frozen despite mouse motion during free look...
        let after = app.world().resource::<MouseAim>().target;
        assert!(
            after.angle_between(aim_right) < 1e-4,
            "free look must freeze MouseAim target"
        );
        // ...and the Instructor must STILL bank right toward it!
        let controls = app.world().get::<Aircraft>(entity).unwrap().controls;
        assert!(
            controls.roll > 0.3,
            "Instructor must keep steering toward frozen aim during C free look, got roll={}",
            controls.roll
        );
    }

    /// WT: keyboard maneuvers never overwrite or drag MouseAim; moving the mouse
    /// simultaneously updates MouseAim freely, and releasing keys smoothly hands
    /// control back to the Instructor toward the mouse reticle.
    #[test]
    fn keyboard_override_leaves_mouse_aim_under_player_mouse_control() {
        let (mut app, _entity) = flight_app_with(corsair(), 150.0);
        let target = Quat::from_rotation_y(-0.5) * Vec3::NEG_Z;
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engage_along(target);
        }
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyS);
        run_frames(&mut app, 60);

        let aim = app.world().resource::<MouseAim>().target;
        assert!(
            aim.angle_between(target).to_degrees() < 0.5,
            "holding S without moving mouse must leave MouseAim pinned where the player aimed, got {aim:?}"
        );

        // Moving the mouse while STILL holding S must freely orbit MouseAim.
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(100.0, 0.0);
        run_frames(&mut app, 1);
        let aim_moved = app.world().resource::<MouseAim>().target;
        assert!(
            aim_moved.angle_between(target).to_degrees() > 5.0,
            "mouse must freely steer the 3rd-person aim/camera even while S is held"
        );
    }

    /// Verify P-40E analytical steady-state envelope matches War Thunder 2.61.0.11
    /// performance table within G1 tolerances across sea level, 3000m, and 6000m.
    #[test]
    fn p40e_envelope_matches_war_thunder_performance_table() {
        let spec = spec_named("P-40E Warhawk");
        let ar = spec.wing_span * spec.wing_span / spec.wing_area;

        let solve_max_speed_kmh = |alt: f32| -> f32 {
            let (rho, _, a) = isa_atmosphere(alt);
            let mut lo = 40.0_f32;
            let mut hi = 230.0_f32;
            for _ in 0..40 {
                let v = 0.5 * (lo + hi);
                let pf = engine_power_factor_at(alt, v, true, &spec);
                let p = spec.max_power * pf * spec.wep_multiplier;
                let t = (spec.prop_efficiency * p / v.max(25.0)).min(spec.static_thrust);
                let q = 0.5 * rho * v * v;
                let cl = spec.mass * 9.81 / (q * spec.wing_area);
                let mach = v / a;
                let md = if mach > spec.mach_crit {
                    (mach - spec.mach_crit).powi(2) * 6.0
                } else {
                    0.0
                };
                let d = q * spec.wing_area * (spec.cd0 + cl * cl / (PI * spec.oswald * ar) + md);
                if t > d {
                    lo = v;
                } else {
                    hi = v;
                }
            }
            0.5 * (lo + hi) * 3.6
        };

        // WT P-40E performance table: 0m = 524.9 km/h, 3000m = 572.4 km/h, 6000m = 540.7 km/h.
        for (alt, wt_kmh) in [(0.0, 524.9), (3000.0, 572.4), (6000.0, 540.7)] {
            let ot_kmh = solve_max_speed_kmh(alt);
            let err_pct = ((ot_kmh - wt_kmh) / wt_kmh * 100.0).abs();
            assert!(
                err_pct < 2.0,
                "P-40E at {alt}m: predicted {ot_kmh:.1} km/h vs WT {wt_kmh:.1} km/h ({err_pct:.2}% error, limit 2%)"
            );
        }
    }

    /// Diagnostic (run with --ignored --nocapture): compare P-40E horizontal,
    /// vertical, and 90-degree mouse-aim step responses.
    #[test]
    #[ignore]
    fn measure_horizontal_vs_vertical_aim_step() {
        fn run_step(
            target: Vec3,
            trace: bool,
        ) -> (Option<f32>, Option<f32>, Option<f32>, f32, f32, f32, f32) {
            let (mut app, entity) = flight_app_with(spec_named("P-40E Warhawk"), 120.0);
            {
                let mut aim = app.world_mut().resource_mut::<MouseAim>();
                aim.engage_along(target);
                aim.still = 0.0;
            }
            let mut t5 = None;
            let mut t2 = None;
            let mut t1 = None;
            let mut max_out_plane = 0.0_f32;
            let mut overshoot_after_t2 = 0.0_f32;
            let mut final_error = 180.0_f32;
            let normal = Vec3::NEG_Z.cross(target.normalize());
            let plane_normal = (normal.length_squared() > 1e-4).then(|| normal.normalize());
            for frame in 1..=600 {
                run_frames(&mut app, 1);
                let transform = app.world().get::<Transform>(entity).unwrap();
                let nose = transform.rotation * Vec3::NEG_Z;
                let error = nose.angle_between(target).to_degrees();
                if trace && matches!(frame, 15 | 30 | 50 | 75 | 100 | 150 | 200) {
                    let ac = app.world().get::<Aircraft>(entity).unwrap();
                    println!(
                        "  t={:.2}s err={:5.1}deg elev={:+5.1}deg bank={:+5.1}deg p={:+.2} r={:+.2} y={:+.2} a={:+.1}g={:+.1}",
                        frame as f32 * 0.02,
                        error,
                        nose.y.asin().to_degrees(),
                        current_bank(transform.rotation).to_degrees(),
                        ac.controls.pitch,
                        ac.controls.roll,
                        ac.controls.yaw,
                        ac.alpha.to_degrees(),
                        ac.g_load
                    );
                }
                if let Some(n) = plane_normal {
                    let out = nose.dot(n).clamp(-1.0, 1.0).asin().to_degrees().abs();
                    max_out_plane = max_out_plane.max(out);
                }
                if t5.is_none() && error < 5.0 {
                    t5 = Some(frame as f32 * 0.02);
                }
                if t2.is_none() && error < 2.0 {
                    t2 = Some(frame as f32 * 0.02);
                }
                if t2.is_some() && error > 2.0 {
                    overshoot_after_t2 = overshoot_after_t2.max(error - 2.0);
                }
                if t1.is_none() && error < 1.0 {
                    t1 = Some(frame as f32 * 0.02);
                }
                final_error = error;
            }
            let altitude_delta =
                app.world().get::<Transform>(entity).unwrap().translation.y - 1000.0;
            (
                t5,
                t2,
                t1,
                max_out_plane,
                overshoot_after_t2,
                final_error,
                altitude_delta,
            )
        }
        println!("--- 20deg horiz trace ---");
        let h20 = run_step(Quat::from_rotation_y(-20.0_f32.to_radians()) * Vec3::NEG_Z, true);
        let v20 = run_step(Quat::from_rotation_x(20.0_f32.to_radians()) * Vec3::NEG_Z, false);
        println!("--- 90deg horiz trace ---");
        let h90 = run_step(Quat::from_rotation_y(-90.0_f32.to_radians()) * Vec3::NEG_Z, true);
        let d35 = run_step(Quat::from_rotation_x(-35.0_f32.to_radians()) * Vec3::NEG_Z, false);
        println!(
            "P-40E 20deg horiz | t5={:?}s t2={:?}s t1={:?}s out_plane={:.2}deg over2={:.2}deg final={:.3}deg alt12s={:+.1}m",
            h20.0, h20.1, h20.2, h20.3, h20.4, h20.5, h20.6
        );
        println!(
            "P-40E 20deg vert  | t5={:?}s t2={:?}s t1={:?}s out_plane={:.2}deg over2={:.2}deg final={:.3}deg alt12s={:+.1}m",
            v20.0, v20.1, v20.2, v20.3, v20.4, v20.5, v20.6
        );
        println!(
            "P-40E 90deg horiz | t5={:?}s t2={:?}s t1={:?}s out_plane={:.2}deg over2={:.2}deg final={:.3}deg alt12s={:+.1}m",
            h90.0, h90.1, h90.2, h90.3, h90.4, h90.5, h90.6
        );
        println!(
            "P-40E 35deg down  | t5={:?}s t2={:?}s t1={:?}s out_plane={:.2}deg over2={:.2}deg final={:.3}deg alt12s={:+.1}m",
            d35.0, d35.1, d35.2, d35.3, d35.4, d35.5, d35.6
        );
    }

    #[test]
    #[ignore]
    fn measure_manual_roll_hold_with_static_aim() {
        let (mut app, entity) = flight_app_with(spec_named("P-40E Warhawk"), 120.0);
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engage_along(Vec3::NEG_Z);
        }
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyD);
        for frame in 1..=120 {
            run_frames(&mut app, 1);
            if matches!(frame, 25 | 50 | 80 | 120) {
                let t = app.world().get::<Transform>(entity).unwrap();
                let ac = app.world().get::<Aircraft>(entity).unwrap();
                let nose = t.rotation * Vec3::NEG_Z;
                let err = nose.angle_between(Vec3::NEG_Z).to_degrees();
                let nose_elev = nose.y.asin().to_degrees();
                let gamma = (ac.velocity.y / ac.velocity.length())
                    .clamp(-1.0, 1.0)
                    .asin()
                    .to_degrees();
                println!(
                    "D-hold t={:.2}s bank={:+6.1}deg err={:.2}deg nose_elev={:+.1}deg gamma={:+.1}deg alt={:.1}m alpha={:+.1}deg g={:+.2} pitch={:+.2} yaw={:+.2}",
                    frame as f32 * 0.02,
                    current_bank(t.rotation).to_degrees(),
                    err,
                    nose_elev,
                    gamma,
                    t.translation.y,
                    ac.alpha.to_degrees(),
                    ac.g_load,
                    ac.controls.pitch,
                    ac.controls.yaw
                );
            }
        }
    }

    #[test]
    fn open_menu_neutralizes_player_controls() {
        let (mut app, entity) = input_app(0.0);
        app.world_mut().resource_mut::<crate::menu::GameMenu>().open = true;
        press_and_update(&mut app, KeyCode::KeyD);
        assert_eq!(
            roll_of(&app, entity),
            0.0,
            "the menu should take over the controls"
        );
    }

    fn run_pull(pitch: f32, steps: usize) -> f32 {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.add_systems(Update, flight_dynamics);

        let mut aircraft = Aircraft::new(corsair());
        aircraft.velocity = Vec3::NEG_Z * aircraft.spec.cruise_speed;
        aircraft.controls.pitch = pitch;
        let entity = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0)),
                aircraft,
                DamageModel::new(100.0),
                PlayerControlled,
            ))
            .id();

        for _ in 0..steps {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(0.02));
            app.update();
        }
        app.world().get::<Aircraft>(entity).unwrap().g_load
    }

    #[test]
    fn load_factor_is_signed_for_pull_and_push() {
        assert!(
            run_pull(0.6, 60) > 1.5,
            "pulling should give positive g, got {}",
            run_pull(0.6, 60)
        );
        assert!(
            run_pull(-1.0, 60) < -0.5,
            "pushing should give negative g, got {}",
            run_pull(-1.0, 60)
        );
    }

    fn peak_g_at(speed: f32, steps: usize) -> f32 {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.add_systems(Update, flight_dynamics);
        let mut aircraft = Aircraft::new(corsair());
        aircraft.velocity = Vec3::NEG_Z * speed;
        aircraft.controls.pitch = 1.0;
        let entity = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0)),
                aircraft,
                DamageModel::new(100.0),
                PlayerControlled,
            ))
            .id();
        let mut peak = 0.0f32;
        for _ in 0..steps {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(0.02));
            app.update();
            peak = peak.max(app.world().get::<Aircraft>(entity).unwrap().g_load);
        }
        peak
    }

    #[test]
    fn a_hard_pull_exceeds_the_pilot_g_tolerance() {
        let peak = peak_g_at(160.0, 200);
        assert!(
            peak > crate::pilot::CrewSkills::default().g_tolerance,
            "hard pull only reached {peak:.1} g"
        );
    }

    #[test]
    fn a_dive_stiffens_the_controls() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.add_systems(Update, flight_dynamics);
        // Dive straight down along a 60-degree pitch nose-down attitude (the old
        // test held constant -0.5 stick for 30s, which with realistic elevator
        // authority completes an outside loop before building dive speed).
        let dive_rot = Quat::from_rotation_x(-60.0_f32.to_radians());
        let mut aircraft = Aircraft::new(corsair());
        aircraft.velocity = (dive_rot * Vec3::NEG_Z) * 150.0;
        aircraft.throttle = 1.0;
        aircraft.controls.pitch = 0.0;
        let entity = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, 8000.0, 0.0)).with_rotation(dive_rot),
                aircraft,
                DamageModel::new(100.0),
                PlayerControlled,
            ))
            .id();
        let mut min_authority = 1.0f32;
        for _ in 0..600 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(0.05));
            app.update();
            let ac = app.world().get::<Aircraft>(entity).unwrap();
            let alt = app
                .world()
                .get::<Transform>(entity)
                .unwrap()
                .translation
                .y
                .max(0.0);
            let (_, _, speed_of_sound) = isa_atmosphere(alt);
            let mach = ac.airspeed / speed_of_sound;
            min_authority = min_authority.min(control_authority(ac.ias, mach, &ac.spec));
        }
        assert!(
            min_authority < 0.6,
            "a dive should stiffen the controls; minimum authority was {min_authority:.2}"
        );
    }

    fn steady_roll_rate(spec: AircraftSpec, speed: f32) -> (f32, f32) {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.add_systems(Update, flight_dynamics);
        let mut aircraft = Aircraft::new(spec);
        aircraft.velocity = Vec3::NEG_Z * speed;
        aircraft.throttle = 0.8;
        aircraft.controls.roll = 1.0;
        let entity = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0)),
                aircraft,
                DamageModel::new(100.0),
                PlayerControlled,
            ))
            .id();
        let mut rate = 0.0f32;
        for _ in 0..100 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(0.02));
            app.update();
            let ac = app.world().get::<Aircraft>(entity).unwrap();
            rate = ac.angular_velocity.z;
            let throttle = (ac.throttle + (speed - ac.airspeed) * 0.02).clamp(0.0, 1.0);
            app.world_mut()
                .get_mut::<Aircraft>(entity)
                .unwrap()
                .throttle = throttle;
        }
        let ac = app.world().get::<Aircraft>(entity).unwrap();
        (rate.abs().to_degrees(), ac.ias)
    }

    #[test]
    fn roll_rate_peaks_at_cruise_and_stiffens_with_speed() {
        for name in [
            "F4U-4 Corsair",
            "Bf 109 G-6",
            "Spitfire F Mk IXc",
            "P-40E Warhawk",
            "A6M3 Zero",
        ] {
            let spec = spec_named(name);
            let peak_speed = spec
                .aileron_effective_speed
                .min(spec.control_ref_speed.max(spec.aileron_effective_speed * 0.95));
            let slow = steady_roll_rate(spec.clone(), peak_speed * 0.55).0;
            let peak = steady_roll_rate(spec.clone(), peak_speed).0;
            let fast = steady_roll_rate(spec.clone(), 230.0).0;

            let rated = spec.roll_rate.to_degrees();
            assert!(
                peak > rated * 0.7 && peak < rated * 1.15,
                "{name}: peak roll {peak:.0} deg/s at {:.0} m/s is not near rated {rated:.0}",
                peak_speed
            );
            assert!(
                slow < peak * 0.85,
                "{name}: low-speed roll {slow:.0} should be well below peak {peak:.0}"
            );
            assert!(
                fast < peak * 0.7,
                "{name}: high-speed roll {fast:.0} should stiffen below peak {peak:.0}"
            );
        }
    }

    fn level_acceleration(spec: &AircraftSpec, speed: f32, wep: bool) -> f32 {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.add_systems(Update, flight_dynamics);
        let mut aircraft = Aircraft::new(spec.clone());
        aircraft.velocity = Vec3::NEG_Z * speed;
        aircraft.throttle = 1.0;
        aircraft.wep = wep;
        let entity = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0)),
                aircraft,
                DamageModel::new(100.0),
                PlayerControlled,
            ))
            .id();
        let before = app.world().get::<Aircraft>(entity).unwrap().velocity.z;
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.02));
        app.update();
        let after = app.world().get::<Aircraft>(entity).unwrap().velocity.z;
        (before - after) / 0.02
    }

    #[test]
    fn wep_adds_thrust_on_engines_that_have_it() {
        let spec = corsair();
        assert!(spec.has_wep, "the Corsair should have WEP");
        let off = level_acceleration(&spec, 150.0, false);
        let on = level_acceleration(&spec, 150.0, true);
        assert!(
            on > off + 0.1,
            "WEP should add thrust ({on:.2} vs {off:.2} m/s^2)"
        );
    }

    #[test]
    fn wep_is_per_plane() {
        // All 5 WT-calibrated WWII fighters model their authentic WEP boost
        // (including Bf 109 G-6 MW-50 1.40x and A6M3 Sakae 21 1.118x).
        for name in [
            "F4U-4 Corsair",
            "Bf 109 G-6",
            "Spitfire F Mk IXc",
            "P-40E Warhawk",
            "A6M3 Zero",
        ] {
            assert!(spec_named(name).has_wep, "{name} should have WT WEP");
        }
    }

    #[test]
    fn wep_engages_only_at_full_throttle_and_on_wep_engines() {
        let (mut app, entity) = input_app(0.0);
        app.world_mut()
            .get_mut::<Aircraft>(entity)
            .unwrap()
            .throttle = 1.0;
        press_and_update(&mut app, KeyCode::ShiftLeft);
        assert!(
            app.world().get::<Aircraft>(entity).unwrap().wep,
            "WEP should engage at full throttle with Shift held"
        );

        let (mut app, entity) = input_app(0.0);
        app.world_mut()
            .get_mut::<Aircraft>(entity)
            .unwrap()
            .throttle = 0.8;
        press_and_update(&mut app, KeyCode::ShiftLeft);
        assert!(
            !app.world().get::<Aircraft>(entity).unwrap().wep,
            "WEP needs full throttle"
        );

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<MouseAim>()
            .init_resource::<crate::menu::GameMenu>()
            .init_resource::<crate::camera::FreeLook>()
            .init_resource::<crate::camera::ZoomState>()
            .insert_resource(Bindings::from_config(&Keybinds::default()))
            .add_systems(Update, read_player_input);
        let mut no_wep_spec = corsair();
        no_wep_spec.has_wep = false;
        let mut aircraft = Aircraft::new(no_wep_spec);
        aircraft.throttle = 1.0;
        let entity = app
            .world_mut()
            .spawn((Transform::default(), aircraft, PlayerControlled))
            .id();
        press_and_update(&mut app, KeyCode::ShiftLeft);
        assert!(
            !app.world().get::<Aircraft>(entity).unwrap().wep,
            "non-WEP engines must not engage WEP"
        );
    }

    #[test]
    fn asymmetric_wing_damage_rolls_toward_damaged_wing() {
        let mut tf = Transform::from_translation(Vec3::new(0.0, 1500.0, 0.0));
        let mut ac = Aircraft::new(spec_named("P-40E Warhawk"));
        ac.velocity = Vec3::NEG_Z * 120.0;
        ac.throttle = 0.8;
        let mut dmg = DamageModel::new(100.0);
        dmg.apply_damage(AircraftPart::LeftWing, 80.0);
        for _ in 0..25 {
            step_aircraft_physics(&mut tf, &mut ac, &mut dmg, 0.0, 0.02);
        }
        // Positive angular_velocity.z = left wing dropping (rolling left).
        assert!(
            ac.angular_velocity.z > 0.25,
            "damaged left wing must induce left roll, got wz={:.3}",
            ac.angular_velocity.z
        );
    }

    #[test]
    fn all_five_wt_fighters_have_distinct_authentic_envelopes() {
        let max_speed_kmh = |name: &str, alt: f32| {
            let spec = spec_named(name);
            let ar = spec.wing_span * spec.wing_span / spec.wing_area;
            let (rho, _, a) = isa_atmosphere(alt);
            let (mut lo, mut hi) = (60.0_f32, 260.0_f32);
            for _ in 0..30 {
                let v = 0.5 * (lo + hi);
                let pf = engine_power_factor_at(alt, v, true, &spec);
                let p = spec.max_power * pf * if spec.has_wep { spec.wep_multiplier } else { 1.0 };
                let t = (spec.prop_efficiency * p / v.max(25.0)).min(spec.static_thrust);
                let q = 0.5 * rho * v * v;
                let cl = (spec.mass * 9.81 / (q * spec.wing_area)).min(spec.cl_max);
                let cdi = cl * cl / (PI * spec.oswald * ar);
                let mach = v / a;
                let cdm = if mach > spec.mach_crit {
                    (mach - spec.mach_crit).powi(2) * 6.0
                } else {
                    0.0
                };
                let drag = q * spec.wing_area * (spec.cd0 + cdi + cdm);
                if t >= drag {
                    lo = v;
                } else {
                    hi = v;
                }
            }
            lo * 3.6
        };

        let f4u_sl = max_speed_kmh("F4U-4 Corsair", 0.0);
        let bf109_sl = max_speed_kmh("Bf 109 G-6", 0.0);
        let spit_sl = max_speed_kmh("Spitfire F Mk IXc", 0.0);
        let p40_sl = max_speed_kmh("P-40E Warhawk", 0.0);
        let zero_sl = max_speed_kmh("A6M3 Zero", 0.0);
        assert!((590.0..=625.0).contains(&f4u_sl), "F4U-4 SL={f4u_sl:.1}");
        assert!((555.0..=580.0).contains(&bf109_sl), "Bf 109 G-6 SL={bf109_sl:.1}");
        assert!((545.0..=575.0).contains(&spit_sl), "Spitfire IX SL={spit_sl:.1}");
        assert!((515.0..=535.0).contains(&p40_sl), "P-40E SL={p40_sl:.1}");
        assert!((460.0..=485.0).contains(&zero_sl), "A6M3 Zero SL={zero_sl:.1}");
        assert!(f4u_sl > bf109_sl && bf109_sl > p40_sl && p40_sl > zero_sl);

        let f4u_6k = max_speed_kmh("F4U-4 Corsair", 6000.0);
        let bf109_5k = max_speed_kmh("Bf 109 G-6", 5000.0);
        let spit_6k = max_speed_kmh("Spitfire F Mk IXc", 6000.0);
        let zero_6k = max_speed_kmh("A6M3 Zero", 6000.0);
        assert!((705.0..=745.0).contains(&f4u_6k), "F4U-4 6km={f4u_6k:.1}");
        assert!((655.0..=685.0).contains(&bf109_5k), "Bf 109 5km={bf109_5k:.1}");
        assert!((650.0..=680.0).contains(&spit_6k), "Spitfire 6km={spit_6k:.1}");
        assert!((540.0..=568.0).contains(&zero_6k), "A6M3 6km={zero_6k:.1}");
    }

    #[test]
    fn gear_toggles_with_the_key() {
        let (mut app, entity) = input_app(0.0);
        assert!(!app.world().get::<Aircraft>(entity).unwrap().gear_down);
        press_and_update(&mut app, KeyCode::KeyG);
        assert!(
            app.world().get::<Aircraft>(entity).unwrap().gear_down,
            "G should lower the gear"
        );
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.release(KeyCode::KeyG);
            keys.clear();
            keys.press(KeyCode::KeyG);
        }
        app.update();
        assert!(!app.world().get::<Aircraft>(entity).unwrap().gear_down);
    }

    #[test]
    fn runway_start_sits_on_the_ground() {
        let mut transform = Transform::IDENTITY;
        let mut aircraft = Aircraft::new(corsair());
        let mut damage = DamageModel::new(100.0);
        respawn_on_runway(&mut transform, &mut aircraft, &mut damage, 0.0);

        assert!(aircraft.gear_down && aircraft.gear_position > 0.99);
        assert!(aircraft.on_ground);
        assert_eq!(aircraft.velocity, Vec3::ZERO);
        let rest = BELLY_HEIGHT + WHEEL_HEIGHT;
        assert!((transform.translation.y - rest).abs() < 1e-3);
    }

    #[test]
    fn aircraft_can_take_off_from_the_runway() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.add_systems(Update, flight_dynamics);

        let mut aircraft = Aircraft::new(corsair());
        let mut transform = Transform::IDENTITY;
        let mut damage = DamageModel::new(100.0);
        respawn_on_runway(&mut transform, &mut aircraft, &mut damage, 0.0);
        aircraft.throttle = 1.0;
        let entity = app
            .world_mut()
            .spawn((transform, aircraft, damage, PlayerControlled))
            .id();

        let mut lifted_off = false;
        for _ in 0..2500 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(0.02));
            app.world_mut()
                .get_mut::<Aircraft>(entity)
                .unwrap()
                .controls
                .pitch = 0.6;
            app.update();
            let ac = app.world().get::<Aircraft>(entity).unwrap();
            let y = app.world().get::<Transform>(entity).unwrap().translation.y;
            if !ac.on_ground && y > BELLY_HEIGHT + WHEEL_HEIGHT + 2.0 {
                lifted_off = true;
                break;
            }
        }
        assert!(lifted_off, "the aircraft should accelerate and lift off");
    }

    fn land_at(vertical_speed: f32) -> f32 {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.add_systems(Update, flight_dynamics);

        let mut aircraft = Aircraft::new(corsair());
        aircraft.gear_down = true;
        aircraft.gear_position = 1.0;
        aircraft.velocity = Vec3::new(0.0, -vertical_speed, -70.0);
        let rest = BELLY_HEIGHT + WHEEL_HEIGHT;
        let entity = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, rest - 0.01, 0.0)),
                aircraft,
                DamageModel::new(100.0),
                PlayerControlled,
            ))
            .id();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.02));
        app.update();
        app.world()
            .get::<DamageModel>(entity)
            .unwrap()
            .integrity(AircraftPart::Fuselage)
    }

    #[test]
    fn a_gentle_landing_is_safe_and_a_hard_one_is_not() {
        assert_eq!(
            land_at(1.5),
            1.0,
            "a gentle touchdown should not damage the plane"
        );
        let hard = land_at(12.0);
        assert!(
            hard < 1.0,
            "a hard touchdown should damage the plane (integrity {hard:.2})"
        );
    }

    #[test]
    fn the_instructor_trims_to_hold_the_flight_path() {
        let (mut app, entity) = flight_app_with(corsair(), 150.0);
        app.world_mut()
            .get_mut::<Aircraft>(entity)
            .unwrap()
            .throttle = 0.8;

        run_frames(&mut app, 400);

        let y = app.world().get::<Transform>(entity).unwrap().translation.y;
        assert!(
            (y - 1000.0).abs() < 60.0,
            "the instructor should hold the altitude, but it drifted to {y:.0} m"
        );
    }

    #[test]
    fn the_instructor_turns_onto_the_aim_direction() {
        let (mut app, entity) = flight_app_with(corsair(), 150.0);
        let target = Quat::from_rotation_y(-0.5) * Vec3::NEG_Z;
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engage_along(target);
            aim.still = 0.0;
        }

        run_frames(&mut app, 300);

        let rotation = app.world().get::<Transform>(entity).unwrap().rotation;
        let nose = rotation * Vec3::NEG_Z;
        let error = nose.angle_between(target).to_degrees();
        assert!(
            error < 3.0,
            "the nose should turn tightly onto the aim direction, but it is {error:.1} deg off"
        );

        let mut peak = 0.0f32;
        for _ in 0..120 {
            run_frames(&mut app, 1);
            let controls = app.world().get::<Aircraft>(entity).unwrap().controls;
            peak = peak
                .max(controls.pitch.abs())
                .max(controls.roll.abs())
                .max(controls.yaw.abs());
        }
        assert!(
            peak < 0.4,
            "the instructor should settle cleanly on target, but controls peaked at {peak:.2}"
        );
    }

    #[test]
    fn manual_inputs_override_the_instructor() {
        let (mut app, entity) = input_app(0.0);
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engage_along(Quat::from_rotation_x(0.5) * Vec3::NEG_Z);
        }
        app.update();
        assert!(
            app.world().get::<Aircraft>(entity).unwrap().controls.pitch > 0.0,
            "the instructor should pull up toward the aim"
        );
        press_and_update(&mut app, KeyCode::KeyW);
        assert!(
            app.world().get::<Aircraft>(entity).unwrap().controls.pitch < 0.0,
            "manual pitch-down should override the aim"
        );

        let (mut app, entity) = input_app(0.0);
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engage_along(Quat::from_rotation_y(-0.4) * Vec3::NEG_Z);
        }
        app.update();
        assert!(
            app.world().get::<Aircraft>(entity).unwrap().controls.yaw > 0.0,
            "the instructor should yaw toward the aim"
        );
        press_and_update(&mut app, KeyCode::KeyQ);
        assert!(
            app.world().get::<Aircraft>(entity).unwrap().controls.yaw < 0.0,
            "manual yaw-left should override the aim"
        );
    }

    #[test]
    fn zooming_reduces_the_aim_sensitivity() {
        let aim_after_mouse_move = |zoom_amount: f32| -> Vec3 {
            let (mut app, _entity) = input_app(0.0);
            app.world_mut()
                .resource_mut::<crate::camera::ZoomState>()
                .amount = zoom_amount;
            app.world_mut()
                .resource_mut::<AccumulatedMouseMotion>()
                .delta = Vec2::new(100.0, 0.0);
            app.update();
            app.world().resource::<MouseAim>().target
        };

        let normal = aim_after_mouse_move(0.0);
        let zoomed = aim_after_mouse_move(1.0);
        assert!(
            zoomed.x.abs() < normal.x.abs(),
            "zoom should reduce the aim sensitivity ({zoomed:?} vs {normal:?})"
        );
    }

    fn full_flight_camera_app(spec: AircraftSpec, speed: f32) -> (App, Entity, Entity) {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<MouseAim>()
            .init_resource::<crate::menu::GameMenu>()
            .init_resource::<crate::camera::FreeLook>()
            .init_resource::<crate::camera::ZoomState>()
            .insert_resource(Bindings::from_config(&Keybinds::default()))
            .add_systems(
                Update,
                (
                    crate::camera::free_look_input,
                    read_player_input,
                    flight_dynamics,
                    crate::camera::chase_camera,
                )
                    .chain(),
            );

        let mut aircraft = Aircraft::new(spec);
        aircraft.velocity = Vec3::NEG_Z * speed;
        aircraft.throttle = 0.9;
        let plane = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, 1500.0, 0.0)),
                aircraft,
                DamageModel::new(100.0),
                PlayerControlled,
            ))
            .id();
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                Projection::Perspective(PerspectiveProjection::default()),
                crate::camera::ChaseCamera,
            ))
            .id();
        app.world_mut()
            .resource_mut::<MouseAim>()
            .engage_along(Vec3::NEG_Z);
        (app, plane, camera)
    }

    /// Regression test: holding C to look 180° backwards and releasing C while the
    /// mouse is still moving / recentering during the camera return must NOT yank
    /// `MouseAim` off course or make the aircraft roll/pitch strangely.
    #[test]
    fn releasing_rear_free_look_keeps_aircraft_steady_through_return_and_unlocks_cleanly() {
        let (mut app, plane, camera) = full_flight_camera_app(spec_named("P-40E Warhawk"), 120.0);

        // Hold C and sweep mouse ~180° to look directly behind the aircraft.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyC);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(1310.0, 0.0);
        run_frames(&mut app, 1);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::ZERO;
        run_frames(&mut app, 10);

        let cam_rear = app.world().get::<Transform>(camera).unwrap().rotation * Vec3::NEG_Z;
        assert!(
            cam_rear.dot(Vec3::NEG_Z) < -0.9,
            "free-look should be facing backwards, got {cam_rear:?}"
        );

        // Release C while trailing mouse movement occurs for the first 3 frames (~60ms)
        // as the player's hand stops/recenters while the camera swings 180° back.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyC);
        for _ in 0..3 {
            app.world_mut()
                .resource_mut::<AccumulatedMouseMotion>()
                .delta = Vec2::new(-180.0, 40.0);
            run_frames(&mut app, 1);
        }
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::ZERO;
        run_frames(&mut app, 30);

        // MouseAim and aircraft nose must still be rock-steady along north (-Z),
        // with zero unintended roll or weird maneuvering.
        let aim_after = app.world().resource::<MouseAim>().target;
        assert!(
            aim_after.angle_between(Vec3::NEG_Z).to_degrees() < 0.5,
            "trailing mouse motion while returning from rear free-look corrupted MouseAim: {aim_after:?}"
        );
        let tf = app.world().get::<Transform>(plane).unwrap();
        let nose = tf.rotation * Vec3::NEG_Z;
        assert!(
            nose.angle_between(Vec3::NEG_Z).to_degrees() < 3.0,
            "aircraft should remain steady after releasing rear free-look, nose={nose:?}"
        );
        assert!(
            current_bank(tf.rotation).to_degrees().abs() < 3.0,
            "aircraft should not bank weirdly after releasing rear free-look, bank={:.1} deg",
            current_bank(tf.rotation).to_degrees()
        );

        // Once returned, normal mouse-aim must be unlocked and responsive again.
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(150.0, 0.0);
        run_frames(&mut app, 1);
        let aim_steered = app.world().resource::<MouseAim>().target;
        assert!(
            aim_steered.angle_between(Vec3::NEG_Z).to_degrees() > 10.0,
            "mouse aim should unlock promptly after free-look return finishes, got {aim_steered:?}"
        );
    }

    /// Regression test: when free-look is turned > 90° and the player pulls up with
    /// arrow keys (or S) and then releases free-look, both `MouseAim` and the camera
    /// must automatically return to the NEW nose position instead of the original nose.
    #[test]
    fn free_look_past_90_deg_with_pitch_key_recenters_camera_to_new_nose() {
        for pitch_key in [KeyCode::ArrowUp, KeyCode::KeyS] {
            let (mut app, plane, camera) =
                full_flight_camera_app(spec_named("P-40E Warhawk"), 130.0);

            // Hold C and rotate free-look ~130° behind right (> 90°).
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::KeyC);
            app.world_mut()
                .resource_mut::<AccumulatedMouseMotion>()
                .delta = Vec2::new(950.0, 0.0);
            run_frames(&mut app, 1);
            app.world_mut()
                .resource_mut::<AccumulatedMouseMotion>()
                .delta = Vec2::ZERO;

            // Bank right first, then pull up into a hard turn toward the rear-right
            // so the nose moves > 50° away from original -Z (and reduces the angle to
            // the free-look camera below 90° mid-turn to also verify the latch!).
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::KeyD);
            run_frames(&mut app, 22);
            {
                let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                keys.release(KeyCode::KeyD);
                keys.press(pitch_key);
            }
            run_frames(&mut app, 95);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .release(pitch_key);
            let new_nose = app.world().get::<Transform>(plane).unwrap().rotation * Vec3::NEG_Z;
            assert!(
                new_nose.angle_between(Vec3::NEG_Z).to_degrees() > 45.0,
                "pull-up turn should significantly change the nose heading, got {new_nose:?}"
            );

            // Release C: camera must return to the NEW nose, NOT original -Z, and the
            // aircraft must hold the new nose instead of flipping back toward -Z.
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .release(KeyCode::KeyC);
            run_frames(&mut app, 45);

            let cam_fwd = app.world().get::<Transform>(camera).unwrap().rotation * Vec3::NEG_Z;
            let final_nose = app.world().get::<Transform>(plane).unwrap().rotation * Vec3::NEG_Z;
            let err_to_new = cam_fwd.angle_between(new_nose).to_degrees();
            let err_to_old = cam_fwd.angle_between(Vec3::NEG_Z).to_degrees();
            assert!(
                err_to_new < 8.0 && err_to_old > 40.0,
                "key {pitch_key:?}: camera should recenter to new nose (err_new={err_to_new:.1} deg, err_old={err_to_old:.1} deg)"
            );
            assert!(
                final_nose.angle_between(new_nose).to_degrees() < 10.0,
                "key {pitch_key:?}: aircraft should stay on new heading instead of yanking back to old nose (err={:.1} deg)",
                final_nose.angle_between(new_nose).to_degrees()
            );
        }
    }

    /// Releasing C *before* releasing ArrowUp after a > 90° free-look pull-up must
    /// keep tracking the live nose while returning so the camera lands on the final nose.
    #[test]
    fn releasing_free_look_while_still_pulling_past_90_deg_lands_on_new_nose() {
        let (mut app, plane, camera) =
            full_flight_camera_app(spec_named("P-40E Warhawk"), 130.0);

        // Hold C and pan ~150° behind.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyC);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(1100.0, 0.0);
        run_frames(&mut app, 1);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::ZERO;

        // Pull straight up with ArrowUp for 0.7s, then release C while STILL holding ArrowUp
        // for another 0.3s, then release ArrowUp.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        run_frames(&mut app, 35);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyC);
        run_frames(&mut app, 15);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::ArrowUp);
        let new_nose = app.world().get::<Transform>(plane).unwrap().rotation * Vec3::NEG_Z;
        run_frames(&mut app, 35);

        let cam_fwd = app.world().get::<Transform>(camera).unwrap().rotation * Vec3::NEG_Z;
        assert!(
            cam_fwd.angle_between(new_nose).to_degrees() < 8.0,
            "camera should land on the final new nose (err={:.1} deg)",
            cam_fwd.angle_between(new_nose).to_degrees()
        );
    }

    /// Free-look turned <= 90° (side glance) with brief keyboard pull should still
    /// return to the original aim target when C is released.
    #[test]
    fn free_look_within_90_deg_preserves_original_aim_on_release() {
        let (mut app, _plane, camera) =
            full_flight_camera_app(spec_named("P-40E Warhawk"), 130.0);

        // Hold C and glance ~45° right (well within 90°).
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyC);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(320.0, 0.0);
        run_frames(&mut app, 1);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::ZERO;

        // Brief pull-up while keeping camera within 90° of nose and aim.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        run_frames(&mut app, 12);
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.release(KeyCode::ArrowUp);
            keys.release(KeyCode::KeyC);
        }
        run_frames(&mut app, 40);

        let cam_fwd = app.world().get::<Transform>(camera).unwrap().rotation * Vec3::NEG_Z;
        assert!(
            cam_fwd.angle_between(Vec3::NEG_Z).to_degrees() < 2.0,
            "glancing < 90° must return camera to original aim -Z, got {cam_fwd:?}"
        );
    }

    /// Regression test: rear-hemisphere MouseAim targets (150°..180° behind the nose)
    /// must command decisive positive-G turns rather than collapsing pitch to 0° via
    /// `asin()` or flip-flopping roll across the antipode.
    #[test]
    fn instructor_turns_cleanly_for_targets_150_to_180_degrees_behind() {
        for deg in [150.0_f32, 175.0, 180.0] {
            let (mut app, entity) = flight_app_with(spec_named("P-40E Warhawk"), 130.0);
            let target = Quat::from_rotation_y(-deg.to_radians()) * Vec3::NEG_Z;
            {
                let mut aim = app.world_mut().resource_mut::<MouseAim>();
                aim.engage_along(target);
                aim.still = 0.0;
            }

            // On the initial step at 180° behind, the instructor must immediately command
            // strong positive elevator (not ~0 as the old `asin(0)` bug produced).
            if (deg - 180.0).abs() < 0.1 {
                let (p, r, _) = aim_controls(Quat::IDENTITY, Vec3::ZERO, Vec3::ZERO, target, false, 0.5);
                assert!(
                    p > 0.85 && r.abs() < 0.2,
                    "dead-180° target must pull cleanly instead of zero-pitch/erratic-roll, got pitch={p:.2}, roll={r:.2}"
                );
            }

            // Simulate 8 seconds (400 frames): aircraft must turn decisively onto the rear target.
            run_frames(&mut app, 400);
            let nose = app.world().get::<Transform>(entity).unwrap().rotation * Vec3::NEG_Z;
            let err = nose.angle_between(target).to_degrees();
            assert!(
                err < 10.0,
                "target {deg}° behind should turn cleanly onto aim within 8s, remaining err={err:.1}°"
            );
        }
    }
}
