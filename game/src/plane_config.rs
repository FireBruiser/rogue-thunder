//! Plane definitions.
//!
//! A plane is a directory on the server (`planes/<id>/plane.conf`) holding its
//! flight-model configuration and its (procedural) model parameters. The same
//! `key = value` format with `[gun N]` sections is used by the client's built-in
//! defaults, so a server can add planes just by dropping in new directories and
//! clients pick them up on connect.
//!
//! Units are SI: metres, kilograms, newtons, watts, seconds, radians.

use core::fmt::Write;

use crate::solid::{BoolOp, Primitive, Shape, Solid};

/// One gun group.
#[derive(Clone, Debug, PartialEq)]
pub struct GunConfig {
    pub name: String,
    pub caliber_mm: f32,
    pub rounds_per_second: f32,
    pub muzzle_velocity: f32,
    pub damage: f32,
    pub spread: f32,
    pub muzzles: Vec<[f32; 3]>,
    pub ammo: u32,
}

impl Default for GunConfig {
    fn default() -> Self {
        Self {
            name: "Gun".to_string(),
            caliber_mm: 12.7,
            rounds_per_second: 10.0,
            muzzle_velocity: 800.0,
            damage: 4.0,
            spread: 0.003,
            muzzles: Vec::new(),
            ammo: 500,
        }
    }
}

/// A complete plane definition.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaneConfig {
    /// Directory id.
    pub id: String,
    /// Display name (also the id used on the wire).
    pub name: String,
    /// True for turbojet / turbofan / rocket aircraft (direct thrust + supersonic wave-drag model).
    pub is_jet: bool,

    // --- Flight model ---
    pub mass: f32,
    pub wing_area: f32,
    pub wing_span: f32,
    pub max_power: f32,
    pub static_thrust: f32,
    pub prop_efficiency: f32,
    /// Whether this engine has war emergency power (water injection / boost).
    pub has_wep: bool,
    /// Extra power factor while WEP is engaged.
    pub wep_multiplier: f32,
    /// Manifold pressure ratio for WEP vs 100% military (lowers WEP critical altitude).
    pub wep_manifold_ratio: f32,
    /// WT `SpeedManifoldMultiplier`: ram-air intake pressure boost factor.
    pub ram_air_factor: f32,
    /// Piston engine mechanical friction fraction (Gagg-Farrar altitude power curve).
    pub engine_friction: f32,
    pub critical_altitude: f32,
    pub altitude_power_falloff: f32,
    /// Zero-fuselage-AoA lift coefficient (airfoil camber + wing incidence).
    pub cl0: f32,
    pub cl_slope: f32,
    pub cl_max: f32,
    /// Negative critical lift coefficient (asymmetric airfoil, WT `ClCritLow`).
    pub cl_min: f32,
    pub stall_aoa: f32,
    /// Negative stall AoA magnitude in radians (WT `alphaCritLow`).
    pub stall_aoa_neg: f32,
    pub cd0: f32,
    pub oswald: f32,
    pub cl_flap: f32,
    pub cd_flap: f32,
    /// Critical Mach number where transonic drag rise and compressibility start.
    pub mach_crit: f32,
    pub trim_alpha: f32,
    pub pitch_rate: f32,
    pub yaw_rate: f32,
    pub roll_rate: f32,
    pub pitch_stability: f32,
    pub yaw_stability: f32,
    pub control_ref_speed: f32,
    /// Per-axis WT control stiffening onset IAS (m/s) & power-loss exponents.
    pub aileron_effective_speed: f32,
    pub aileron_power_loss: f32,
    pub elevator_effective_speed: f32,
    pub elevator_power_loss: f32,
    pub rudder_effective_speed: f32,
    pub rudder_power_loss: f32,
    /// Control surface deflection slew rate in 1/s (WT `Aileron/Elevator/RudderMaxDv`).
    pub control_slew_rate: f32,
    pub responsiveness: f32,
    pub pitch_damping: f32,
    pub yaw_damping: f32,
    pub roll_damping: f32,
    pub cruise_speed: f32,
    pub stiffening_onset_ias: f32,
    pub stiffening_mach: f32,
    pub max_ias: f32,
    pub g_limit: f32,
    pub prop_torque: f32,
    pub flap_speed_limits: [f32; 3],
    pub max_health: f32,

    // --- Model (procedural; `model` overrides it with a glTF/GLB file) ---
    pub body_color: [f32; 3],
    pub length: f32,
    pub wing_chord: f32,
    pub tail_span: f32,
    /// Optional glTF/GLB model (an asset path) that replaces the procedural mesh.
    pub model: Option<String>,
    /// A boolean-modelled mesh (union / subtract / intersect primitives). When
    /// non-empty it replaces both the procedural mesh and `model`.
    pub solid: Solid,

    // --- Armament ---
    pub guns: Vec<GunConfig>,
}

impl Default for PlaneConfig {
    fn default() -> Self {
        Self {
            id: "plane".to_string(),
            name: "Plane".to_string(),
            is_jet: false,
            mass: 3_000.0,
            wing_area: 20.0,
            wing_span: 10.0,
            max_power: 1_000_000.0,
            static_thrust: 12_000.0,
            prop_efficiency: 0.8,
            has_wep: false,
            wep_multiplier: 1.1,
            wep_manifold_ratio: 1.12,
            ram_air_factor: 0.40,
            engine_friction: 0.15,
            critical_altitude: 6_000.0,
            altitude_power_falloff: 5_000.0,
            cl0: 0.15,
            cl_slope: 4.5,
            cl_max: 1.4,
            cl_min: -0.95,
            stall_aoa: 0.28,
            stall_aoa_neg: 0.26,
            cd0: 0.022,
            oswald: 0.8,
            cl_flap: 0.5,
            cd_flap: 0.08,
            mach_crit: 0.65,
            trim_alpha: 0.0,
            pitch_rate: 1.2,
            yaw_rate: 0.5,
            roll_rate: 1.2,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 120.0,
            aileron_effective_speed: 125.0,
            aileron_power_loss: 2.8,
            elevator_effective_speed: 120.0,
            elevator_power_loss: 2.0,
            rudder_effective_speed: 65.0,
            rudder_power_loss: 2.2,
            control_slew_rate: 6.0,
            responsiveness: 6.5,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 150.0,
            stiffening_onset_ias: 150.0,
            stiffening_mach: 0.78,
            max_ias: 220.0,
            g_limit: 11.0,
            prop_torque: 0.35,
            flap_speed_limits: [100.0, 90.0, 75.0],
            max_health: 100.0,
            body_color: [0.4, 0.45, 0.4],
            length: 9.5,
            wing_chord: 2.0,
            tail_span: 3.4,
            model: None,
            solid: Solid::default(),
            guns: vec![GunConfig::default()],
        }
    }
}

fn parse_f32(text: &str) -> Option<f32> {
    text.trim().parse().ok()
}

/// Parse a boolean config value (`true`/`false`, `1`/`0`, `yes`/`no`, `on`/`off`).
fn parse_bool(text: &str) -> Option<bool> {
    match text.trim().to_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn parse_vec3(text: &str) -> Option<[f32; 3]> {
    let parts: Vec<f32> = text
        .split_whitespace()
        .filter_map(|p| p.parse().ok())
        .collect();
    if parts.len() == 3 {
        Some([parts[0], parts[1], parts[2]])
    } else {
        None
    }
}

impl PlaneConfig {
    /// Parse a `plane.conf` file. Unknown keys are ignored; missing keys keep
    /// their defaults.
    pub fn parse(id: &str, text: &str) -> Self {
        let mut plane = PlaneConfig {
            id: id.to_string(),
            ..Default::default()
        };
        let mut current_gun: Option<usize> = None;
        let mut current_part: Option<Shape> = None;

        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            // Section header: `[gun N]` or `[part]`.
            if let Some(inner) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                // Leaving a part: commit it.
                if let Some(part) = current_part.take() {
                    plane.solid.parts.push(part);
                }
                if let Some(rest) = inner.trim().strip_prefix("gun") {
                    let index: usize = rest.trim().parse().unwrap_or(plane.guns.len());
                    while plane.guns.len() <= index {
                        plane.guns.push(GunConfig::default());
                    }
                    current_gun = Some(index);
                } else if inner.trim().eq_ignore_ascii_case("part") {
                    current_gun = None;
                    current_part = Some(Shape::new(Primitive::default(), [0.0; 3], [1.0; 3]));
                }
                continue;
            }

            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();

            if let Some(part) = current_part.as_mut() {
                match key {
                    "shape" => {
                        if let Some(primitive) = Primitive::parse(value) {
                            part.primitive = primitive;
                        }
                    }
                    "op" => {
                        if let Some(op) = BoolOp::parse(value) {
                            part.op = op;
                        }
                    }
                    "position" => {
                        if let Some(v) = parse_vec3(value) {
                            part.position = v;
                        }
                    }
                    "rotation" => {
                        if let Some(v) = parse_vec3(value) {
                            part.rotation = v;
                        }
                    }
                    "scale" => {
                        if let Some(v) = parse_vec3(value) {
                            part.scale = v;
                        }
                    }
                    _ => {}
                }
                continue;
            }

            if let Some(index) = current_gun {
                let gun = &mut plane.guns[index];
                match key {
                    "name" => gun.name = value.to_string(),
                    "caliber_mm" => gun.caliber_mm = parse_f32(value).unwrap_or(gun.caliber_mm),
                    "rounds_per_second" => {
                        gun.rounds_per_second = parse_f32(value).unwrap_or(gun.rounds_per_second)
                    }
                    "muzzle_velocity" => {
                        gun.muzzle_velocity = parse_f32(value).unwrap_or(gun.muzzle_velocity)
                    }
                    "damage" => gun.damage = parse_f32(value).unwrap_or(gun.damage),
                    "spread" => gun.spread = parse_f32(value).unwrap_or(gun.spread),
                    "ammo" => gun.ammo = value.parse().unwrap_or(gun.ammo),
                    "muzzle" => {
                        if let Some(muzzle) = parse_vec3(value) {
                            gun.muzzles.push(muzzle);
                        }
                    }
                    _ => {}
                }
                continue;
            }

            match key {
                "name" => plane.name = value.to_string(),
                "is_jet" => plane.is_jet = parse_bool(value).unwrap_or(plane.is_jet),
                "mass" => plane.mass = parse_f32(value).unwrap_or(plane.mass),
                "wing_area" => plane.wing_area = parse_f32(value).unwrap_or(plane.wing_area),
                "wing_span" => plane.wing_span = parse_f32(value).unwrap_or(plane.wing_span),
                "max_power" => plane.max_power = parse_f32(value).unwrap_or(plane.max_power),
                "static_thrust" => {
                    plane.static_thrust = parse_f32(value).unwrap_or(plane.static_thrust)
                }
                "prop_efficiency" => {
                    plane.prop_efficiency = parse_f32(value).unwrap_or(plane.prop_efficiency)
                }
                "wep_multiplier" => {
                    plane.wep_multiplier = parse_f32(value).unwrap_or(plane.wep_multiplier)
                }
                "wep_manifold_ratio" => {
                    plane.wep_manifold_ratio = parse_f32(value).unwrap_or(plane.wep_manifold_ratio)
                }
                "ram_air_factor" => {
                    plane.ram_air_factor = parse_f32(value).unwrap_or(plane.ram_air_factor)
                }
                "engine_friction" => {
                    plane.engine_friction = parse_f32(value).unwrap_or(plane.engine_friction)
                }
                "has_wep" => plane.has_wep = parse_bool(value).unwrap_or(plane.has_wep),
                "critical_altitude" => {
                    plane.critical_altitude = parse_f32(value).unwrap_or(plane.critical_altitude)
                }
                "altitude_power_falloff" => {
                    plane.altitude_power_falloff =
                        parse_f32(value).unwrap_or(plane.altitude_power_falloff)
                }
                "cl0" => plane.cl0 = parse_f32(value).unwrap_or(plane.cl0),
                "cl_slope" => plane.cl_slope = parse_f32(value).unwrap_or(plane.cl_slope),
                "cl_max" => plane.cl_max = parse_f32(value).unwrap_or(plane.cl_max),
                "cl_min" => plane.cl_min = parse_f32(value).unwrap_or(plane.cl_min),
                "stall_aoa" => plane.stall_aoa = parse_f32(value).unwrap_or(plane.stall_aoa),
                "stall_aoa_neg" => {
                    plane.stall_aoa_neg = parse_f32(value).unwrap_or(plane.stall_aoa_neg)
                }
                "cd0" => plane.cd0 = parse_f32(value).unwrap_or(plane.cd0),
                "oswald" => plane.oswald = parse_f32(value).unwrap_or(plane.oswald),
                "cl_flap" => plane.cl_flap = parse_f32(value).unwrap_or(plane.cl_flap),
                "cd_flap" => plane.cd_flap = parse_f32(value).unwrap_or(plane.cd_flap),
                "mach_crit" => plane.mach_crit = parse_f32(value).unwrap_or(plane.mach_crit),
                "trim_alpha" => plane.trim_alpha = parse_f32(value).unwrap_or(plane.trim_alpha),
                "pitch_rate" => plane.pitch_rate = parse_f32(value).unwrap_or(plane.pitch_rate),
                "yaw_rate" => plane.yaw_rate = parse_f32(value).unwrap_or(plane.yaw_rate),
                "roll_rate" => plane.roll_rate = parse_f32(value).unwrap_or(plane.roll_rate),
                "pitch_stability" => {
                    plane.pitch_stability = parse_f32(value).unwrap_or(plane.pitch_stability)
                }
                "yaw_stability" => {
                    plane.yaw_stability = parse_f32(value).unwrap_or(plane.yaw_stability)
                }
                "control_ref_speed" => {
                    plane.control_ref_speed = parse_f32(value).unwrap_or(plane.control_ref_speed)
                }
                "aileron_effective_speed" => {
                    plane.aileron_effective_speed =
                        parse_f32(value).unwrap_or(plane.aileron_effective_speed)
                }
                "aileron_power_loss" => {
                    plane.aileron_power_loss = parse_f32(value).unwrap_or(plane.aileron_power_loss)
                }
                "elevator_effective_speed" => {
                    plane.elevator_effective_speed =
                        parse_f32(value).unwrap_or(plane.elevator_effective_speed)
                }
                "elevator_power_loss" => {
                    plane.elevator_power_loss =
                        parse_f32(value).unwrap_or(plane.elevator_power_loss)
                }
                "rudder_effective_speed" => {
                    plane.rudder_effective_speed =
                        parse_f32(value).unwrap_or(plane.rudder_effective_speed)
                }
                "rudder_power_loss" => {
                    plane.rudder_power_loss = parse_f32(value).unwrap_or(plane.rudder_power_loss)
                }
                "control_slew_rate" => {
                    plane.control_slew_rate = parse_f32(value).unwrap_or(plane.control_slew_rate)
                }
                "responsiveness" => {
                    plane.responsiveness = parse_f32(value).unwrap_or(plane.responsiveness)
                }
                "pitch_damping" => {
                    plane.pitch_damping = parse_f32(value).unwrap_or(plane.pitch_damping)
                }
                "yaw_damping" => plane.yaw_damping = parse_f32(value).unwrap_or(plane.yaw_damping),
                "roll_damping" => {
                    plane.roll_damping = parse_f32(value).unwrap_or(plane.roll_damping)
                }
                "cruise_speed" => {
                    plane.cruise_speed = parse_f32(value).unwrap_or(plane.cruise_speed)
                }
                "stiffening_onset_ias" => {
                    plane.stiffening_onset_ias =
                        parse_f32(value).unwrap_or(plane.stiffening_onset_ias)
                }
                "stiffening_mach" => {
                    plane.stiffening_mach = parse_f32(value).unwrap_or(plane.stiffening_mach)
                }
                "max_ias" => plane.max_ias = parse_f32(value).unwrap_or(plane.max_ias),
                "g_limit" => plane.g_limit = parse_f32(value).unwrap_or(plane.g_limit),
                "prop_torque" => plane.prop_torque = parse_f32(value).unwrap_or(plane.prop_torque),
                "flap_speed_limits" => {
                    if let Some(limits) = parse_vec3(value) {
                        plane.flap_speed_limits = limits;
                    }
                }
                "max_health" => plane.max_health = parse_f32(value).unwrap_or(plane.max_health),
                "body_color" => {
                    if let Some(color) = parse_vec3(value) {
                        plane.body_color = color;
                    }
                }
                "length" => plane.length = parse_f32(value).unwrap_or(plane.length),
                "wing_chord" => plane.wing_chord = parse_f32(value).unwrap_or(plane.wing_chord),
                "tail_span" => plane.tail_span = parse_f32(value).unwrap_or(plane.tail_span),
                "model" => plane.model = Some(value.to_string()),
                _ => {}
            }
        }
        if let Some(part) = current_part.take() {
            plane.solid.parts.push(part);
        }
        plane
    }

    /// Serialize back to the `plane.conf` format (used to ship the built-in
    /// defaults to the server repo).
    pub fn to_config_string(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# {} ({})", self.name, self.id);
        let _ = writeln!(out, "name = {}", self.name);
        if self.is_jet {
            let _ = writeln!(out, "is_jet = true");
        }
        let _ = writeln!(out, "mass = {}", self.mass);
        let _ = writeln!(out, "wing_area = {}", self.wing_area);
        let _ = writeln!(out, "wing_span = {}", self.wing_span);
        let _ = writeln!(out, "max_power = {}", self.max_power);
        let _ = writeln!(out, "static_thrust = {}", self.static_thrust);
        let _ = writeln!(out, "prop_efficiency = {}", self.prop_efficiency);
        let _ = writeln!(out, "has_wep = {}", self.has_wep);
        let _ = writeln!(out, "wep_multiplier = {}", self.wep_multiplier);
        let _ = writeln!(out, "wep_manifold_ratio = {}", self.wep_manifold_ratio);
        let _ = writeln!(out, "ram_air_factor = {}", self.ram_air_factor);
        let _ = writeln!(out, "engine_friction = {}", self.engine_friction);
        let _ = writeln!(out, "critical_altitude = {}", self.critical_altitude);
        let _ = writeln!(
            out,
            "altitude_power_falloff = {}",
            self.altitude_power_falloff
        );
        let _ = writeln!(out, "cl0 = {}", self.cl0);
        let _ = writeln!(out, "cl_slope = {}", self.cl_slope);
        let _ = writeln!(out, "cl_max = {}", self.cl_max);
        let _ = writeln!(out, "cl_min = {}", self.cl_min);
        let _ = writeln!(out, "stall_aoa = {}", self.stall_aoa);
        let _ = writeln!(out, "stall_aoa_neg = {}", self.stall_aoa_neg);
        let _ = writeln!(out, "cd0 = {}", self.cd0);
        let _ = writeln!(out, "oswald = {}", self.oswald);
        let _ = writeln!(out, "cl_flap = {}", self.cl_flap);
        let _ = writeln!(out, "cd_flap = {}", self.cd_flap);
        let _ = writeln!(out, "mach_crit = {}", self.mach_crit);
        let _ = writeln!(out, "trim_alpha = {}", self.trim_alpha);
        let _ = writeln!(out, "pitch_rate = {}", self.pitch_rate);
        let _ = writeln!(out, "yaw_rate = {}", self.yaw_rate);
        let _ = writeln!(out, "roll_rate = {}", self.roll_rate);
        let _ = writeln!(out, "pitch_stability = {}", self.pitch_stability);
        let _ = writeln!(out, "yaw_stability = {}", self.yaw_stability);
        let _ = writeln!(out, "control_ref_speed = {}", self.control_ref_speed);
        let _ = writeln!(
            out,
            "aileron_effective_speed = {}",
            self.aileron_effective_speed
        );
        let _ = writeln!(out, "aileron_power_loss = {}", self.aileron_power_loss);
        let _ = writeln!(
            out,
            "elevator_effective_speed = {}",
            self.elevator_effective_speed
        );
        let _ = writeln!(out, "elevator_power_loss = {}", self.elevator_power_loss);
        let _ = writeln!(
            out,
            "rudder_effective_speed = {}",
            self.rudder_effective_speed
        );
        let _ = writeln!(out, "rudder_power_loss = {}", self.rudder_power_loss);
        let _ = writeln!(out, "control_slew_rate = {}", self.control_slew_rate);
        let _ = writeln!(out, "responsiveness = {}", self.responsiveness);
        let _ = writeln!(out, "pitch_damping = {}", self.pitch_damping);
        let _ = writeln!(out, "yaw_damping = {}", self.yaw_damping);
        let _ = writeln!(out, "roll_damping = {}", self.roll_damping);
        let _ = writeln!(out, "cruise_speed = {}", self.cruise_speed);
        let _ = writeln!(out, "stiffening_onset_ias = {}", self.stiffening_onset_ias);
        let _ = writeln!(out, "stiffening_mach = {}", self.stiffening_mach);
        let _ = writeln!(out, "max_ias = {}", self.max_ias);
        let _ = writeln!(out, "g_limit = {}", self.g_limit);
        let _ = writeln!(out, "prop_torque = {}", self.prop_torque);
        let _ = writeln!(
            out,
            "flap_speed_limits = {} {} {}",
            self.flap_speed_limits[0], self.flap_speed_limits[1], self.flap_speed_limits[2]
        );
        let _ = writeln!(out, "max_health = {}", self.max_health);
        let _ = writeln!(out, "length = {}", self.length);
        let _ = writeln!(out, "wing_chord = {}", self.wing_chord);
        let _ = writeln!(out, "tail_span = {}", self.tail_span);
        if let Some(model) = &self.model {
            let _ = writeln!(out, "model = {model}");
        }
        let _ = writeln!(
            out,
            "body_color = {} {} {}",
            self.body_color[0], self.body_color[1], self.body_color[2]
        );
        for (index, gun) in self.guns.iter().enumerate() {
            let _ = writeln!(out, "\n[gun {index}]");
            let _ = writeln!(out, "name = {}", gun.name);
            let _ = writeln!(out, "caliber_mm = {}", gun.caliber_mm);
            let _ = writeln!(out, "rounds_per_second = {}", gun.rounds_per_second);
            let _ = writeln!(out, "muzzle_velocity = {}", gun.muzzle_velocity);
            let _ = writeln!(out, "damage = {}", gun.damage);
            let _ = writeln!(out, "spread = {}", gun.spread);
            let _ = writeln!(out, "ammo = {}", gun.ammo);
            for muzzle in &gun.muzzles {
                let _ = writeln!(out, "muzzle = {} {} {}", muzzle[0], muzzle[1], muzzle[2]);
            }
        }
        if !self.solid.is_empty() {
            out.push_str(&self.solid.to_config_string());
        }
        out
    }
}

/// The planes that ship with the game (used in single-player and as the
/// launcher's list). The server keeps its own copies under `planes/`.
/// Built-in default planes (51 authentic War Thunder 2.61.0.11 WWII prop fighters
/// across 5 nations spanning BR 1.3 through 6.7).
pub fn default_planes() -> Vec<PlaneConfig> {
    let base = vec![
        // War Thunder F4U-4 Corsair (Pratt & Whitney R-2800-18W, 2100 hp mil / 2472 hp WEP).
        // Calibrated from WT 2.61.0.11 `fm/f4u-4.blk` & `f4u-4.blk`:
        // combat mass ~5173 kg (50% fuel), wing 30.01 m^2, span 12.49 m,
        // Cl0=0.09, dCl=0.075/deg, alphaCrit=+18/-12 deg, ClCrit=+1.37/-0.72,
        // Oswald=0.88, Cd0=0.0157, Vne=885 km/h, AileronEff=450 km/h (1.5 loss),
        // 6x M2 Browning late .50 cal (2350 rds).
        PlaneConfig {
            id: "f4u-4-corsair".to_string(),
            name: "F4U-4 Corsair".to_string(),
            is_jet: false,
            mass: 5_173.0,
            wing_area: 30.01,
            wing_span: 12.49,
            max_power: 1_565_970.0,
            static_thrust: 24_500.0,
            prop_efficiency: 0.763,
            has_wep: true,
            wep_multiplier: 1.177,
            wep_manifold_ratio: 1.152,
            ram_air_factor: 0.433,
            engine_friction: 0.15,
            critical_altitude: 6_238.0,
            altitude_power_falloff: 6_000.0,
            cl0: 0.09,
            cl_slope: 4.297,
            cl_max: 1.37,
            cl_min: -0.72,
            stall_aoa: 18.0_f32.to_radians(),
            stall_aoa_neg: 12.0_f32.to_radians(),
            cd0: 0.0157,
            oswald: 0.88,
            cl_flap: 0.73,
            cd_flap: 0.113,
            mach_crit: 0.68,
            trim_alpha: 0.008,
            pitch_rate: 1.22,
            yaw_rate: 0.56,
            roll_rate: 2.15,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 118.0,
            aileron_effective_speed: 450.0 / 3.6,
            aileron_power_loss: 1.5,
            elevator_effective_speed: 450.0 / 3.6,
            elevator_power_loss: 2.0,
            rudder_effective_speed: 220.0 / 3.6,
            rudder_power_loss: 1.3,
            control_slew_rate: 6.0,
            responsiveness: 6.8,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 150.0,
            stiffening_onset_ias: 450.0 / 3.6,
            stiffening_mach: 0.80,
            max_ias: 885.0 / 3.6,
            g_limit: 11.5,
            prop_torque: 0.38,
            flap_speed_limits: [388.0 / 3.6, 330.0 / 3.6, 253.0 / 3.6],
            max_health: 100.0,
            body_color: [0.13, 0.19, 0.42],
            length: 10.33,
            wing_chord: 2.40,
            tail_span: 5.03,
            model: None,
            solid: Solid::default(),
            guns: vec![GunConfig {
                name: "M2 Browning".to_string(),
                caliber_mm: 12.7,
                rounds_per_second: 12.5,
                muzzle_velocity: 890.0,
                damage: 3.0,
                spread: 0.0034,
                muzzles: vec![
                    [-1.9, -0.05, -0.9],
                    [-2.7, -0.05, -0.9],
                    [-3.5, -0.05, -0.9],
                    [1.9, -0.05, -0.9],
                    [2.7, -0.05, -0.9],
                    [3.5, -0.05, -0.9],
                ],
                ammo: 2350,
            }],
        },
        // War Thunder Bf 109 G-6 (Daimler-Benz DB 605AM MW-50, 1260 hp mil / 1764 hp WEP).
        // Calibrated from WT 2.61.0.11 `fm/bf-109g-6.blk` & `performance/bf-109g-6.blk`:
        // combat mass ~3003 kg (50% fuel), wing 16.20 m^2, span 9.86 m,
        // Cl0=0.10, dCl=0.080/deg, alphaCrit=+17.2/-14 deg, ClCrit=+1.43/-0.90,
        // Oswald=0.75, Cd0=0.0241, Vne=790 km/h, VneMach=0.82 (0-9km max speed err <= 1.85%),
        // 1x 20mm MG 151/20 (200 rds) + 2x 13mm MG 131 (600 rds) nose-mounted.
        PlaneConfig {
            id: "bf-109-g6".to_string(),
            name: "Bf 109 G-6".to_string(),
            is_jet: false,
            mass: 3_003.0,
            wing_area: 16.20,
            wing_span: 9.86,
            max_power: 939_580.0,
            static_thrust: 17_000.0,
            prop_efficiency: 0.741,
            has_wep: true,
            wep_multiplier: 1.40,
            wep_manifold_ratio: 1.205,
            ram_air_factor: 0.658,
            engine_friction: 0.15,
            critical_altitude: 5_825.0,
            altitude_power_falloff: 5_000.0,
            cl0: 0.10,
            cl_slope: 4.584,
            cl_max: 1.43,
            cl_min: -0.90,
            stall_aoa: 17.2_f32.to_radians(),
            stall_aoa_neg: 14.0_f32.to_radians(),
            cd0: 0.0241,
            oswald: 0.75,
            cl_flap: 0.40,
            cd_flap: 0.068,
            mach_crit: 0.68,
            trim_alpha: 0.005,
            pitch_rate: 1.32,
            yaw_rate: 0.56,
            roll_rate: 1.48,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 112.0,
            aileron_effective_speed: 450.0 / 3.6,
            aileron_power_loss: 2.2,
            elevator_effective_speed: 450.0 / 3.6,
            elevator_power_loss: 2.45,
            rudder_effective_speed: 390.0 / 3.6,
            rudder_power_loss: 1.8,
            control_slew_rate: 6.0,
            responsiveness: 6.8,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 145.0,
            stiffening_onset_ias: 450.0 / 3.6,
            stiffening_mach: 0.82,
            max_ias: 790.0 / 3.6,
            g_limit: 12.5,
            prop_torque: 0.40,
            flap_speed_limits: [460.0 / 3.6, 380.0 / 3.6, 260.0 / 3.6],
            max_health: 100.0,
            body_color: [0.44, 0.46, 0.43],
            length: 9.16,
            wing_chord: 1.64,
            tail_span: 3.00,
            model: None,
            solid: Solid::default(),
            guns: vec![
                GunConfig {
                    name: "MG 151/20".to_string(),
                    caliber_mm: 20.0,
                    rounds_per_second: 11.7,
                    muzzle_velocity: 805.0,
                    damage: 13.5,
                    spread: 0.0028,
                    muzzles: vec![[0.0, -0.05, -4.15]],
                    ammo: 200,
                },
                GunConfig {
                    name: "MG 131".to_string(),
                    caliber_mm: 13.0,
                    rounds_per_second: 15.0,
                    muzzle_velocity: 750.0,
                    damage: 4.5,
                    spread: 0.0032,
                    muzzles: vec![[-0.35, 0.35, -3.4], [0.35, 0.35, -3.4]],
                    ammo: 600,
                },
            ],
        },
        // War Thunder Spitfire F Mk IXc (Rolls-Royce Merlin 61/66, 1330 hp mil / 1702 hp WEP).
        // Calibrated from WT 2.61.0.11 `fm/spitfire_ix.blk` & `performance/spitfire_ix.blk`:
        // combat mass ~3217 kg (50% fuel), elliptical wing 22.48 m^2, span 11.25 m,
        // Cl0=0.12, dCl=0.079/deg, alphaCrit=+17.2/-17 deg, ClCrit=+1.30/-0.86,
        // Oswald=0.90, Cd0=0.0191, Vne=774 km/h, VneMach=0.87 (0-9km max speed err <= 2.54%),
        // AileronEff=321 km/h (2.4 loss), 2x 20mm Hispano Mk II (270 rds) + 2x .50 cal (520 rds).
        PlaneConfig {
            id: "spitfire-f-mk-ixc".to_string(),
            name: "Spitfire F Mk IXc".to_string(),
            is_jet: false,
            mass: 3_217.0,
            wing_area: 22.48,
            wing_span: 11.25,
            max_power: 991_780.0,
            static_thrust: 18_000.0,
            prop_efficiency: 0.776,
            has_wep: true,
            wep_multiplier: 1.28,
            wep_manifold_ratio: 1.188,
            ram_air_factor: 0.595,
            engine_friction: 0.15,
            critical_altitude: 6_013.0,
            altitude_power_falloff: 6_000.0,
            cl0: 0.12,
            cl_slope: 4.526,
            cl_max: 1.30,
            cl_min: -0.86,
            stall_aoa: 17.2_f32.to_radians(),
            stall_aoa_neg: 17.0_f32.to_radians(),
            cd0: 0.0191,
            oswald: 0.90,
            cl_flap: 0.43,
            cd_flap: 0.070,
            mach_crit: 0.69,
            trim_alpha: 0.002,
            pitch_rate: 1.50,
            yaw_rate: 0.62,
            roll_rate: 1.72,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 102.0,
            aileron_effective_speed: 321.0 / 3.6,
            aileron_power_loss: 2.4,
            elevator_effective_speed: 350.0 / 3.6,
            elevator_power_loss: 2.5,
            rudder_effective_speed: 400.0 / 3.6,
            rudder_power_loss: 1.6,
            control_slew_rate: 6.0,
            responsiveness: 7.2,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 140.0,
            stiffening_onset_ias: 350.0 / 3.6,
            stiffening_mach: 0.87,
            max_ias: 774.0 / 3.6,
            g_limit: 10.5,
            prop_torque: 0.32,
            flap_speed_limits: [340.0 / 3.6, 290.0 / 3.6, 260.0 / 3.6],
            max_health: 100.0,
            body_color: [0.24, 0.30, 0.20],
            length: 9.12,
            wing_chord: 2.00,
            tail_span: 3.20,
            model: None,
            solid: Solid::default(),
            guns: vec![
                GunConfig {
                    name: "Hispano Mk II".to_string(),
                    caliber_mm: 20.0,
                    rounds_per_second: 10.0,
                    muzzle_velocity: 880.0,
                    damage: 13.0,
                    spread: 0.003,
                    muzzles: vec![[-2.1, -0.05, -1.0], [2.1, -0.05, -1.0]],
                    ammo: 270,
                },
                GunConfig {
                    name: "M2 Browning RAF".to_string(),
                    caliber_mm: 12.7,
                    rounds_per_second: 12.5,
                    muzzle_velocity: 870.0,
                    damage: 3.0,
                    spread: 0.0034,
                    muzzles: vec![[-2.8, -0.05, -1.0], [2.8, -0.05, -1.0]],
                    ammo: 520,
                },
            ],
        },
        // War Thunder P-40E Warhawk (Allison V-1710-39, 1150 hp mil / 1470 hp WEP).
        // Calibrated directly from WT 2.61.0.11 `p40e_fm.blk` and `performance/p-40e.blk`:
        // wing/fuselage/tail CdS -> Cd0=0.0211, Cl0+incidence -> cl0=0.22,
        // lineClCoeff=0.075/deg (4.297/rad), alphaCrit=+17.57/-15.0 deg,
        // ClCrit=+1.54/-0.90, Oswald=0.90, MachCrit1=0.68, MNE=0.78, VneControl=780 km/h,
        // per-axis EffectiveSpeed & PowerLoss (450/420/220 km/h; 3.2/2.0/2.2), MaxDv=6.0/s,
        // and ISA Gagg-Farrar supercharger + ram-air (hits WT 0-9km max speed within +-0.9%).
        PlaneConfig {
            id: "p-40e-warhawk".to_string(),
            name: "P-40E Warhawk".to_string(),
            is_jet: false,
            mass: 3_650.0,
            wing_area: 21.93,
            wing_span: 11.3665,
            max_power: 857_555.0,
            static_thrust: 18_500.0,
            prop_efficiency: 0.835,
            has_wep: true,
            wep_multiplier: 1.278,
            wep_manifold_ratio: 1.16,
            ram_air_factor: 0.40,
            engine_friction: 0.15,
            critical_altitude: 3_597.0,
            altitude_power_falloff: 11_000.0,
            cl0: 0.22,
            cl_slope: 4.297,
            cl_max: 1.54,
            cl_min: -0.90,
            stall_aoa: 17.57_f32.to_radians(),
            stall_aoa_neg: 15.0_f32.to_radians(),
            cd0: 0.0211,
            oswald: 0.90,
            cl_flap: 0.62,
            cd_flap: 0.091,
            mach_crit: 0.68,
            trim_alpha: 0.0,
            pitch_rate: 1.35,
            yaw_rate: 0.60,
            roll_rate: 1.85,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 105.0,
            aileron_effective_speed: 450.0 / 3.6,
            aileron_power_loss: 3.2,
            elevator_effective_speed: 420.0 / 3.6,
            elevator_power_loss: 2.0,
            rudder_effective_speed: 220.0 / 3.6,
            rudder_power_loss: 2.2,
            control_slew_rate: 6.0,
            responsiveness: 7.0,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 120.0,
            stiffening_onset_ias: 420.0 / 3.6,
            stiffening_mach: 0.78,
            max_ias: 780.0 / 3.6,
            g_limit: 10.5,
            prop_torque: 0.35,
            flap_speed_limits: [445.0 / 3.6, 345.0 / 3.6, 245.0 / 3.6],
            max_health: 100.0,
            body_color: [0.42, 0.38, 0.27],
            length: 9.665,
            wing_chord: 1.93,
            tail_span: 3.76,
            model: None,
            solid: Solid::default(),
            guns: vec![GunConfig {
                name: "M2 Browning".to_string(),
                caliber_mm: 12.7,
                rounds_per_second: 12.5,
                muzzle_velocity: 870.0,
                damage: 3.0,
                spread: 0.0035,
                muzzles: vec![
                    [-1.9, -0.05, -0.8],
                    [-2.6, -0.05, -0.8],
                    [-3.3, -0.05, -0.8],
                    [1.9, -0.05, -0.8],
                    [2.6, -0.05, -0.8],
                    [3.3, -0.05, -0.8],
                ],
                ammo: 1686,
            }],
        },
        // War Thunder A6M3 Zero (Nakajima Sakae 21, 1015 hp mil / 1135 hp WEP).
        // Calibrated from WT 2.61.0.11 `fm/a6m3_zero.blk` & `performance/a6m3_zero.blk`:
        // combat mass ~2423 kg (ultra-light 108 kg/m^2 wing loading!), wing 22.40 m^2, span 11.0 m,
        // Cl0=0.15, dCl=0.076/deg, alphaCrit=+17/-14.5 deg, ClCrit=+1.30/-0.91,
        // Oswald=0.75, Cd0=0.0206, Vne=660 km/h, AileronEff=280 km/h (2.5 loss -> famous high-speed roll lock),
        // 2x 20mm Type 99 Mk 2 (200 rds) + 2x 7.7mm Type 97 (1400 rds).
        PlaneConfig {
            id: "a6m3-zero".to_string(),
            name: "A6M3 Zero".to_string(),
            is_jet: false,
            mass: 2_423.0,
            wing_area: 22.40,
            wing_span: 11.00,
            max_power: 756_885.0,
            static_thrust: 14_500.0,
            prop_efficiency: 0.782,
            has_wep: true,
            wep_multiplier: 1.118,
            wep_manifold_ratio: 1.133,
            ram_air_factor: 0.583,
            engine_friction: 0.15,
            critical_altitude: 5_488.0,
            altitude_power_falloff: 5_500.0,
            cl0: 0.15,
            cl_slope: 4.354,
            cl_max: 1.30,
            cl_min: -0.91,
            stall_aoa: 17.0_f32.to_radians(),
            stall_aoa_neg: 14.5_f32.to_radians(),
            cd0: 0.0206,
            oswald: 0.75,
            cl_flap: 0.46,
            cd_flap: 0.155,
            mach_crit: 0.665,
            trim_alpha: 0.004,
            pitch_rate: 1.62,
            yaw_rate: 0.66,
            roll_rate: 1.78,
            pitch_stability: 2.1,
            yaw_stability: 2.9,
            control_ref_speed: 82.0,
            aileron_effective_speed: 280.0 / 3.6,
            aileron_power_loss: 2.5,
            elevator_effective_speed: 410.0 / 3.6,
            elevator_power_loss: 2.0,
            rudder_effective_speed: 420.0 / 3.6,
            rudder_power_loss: 2.0,
            control_slew_rate: 6.5,
            responsiveness: 7.6,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 108.0,
            stiffening_onset_ias: 280.0 / 3.6,
            stiffening_mach: 0.75,
            max_ias: 660.0 / 3.6,
            g_limit: 9.5,
            prop_torque: 0.28,
            flap_speed_limits: [420.0 / 3.6, 310.0 / 3.6, 220.0 / 3.6],
            max_health: 85.0,
            body_color: [0.68, 0.71, 0.66],
            length: 9.05,
            wing_chord: 2.04,
            tail_span: 4.70,
            model: None,
            solid: Solid::default(),
            guns: vec![
                GunConfig {
                    name: "Type 99 Mk 2".to_string(),
                    caliber_mm: 20.0,
                    rounds_per_second: 8.3,
                    muzzle_velocity: 750.0,
                    damage: 13.0,
                    spread: 0.0036,
                    muzzles: vec![[-1.8, -0.05, -0.9], [1.8, -0.05, -0.9]],
                    ammo: 200,
                },
                GunConfig {
                    name: "Type 97".to_string(),
                    caliber_mm: 7.7,
                    rounds_per_second: 15.0,
                    muzzle_velocity: 750.0,
                    damage: 1.6,
                    spread: 0.0038,
                    muzzles: vec![[-0.32, 0.32, -3.1], [0.32, 0.32, -3.1]],
                    ammo: 1400,
                },
            ],
        },
        // ====================================================================
        // RANK I STARTER PROPS (BR 1.3 - 2.3) 鈥?Calibrated from WT 2.61.0.11
        // ====================================================================
        // P-36A Hawk (BR 1.3, P&W R-1830-13, 1025 hp mil / 1190 hp WEP).
        PlaneConfig {
            id: "p-36a-hawk".to_string(),
            name: "P-36A Hawk".to_string(),
            is_jet: false,
            mass: 2_340.0,
            wing_area: 21.93,
            wing_span: 11.38,
            max_power: 764_340.0,
            static_thrust: 14_800.0,
            prop_efficiency: 0.785,
            has_wep: true,
            wep_multiplier: 1.161,
            wep_manifold_ratio: 1.12,
            ram_air_factor: 0.38,
            engine_friction: 0.15,
            critical_altitude: 2_350.0,
            altitude_power_falloff: 7_500.0,
            cl0: 0.13,
            cl_slope: 4.297,
            cl_max: 1.43,
            cl_min: -0.90,
            stall_aoa: 17.57_f32.to_radians(),
            stall_aoa_neg: 17.7_f32.to_radians(),
            cd0: 0.0258,
            oswald: 0.88,
            cl_flap: 0.56,
            cd_flap: 0.088,
            mach_crit: 0.64,
            trim_alpha: 0.004,
            pitch_rate: 1.46,
            yaw_rate: 0.62,
            roll_rate: 1.72,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 88.0,
            aileron_effective_speed: 290.0 / 3.6,
            aileron_power_loss: 2.8,
            elevator_effective_speed: 350.0 / 3.6,
            elevator_power_loss: 2.2,
            rudder_effective_speed: 380.0 / 3.6,
            rudder_power_loss: 2.4,
            control_slew_rate: 6.2,
            responsiveness: 7.2,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 108.0,
            stiffening_onset_ias: 290.0 / 3.6,
            stiffening_mach: 0.78,
            max_ias: 681.0 / 3.6,
            g_limit: 10.0,
            prop_torque: 0.30,
            flap_speed_limits: [350.0 / 3.6, 280.0 / 3.6, 210.0 / 3.6],
            max_health: 92.0,
            body_color: [0.68, 0.70, 0.72],
            length: 8.69,
            wing_chord: 1.93,
            tail_span: 3.55,
            model: None,
            solid: Solid::default(),
            guns: vec![
                GunConfig {
                    name: "M2 Browning".to_string(),
                    caliber_mm: 12.7,
                    rounds_per_second: 12.5,
                    muzzle_velocity: 832.0,
                    damage: 3.3,
                    spread: 0.0030,
                    muzzles: vec![[-0.22, 0.36, -3.1]],
                    ammo: 280,
                },
                GunConfig {
                    name: "M1919 .30".to_string(),
                    caliber_mm: 7.62,
                    rounds_per_second: 16.7,
                    muzzle_velocity: 835.0,
                    damage: 1.9,
                    spread: 0.0033,
                    muzzles: vec![[0.22, 0.36, -3.1]],
                    ammo: 650,
                },
            ],
        },
        // He 112 B-0 (BR 2.0, Jumo 210Ea/G, 680 hp mil / 765 hp WEP, 2x 20mm MG FF + 2x MG 17).
        PlaneConfig {
            id: "he-112-b0".to_string(),
            name: "He 112 B-0".to_string(),
            is_jet: false,
            mass: 1_860.0,
            wing_area: 16.98,
            wing_span: 9.10,
            max_power: 507_080.0,
            static_thrust: 12_800.0,
            prop_efficiency: 0.79,
            has_wep: true,
            wep_multiplier: 1.15,
            wep_manifold_ratio: 1.10,
            ram_air_factor: 0.36,
            engine_friction: 0.15,
            critical_altitude: 3_150.0,
            altitude_power_falloff: 6_000.0,
            cl0: 0.12,
            cl_slope: 4.584,
            cl_max: 1.15,
            cl_min: -0.82,
            stall_aoa: 15.2_f32.to_radians(),
            stall_aoa_neg: 14.0_f32.to_radians(),
            cd0: 0.0198,
            oswald: 0.80,
            cl_flap: 0.44,
            cd_flap: 0.072,
            mach_crit: 0.64,
            trim_alpha: 0.004,
            pitch_rate: 1.44,
            yaw_rate: 0.60,
            roll_rate: 1.68,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 88.0,
            aileron_effective_speed: 280.0 / 3.6,
            aileron_power_loss: 1.5,
            elevator_effective_speed: 350.0 / 3.6,
            elevator_power_loss: 2.0,
            rudder_effective_speed: 320.0 / 3.6,
            rudder_power_loss: 2.5,
            control_slew_rate: 6.2,
            responsiveness: 7.2,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 108.0,
            stiffening_onset_ias: 280.0 / 3.6,
            stiffening_mach: 0.74,
            max_ias: 730.0 / 3.6,
            g_limit: 10.5,
            prop_torque: 0.28,
            flap_speed_limits: [340.0 / 3.6, 270.0 / 3.6, 200.0 / 3.6],
            max_health: 92.0,
            body_color: [0.34, 0.39, 0.36],
            length: 9.30,
            wing_chord: 1.87,
            tail_span: 3.15,
            model: None,
            solid: Solid::default(),
            guns: vec![
                GunConfig {
                    name: "MG FF".to_string(),
                    caliber_mm: 20.0,
                    rounds_per_second: 8.7,
                    muzzle_velocity: 585.0,
                    damage: 10.5,
                    spread: 0.0038,
                    muzzles: vec![[-1.8, -0.05, -0.9], [1.8, -0.05, -0.9]],
                    ammo: 160,
                },
                GunConfig {
                    name: "MG 17".to_string(),
                    caliber_mm: 7.92,
                    rounds_per_second: 20.0,
                    muzzle_velocity: 905.0,
                    damage: 1.7,
                    spread: 0.0032,
                    muzzles: vec![[-0.28, 0.32, -3.2], [0.28, 0.32, -3.2]],
                    ammo: 1000,
                },
            ],
        },
        // Ki-27 otsu (BR 2.0, Nakajima Ha-1b, 610 hp mil / 732 hp WEP, 73 kg/m^2 ultra-turner!).
        PlaneConfig {
            id: "ki-27-otsu".to_string(),
            name: "Ki-27 otsu".to_string(),
            is_jet: false,
            mass: 1_355.0,
            wing_area: 18.54,
            wing_span: 11.31,
            max_power: 454_880.0,
            static_thrust: 11_200.0,
            prop_efficiency: 0.79,
            has_wep: true,
            wep_multiplier: 1.20,
            wep_manifold_ratio: 1.12,
            ram_air_factor: 0.36,
            engine_friction: 0.15,
            critical_altitude: 3_300.0,
            altitude_power_falloff: 5_500.0,
            cl0: 0.17,
            cl_slope: 4.297,
            cl_max: 1.36,
            cl_min: -0.85,
            stall_aoa: 18.0_f32.to_radians(),
            stall_aoa_neg: 13.0_f32.to_radians(),
            cd0: 0.0242,
            oswald: 0.91,
            cl_flap: 0.48,
            cd_flap: 0.085,
            mach_crit: 0.55,
            trim_alpha: 0.004,
            pitch_rate: 1.76,
            yaw_rate: 0.72,
            roll_rate: 1.82,
            pitch_stability: 2.1,
            yaw_stability: 2.8,
            control_ref_speed: 74.0,
            aileron_effective_speed: 350.0 / 3.6,
            aileron_power_loss: 3.0,
            elevator_effective_speed: 340.0 / 3.6,
            elevator_power_loss: 2.2,
            rudder_effective_speed: 350.0 / 3.6,
            rudder_power_loss: 2.5,
            control_slew_rate: 6.8,
            responsiveness: 7.8,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 98.0,
            stiffening_onset_ias: 340.0 / 3.6,
            stiffening_mach: 0.65,
            max_ias: 554.0 / 3.6,
            g_limit: 9.5,
            prop_torque: 0.24,
            flap_speed_limits: [310.0 / 3.6, 250.0 / 3.6, 190.0 / 3.6],
            max_health: 80.0,
            body_color: [0.64, 0.67, 0.60],
            length: 7.53,
            wing_chord: 1.64,
            tail_span: 3.25,
            model: None,
            solid: Solid::default(),
            guns: vec![GunConfig {
                name: "Type 89".to_string(),
                caliber_mm: 7.7,
                rounds_per_second: 18.3,
                muzzle_velocity: 820.0,
                damage: 2.1,
                spread: 0.0032,
                muzzles: vec![[-0.26, 0.30, -2.6], [0.26, 0.30, -2.6]],
                ammo: 1200,
            }],
        },
        // Hurricane Mk I/L (BR 2.3, Merlin III, 900 hp mil / 1184 hp WEP, 8x 7.7mm Browning).
        PlaneConfig {
            id: "hurricane-mk1".to_string(),
            name: "Hurricane Mk I/L".to_string(),
            is_jet: false,
            mass: 2_825.0,
            wing_area: 23.93,
            wing_span: 12.19,
            max_power: 671_130.0,
            static_thrust: 14_500.0,
            prop_efficiency: 0.77,
            has_wep: true,
            wep_multiplier: 1.316,
            wep_manifold_ratio: 1.15,
            ram_air_factor: 0.42,
            engine_friction: 0.15,
            critical_altitude: 4_953.0,
            altitude_power_falloff: 6_000.0,
            cl0: 0.16,
            cl_slope: 3.724,
            cl_max: 1.30,
            cl_min: -0.78,
            stall_aoa: 18.0_f32.to_radians(),
            stall_aoa_neg: 10.0_f32.to_radians(),
            cd0: 0.0292,
            oswald: 0.89,
            cl_flap: 0.50,
            cd_flap: 0.090,
            mach_crit: 0.62,
            trim_alpha: 0.004,
            pitch_rate: 1.48,
            yaw_rate: 0.62,
            roll_rate: 1.66,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 86.0,
            aileron_effective_speed: 370.0 / 3.6,
            aileron_power_loss: 2.0,
            elevator_effective_speed: 360.0 / 3.6,
            elevator_power_loss: 2.0,
            rudder_effective_speed: 250.0 / 3.6,
            rudder_power_loss: 2.0,
            control_slew_rate: 6.2,
            responsiveness: 7.1,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 104.0,
            stiffening_onset_ias: 360.0 / 3.6,
            stiffening_mach: 0.72,
            max_ias: 660.0 / 3.6,
            g_limit: 10.0,
            prop_torque: 0.30,
            flap_speed_limits: [320.0 / 3.6, 260.0 / 3.6, 200.0 / 3.6],
            max_health: 102.0,
            body_color: [0.34, 0.32, 0.22],
            length: 9.58,
            wing_chord: 1.96,
            tail_span: 3.35,
            model: None,
            solid: Solid::default(),
            guns: vec![GunConfig {
                name: "Browning .303".to_string(),
                caliber_mm: 7.7,
                rounds_per_second: 16.7,
                muzzle_velocity: 835.0,
                damage: 1.65,
                spread: 0.0038,
                muzzles: vec![
                    [-2.0, -0.05, -0.9],
                    [-2.4, -0.05, -0.9],
                    [-2.8, -0.05, -0.9],
                    [-3.2, -0.05, -0.9],
                    [2.0, -0.05, -0.9],
                    [2.4, -0.05, -0.9],
                    [2.8, -0.05, -0.9],
                    [3.2, -0.05, -0.9],
                ],
                ammo: 2672,
            }],
        },
        // I-153 M-62 Chaika (BR 2.3, Shvetsov M-62, 820 hp mil / 1000 hp WEP, Biplane + 4x ShKAS 30rps!).
        PlaneConfig {
            id: "i-153-m62".to_string(),
            name: "I-153 M-62".to_string(),
            is_jet: false,
            mass: 1_660.0,
            wing_area: 22.14,
            wing_span: 10.00,
            max_power: 611_470.0,
            static_thrust: 14_200.0,
            prop_efficiency: 0.77,
            has_wep: true,
            wep_multiplier: 1.219,
            wep_manifold_ratio: 1.12,
            ram_air_factor: 0.34,
            engine_friction: 0.15,
            critical_altitude: 4_200.0,
            altitude_power_falloff: 5_000.0,
            cl0: 0.10,
            cl_slope: 4.125,
            cl_max: 1.32,
            cl_min: -0.88,
            stall_aoa: 21.0_f32.to_radians(),
            stall_aoa_neg: 16.0_f32.to_radians(),
            cd0: 0.0320,
            oswald: 0.72,
            cl_flap: 0.30,
            cd_flap: 0.060,
            mach_crit: 0.56,
            trim_alpha: 0.004,
            pitch_rate: 1.85,
            yaw_rate: 0.74,
            roll_rate: 1.95,
            pitch_stability: 2.0,
            yaw_stability: 2.8,
            control_ref_speed: 72.0,
            aileron_effective_speed: 220.0 / 3.6,
            aileron_power_loss: 1.8,
            elevator_effective_speed: 280.0 / 3.6,
            elevator_power_loss: 2.0,
            rudder_effective_speed: 240.0 / 3.6,
            rudder_power_loss: 1.3,
            control_slew_rate: 7.0,
            responsiveness: 8.0,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 96.0,
            stiffening_onset_ias: 240.0 / 3.6,
            stiffening_mach: 0.65,
            max_ias: 580.0 / 3.6,
            g_limit: 9.5,
            prop_torque: 0.28,
            flap_speed_limits: [280.0 / 3.6, 230.0 / 3.6, 180.0 / 3.6],
            max_health: 86.0,
            body_color: [0.35, 0.44, 0.28],
            length: 6.80,
            wing_chord: 1.45,
            tail_span: 3.05,
            model: None,
            solid: Solid::default(),
            guns: vec![GunConfig {
                name: "ShKAS 7.62".to_string(),
                caliber_mm: 7.62,
                rounds_per_second: 30.0,
                muzzle_velocity: 815.0,
                damage: 1.45,
                spread: 0.0036,
                muzzles: vec![
                    [-0.36, 0.26, -2.5],
                    [-0.18, 0.34, -2.5],
                    [0.18, 0.34, -2.5],
                    [0.36, 0.26, -2.5],
                ],
                ammo: 2470,
            }],
        },
        // ====================================================================
        // RANK II MID-WAR WORKHORSES (BR 3.0 - 3.7) 鈥?Calibrated from WT 2.61
        // ====================================================================
        // Bf 109 E-4 (BR 3.0, DB 601Aa, 1020 hp mil / 1134 hp WEP, 2x 20mm MG FF/M + 2x MG 17).
        PlaneConfig {
            id: "bf-109-e4".to_string(),
            name: "Bf 109 E-4".to_string(),
            is_jet: false,
            mass: 2_320.0,
            wing_area: 16.20,
            wing_span: 9.87,
            max_power: 760_610.0,
            static_thrust: 14_800.0,
            prop_efficiency: 0.765,
            has_wep: true,
            wep_multiplier: 1.112,
            wep_manifold_ratio: 1.12,
            ram_air_factor: 0.50,
            engine_friction: 0.15,
            critical_altitude: 3_700.0,
            altitude_power_falloff: 5_500.0,
            cl0: 0.10,
            cl_slope: 4.584,
            cl_max: 1.24,
            cl_min: -0.88,
            stall_aoa: 18.2_f32.to_radians(),
            stall_aoa_neg: 14.0_f32.to_radians(),
            cd0: 0.0238,
            oswald: 0.75,
            cl_flap: 0.42,
            cd_flap: 0.068,
            mach_crit: 0.67,
            trim_alpha: 0.004,
            pitch_rate: 1.42,
            yaw_rate: 0.58,
            roll_rate: 1.62,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 102.0,
            aileron_effective_speed: 450.0 / 3.6,
            aileron_power_loss: 2.2,
            elevator_effective_speed: 420.0 / 3.6,
            elevator_power_loss: 2.3,
            rudder_effective_speed: 390.0 / 3.6,
            rudder_power_loss: 1.8,
            control_slew_rate: 6.2,
            responsiveness: 7.0,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 128.0,
            stiffening_onset_ias: 430.0 / 3.6,
            stiffening_mach: 0.82,
            max_ias: 790.0 / 3.6,
            g_limit: 12.0,
            prop_torque: 0.36,
            flap_speed_limits: [440.0 / 3.6, 360.0 / 3.6, 250.0 / 3.6],
            max_health: 96.0,
            body_color: [0.38, 0.43, 0.38],
            length: 8.74,
            wing_chord: 1.64,
            tail_span: 3.00,
            model: None,
            solid: Solid::default(),
            guns: vec![
                GunConfig {
                    name: "MG FF/M".to_string(),
                    caliber_mm: 20.0,
                    rounds_per_second: 8.7,
                    muzzle_velocity: 585.0,
                    damage: 12.5,
                    spread: 0.0034,
                    muzzles: vec![[-2.0, -0.05, -0.9], [2.0, -0.05, -0.9]],
                    ammo: 180,
                },
                GunConfig {
                    name: "MG 17".to_string(),
                    caliber_mm: 7.92,
                    rounds_per_second: 20.0,
                    muzzle_velocity: 905.0,
                    damage: 1.7,
                    spread: 0.0031,
                    muzzles: vec![[-0.30, 0.34, -3.2], [0.30, 0.34, -3.2]],
                    ammo: 2000,
                },
            ],
        },
        // Yak-1B (BR 3.0, Klimov M-105PF, 1210 hp, 609 km/h, 1x 20mm ShVAK + 1x 12.7mm UBS).
        PlaneConfig {
            id: "yak-1b".to_string(),
            name: "Yak-1B".to_string(),
            is_jet: false,
            mass: 2_605.0,
            wing_area: 17.14,
            wing_span: 10.00,
            max_power: 902_295.0,
            static_thrust: 16_400.0,
            prop_efficiency: 0.79,
            has_wep: false,
            wep_multiplier: 1.0,
            wep_manifold_ratio: 1.0,
            ram_air_factor: 0.44,
            engine_friction: 0.15,
            critical_altitude: 2_900.0,
            altitude_power_falloff: 5_000.0,
            cl0: 0.15,
            cl_slope: 4.297,
            cl_max: 1.35,
            cl_min: -0.86,
            stall_aoa: 18.0_f32.to_radians(),
            stall_aoa_neg: 13.0_f32.to_radians(),
            cd0: 0.0205,
            oswald: 0.91,
            cl_flap: 0.46,
            cd_flap: 0.072,
            mach_crit: 0.66,
            trim_alpha: 0.004,
            pitch_rate: 1.48,
            yaw_rate: 0.60,
            roll_rate: 1.75,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 96.0,
            aileron_effective_speed: 380.0 / 3.6,
            aileron_power_loss: 2.6,
            elevator_effective_speed: 420.0 / 3.6,
            elevator_power_loss: 2.4,
            rudder_effective_speed: 420.0 / 3.6,
            rudder_power_loss: 2.2,
            control_slew_rate: 6.4,
            responsiveness: 7.3,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 132.0,
            stiffening_onset_ias: 380.0 / 3.6,
            stiffening_mach: 0.76,
            max_ias: 683.0 / 3.6,
            g_limit: 11.0,
            prop_torque: 0.34,
            flap_speed_limits: [320.0 / 3.6, 280.0 / 3.6, 240.0 / 3.6],
            max_health: 95.0,
            body_color: [0.36, 0.42, 0.36],
            length: 8.50,
            wing_chord: 1.71,
            tail_span: 3.15,
            model: None,
            solid: Solid::default(),
            guns: vec![
                GunConfig {
                    name: "ShVAK 20mm".to_string(),
                    caliber_mm: 20.0,
                    rounds_per_second: 13.3,
                    muzzle_velocity: 800.0,
                    damage: 12.2,
                    spread: 0.0028,
                    muzzles: vec![[0.0, -0.05, -3.8]],
                    ammo: 160,
                },
                GunConfig {
                    name: "Berezin UBS".to_string(),
                    caliber_mm: 12.7,
                    rounds_per_second: 16.6,
                    muzzle_velocity: 855.0,
                    damage: 4.0,
                    spread: 0.0030,
                    muzzles: vec![[-0.25, 0.34, -3.2]],
                    ammo: 280,
                },
            ],
        },
        // Spitfire Mk Vb (BR 3.7, Merlin 45, 1040 hp mil / 1383 hp WEP, 2x 20mm Hispano + 4x 7.7mm).
        PlaneConfig {
            id: "spitfire-mk-vb".to_string(),
            name: "Spitfire Mk Vb".to_string(),
            is_jet: false,
            mass: 2_805.0,
            wing_area: 22.48,
            wing_span: 11.23,
            max_power: 775_530.0,
            static_thrust: 16_200.0,
            prop_efficiency: 0.775,
            has_wep: true,
            wep_multiplier: 1.33,
            wep_manifold_ratio: 1.17,
            ram_air_factor: 0.48,
            engine_friction: 0.15,
            critical_altitude: 4_900.0,
            altitude_power_falloff: 5_500.0,
            cl0: 0.08,
            cl_slope: 4.526,
            cl_max: 1.30,
            cl_min: -0.86,
            stall_aoa: 17.2_f32.to_radians(),
            stall_aoa_neg: 17.0_f32.to_radians(),
            cd0: 0.0206,
            oswald: 0.90,
            cl_flap: 0.43,
            cd_flap: 0.070,
            mach_crit: 0.68,
            trim_alpha: 0.003,
            pitch_rate: 1.54,
            yaw_rate: 0.62,
            roll_rate: 1.70,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 96.0,
            aileron_effective_speed: 321.0 / 3.6,
            aileron_power_loss: 2.4,
            elevator_effective_speed: 350.0 / 3.6,
            elevator_power_loss: 2.5,
            rudder_effective_speed: 400.0 / 3.6,
            rudder_power_loss: 1.6,
            control_slew_rate: 6.2,
            responsiveness: 7.3,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 128.0,
            stiffening_onset_ias: 340.0 / 3.6,
            stiffening_mach: 0.82,
            max_ias: 760.0 / 3.6,
            g_limit: 10.5,
            prop_torque: 0.30,
            flap_speed_limits: [330.0 / 3.6, 280.0 / 3.6, 240.0 / 3.6],
            max_health: 96.0,
            body_color: [0.27, 0.32, 0.22],
            length: 9.12,
            wing_chord: 2.00,
            tail_span: 3.20,
            model: None,
            solid: Solid::default(),
            guns: vec![
                GunConfig {
                    name: "Hispano Mk II".to_string(),
                    caliber_mm: 20.0,
                    rounds_per_second: 10.0,
                    muzzle_velocity: 880.0,
                    damage: 12.8,
                    spread: 0.0031,
                    muzzles: vec![[-2.1, -0.05, -1.0], [2.1, -0.05, -1.0]],
                    ammo: 180,
                },
                GunConfig {
                    name: "Browning .303".to_string(),
                    caliber_mm: 7.7,
                    rounds_per_second: 16.7,
                    muzzle_velocity: 835.0,
                    damage: 1.65,
                    spread: 0.0036,
                    muzzles: vec![
                        [-2.6, -0.05, -1.0],
                        [-3.1, -0.05, -1.0],
                        [2.6, -0.05, -1.0],
                        [3.1, -0.05, -1.0],
                    ],
                    ammo: 1400,
                },
            ],
        },
        // ====================================================================
        // RANK III ADDITIONAL ICONIC ACE (BR 4.3) 鈥?Fw 190 A-5 Butcher Bird
        // ====================================================================
        PlaneConfig {
            id: "fw-190-a5".to_string(),
            name: "Fw 190 A-5".to_string(),
            is_jet: false,
            mass: 3_610.0,
            wing_area: 18.30,
            wing_span: 10.51,
            max_power: 1_096_180.0,
            static_thrust: 19_500.0,
            prop_efficiency: 0.77,
            has_wep: true,
            wep_multiplier: 1.125,
            wep_manifold_ratio: 1.12,
            ram_air_factor: 0.52,
            engine_friction: 0.15,
            critical_altitude: 5_300.0,
            altitude_power_falloff: 5_500.0,
            cl0: 0.09,
            cl_slope: 4.584,
            cl_max: 1.30,
            cl_min: -0.86,
            stall_aoa: 17.5_f32.to_radians(),
            stall_aoa_neg: 12.0_f32.to_radians(),
            cd0: 0.0204,
            oswald: 0.85,
            cl_flap: 0.44,
            cd_flap: 0.075,
            mach_crit: 0.70,
            trim_alpha: 0.005,
            pitch_rate: 1.24,
            yaw_rate: 0.54,
            roll_rate: 2.65, // Famous Butcher Bird blistering roll!
            pitch_stability: 2.3,
            yaw_stability: 3.1,
            control_ref_speed: 112.0,
            aileron_effective_speed: 450.0 / 3.6,
            aileron_power_loss: 2.2,
            elevator_effective_speed: 420.0 / 3.6,
            elevator_power_loss: 2.4,
            rudder_effective_speed: 320.0 / 3.6,
            rudder_power_loss: 1.4,
            control_slew_rate: 6.8,
            responsiveness: 7.4,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 146.0,
            stiffening_onset_ias: 430.0 / 3.6,
            stiffening_mach: 0.82,
            max_ias: 912.0 / 3.6,
            g_limit: 12.5,
            prop_torque: 0.36,
            flap_speed_limits: [440.0 / 3.6, 360.0 / 3.6, 260.0 / 3.6],
            max_health: 108.0,
            body_color: [0.33, 0.37, 0.40],
            length: 8.95,
            wing_chord: 1.74,
            tail_span: 3.45,
            model: None,
            solid: Solid::default(),
            guns: vec![
                GunConfig {
                    name: "MG 151/20".to_string(),
                    caliber_mm: 20.0,
                    rounds_per_second: 11.7,
                    muzzle_velocity: 780.0,
                    damage: 13.5,
                    spread: 0.0029,
                    muzzles: vec![[-1.05, -0.06, -1.2], [1.05, -0.06, -1.2]],
                    ammo: 500,
                },
                GunConfig {
                    name: "MG 17".to_string(),
                    caliber_mm: 7.92,
                    rounds_per_second: 20.0,
                    muzzle_velocity: 905.0,
                    damage: 1.7,
                    spread: 0.0031,
                    muzzles: vec![[-0.32, 0.35, -3.2], [0.32, 0.35, -3.2]],
                    ammo: 1800,
                },
            ],
        },
        // ====================================================================
        // RANK IV LEGENDARY SUPERPROPS (BR 6.0 - 6.7) 鈥?Calibrated from WT 2.61
        // ====================================================================
        // Ta 152 H-1 (BR 6.0, Jumo 213E-1 MW-50, 1730 hp mil / 2050 hp WEP, 14.44m super-span!).
        PlaneConfig {
            id: "ta-152-h1".to_string(),
            name: "Ta 152 H-1".to_string(),
            is_jet: false,
            mass: 4_515.0,
            wing_area: 23.50,
            wing_span: 14.44,
            max_power: 1_290_060.0,
            static_thrust: 23_500.0,
            prop_efficiency: 0.795,
            has_wep: true,
            wep_multiplier: 1.185,
            wep_manifold_ratio: 1.15,
            ram_air_factor: 0.62,
            engine_friction: 0.14,
            critical_altitude: 6_800.0,
            altitude_power_falloff: 7_000.0,
            cl0: 0.08,
            cl_slope: 4.584,
            cl_max: 1.26,
            cl_min: -0.84,
            stall_aoa: 17.5_f32.to_radians(),
            stall_aoa_neg: 12.0_f32.to_radians(),
            cd0: 0.0172,
            oswald: 0.96,
            cl_flap: 0.48,
            cd_flap: 0.072,
            mach_crit: 0.71,
            trim_alpha: 0.004,
            pitch_rate: 1.38,
            yaw_rate: 0.56,
            roll_rate: 1.88,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 112.0,
            aileron_effective_speed: 390.0 / 3.6,
            aileron_power_loss: 2.3,
            elevator_effective_speed: 440.0 / 3.6,
            elevator_power_loss: 2.1,
            rudder_effective_speed: 260.0 / 3.6,
            rudder_power_loss: 1.4,
            control_slew_rate: 6.4,
            responsiveness: 7.2,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 158.0,
            stiffening_onset_ias: 420.0 / 3.6,
            stiffening_mach: 0.81,
            max_ias: 870.0 / 3.6,
            g_limit: 12.5,
            prop_torque: 0.38,
            flap_speed_limits: [450.0 / 3.6, 360.0 / 3.6, 260.0 / 3.6],
            max_health: 112.0,
            body_color: [0.29, 0.34, 0.33],
            length: 10.82,
            wing_chord: 1.63,
            tail_span: 3.85,
            model: None,
            solid: Solid::default(),
            guns: vec![
                GunConfig {
                    name: "MK 108 30mm".to_string(),
                    caliber_mm: 30.0,
                    rounds_per_second: 10.0,
                    muzzle_velocity: 540.0,
                    damage: 28.0,
                    spread: 0.0032,
                    muzzles: vec![[0.0, -0.05, -4.6]],
                    ammo: 100,
                },
                GunConfig {
                    name: "MG 151/20".to_string(),
                    caliber_mm: 20.0,
                    rounds_per_second: 11.7,
                    muzzle_velocity: 805.0,
                    damage: 14.0,
                    spread: 0.0028,
                    muzzles: vec![[-1.15, -0.05, -1.2], [1.15, -0.05, -1.2]],
                    ammo: 350,
                },
            ],
        },
        // La-9 (BR 6.0, ASh-82FNV, 1580 hp mil / 1959 hp WEP, 30.4 m/s climb, 4x 23mm NS-23!).
        PlaneConfig {
            id: "la-9".to_string(),
            name: "La-9".to_string(),
            is_jet: false,
            mass: 3_030.0,
            wing_area: 17.72,
            wing_span: 9.80,
            max_power: 1_178_200.0,
            static_thrust: 22_000.0,
            prop_efficiency: 0.79,
            has_wep: true,
            wep_multiplier: 1.24,
            wep_manifold_ratio: 1.16,
            ram_air_factor: 0.56,
            engine_friction: 0.14,
            critical_altitude: 4_550.0,
            altitude_power_falloff: 5_500.0,
            cl0: 0.12,
            cl_slope: 4.469,
            cl_max: 1.28,
            cl_min: -0.88,
            stall_aoa: 18.0_f32.to_radians(),
            stall_aoa_neg: 15.0_f32.to_radians(),
            cd0: 0.0198,
            oswald: 0.80,
            cl_flap: 0.48,
            cd_flap: 0.078,
            mach_crit: 0.71,
            trim_alpha: 0.004,
            pitch_rate: 1.46,
            yaw_rate: 0.60,
            roll_rate: 2.15,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 108.0,
            aileron_effective_speed: 480.0 / 3.6,
            aileron_power_loss: 2.0,
            elevator_effective_speed: 440.0 / 3.6,
            elevator_power_loss: 2.1,
            rudder_effective_speed: 340.0 / 3.6,
            rudder_power_loss: 2.0,
            control_slew_rate: 6.6,
            responsiveness: 7.5,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 162.0,
            stiffening_onset_ias: 460.0 / 3.6,
            stiffening_mach: 0.80,
            max_ias: 850.0 / 3.6,
            g_limit: 12.0,
            prop_torque: 0.36,
            flap_speed_limits: [410.0 / 3.6, 340.0 / 3.6, 250.0 / 3.6],
            max_health: 106.0,
            body_color: [0.46, 0.50, 0.54],
            length: 8.46,
            wing_chord: 1.81,
            tail_span: 3.30,
            model: None,
            solid: Solid::default(),
            guns: vec![GunConfig {
                name: "NS-23 23mm".to_string(),
                caliber_mm: 23.0,
                rounds_per_second: 10.0,
                muzzle_velocity: 690.0,
                damage: 16.5,
                spread: 0.0031,
                muzzles: vec![
                    [-0.42, 0.30, -3.2],
                    [-0.18, 0.36, -3.2],
                    [0.18, 0.36, -3.2],
                    [0.42, 0.30, -3.2],
                ],
                ammo: 340,
            }],
        },
        // P-51H-5-NA Mustang (BR 6.3, V-1650-9, 1580 hp mil / 2239 hp WEP, fastest US superprop!).
        PlaneConfig {
            id: "p-51h-5-na".to_string(),
            name: "P-51H-5-NA".to_string(),
            is_jet: false,
            mass: 3_785.0,
            wing_area: 21.93,
            wing_span: 11.28,
            max_power: 1_178_200.0,
            static_thrust: 24_000.0,
            prop_efficiency: 0.805,
            has_wep: true,
            wep_multiplier: 1.417,
            wep_manifold_ratio: 1.20,
            ram_air_factor: 0.64,
            engine_friction: 0.14,
            critical_altitude: 7_863.0,
            altitude_power_falloff: 7_000.0,
            cl0: 0.10,
            cl_slope: 4.18,
            cl_max: 1.24,
            cl_min: -0.84,
            stall_aoa: 17.5_f32.to_radians(),
            stall_aoa_neg: 15.0_f32.to_radians(),
            cd0: 0.0156,
            oswald: 0.95,
            cl_flap: 0.56,
            cd_flap: 0.082,
            mach_crit: 0.74,
            trim_alpha: 0.003,
            pitch_rate: 1.44,
            yaw_rate: 0.60,
            roll_rate: 2.22,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 112.0,
            aileron_effective_speed: 483.0 / 3.6,
            aileron_power_loss: 1.4,
            elevator_effective_speed: 470.0 / 3.6,
            elevator_power_loss: 1.8,
            rudder_effective_speed: 400.0 / 3.6,
            rudder_power_loss: 1.8,
            control_slew_rate: 6.6,
            responsiveness: 7.5,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 168.0,
            stiffening_onset_ias: 483.0 / 3.6,
            stiffening_mach: 0.85,
            max_ias: 887.0 / 3.6,
            g_limit: 12.5,
            prop_torque: 0.35,
            flap_speed_limits: [480.0 / 3.6, 380.0 / 3.6, 280.0 / 3.6],
            max_health: 108.0,
            body_color: [0.76, 0.78, 0.82],
            length: 10.16,
            wing_chord: 1.94,
            tail_span: 4.02,
            model: None,
            solid: Solid::default(),
            guns: vec![GunConfig {
                name: "M2 Browning Late".to_string(),
                caliber_mm: 12.7,
                rounds_per_second: 13.0,
                muzzle_velocity: 895.0,
                damage: 3.4,
                spread: 0.0029,
                muzzles: vec![
                    [-1.8, -0.05, -0.8],
                    [-2.4, -0.05, -0.8],
                    [-3.0, -0.05, -0.8],
                    [1.8, -0.05, -0.8],
                    [2.4, -0.05, -0.8],
                    [3.0, -0.05, -0.8],
                ],
                ammo: 1880,
            }],
        },
        // Ki-84 Hei (BR 6.3, Nakajima Homare 21, 1765 hp mil / 1977 hp WEP, 2x30mm + 2x20mm!).
        PlaneConfig {
            id: "ki-84-hei".to_string(),
            name: "Ki-84 Hei".to_string(),
            is_jet: false,
            mass: 3_100.0,
            wing_area: 21.00,
            wing_span: 11.24,
            max_power: 1_316_160.0,
            static_thrust: 22_400.0,
            prop_efficiency: 0.785,
            has_wep: true,
            wep_multiplier: 1.12,
            wep_manifold_ratio: 1.12,
            ram_air_factor: 0.56,
            engine_friction: 0.15,
            critical_altitude: 5_300.0,
            altitude_power_falloff: 6_000.0,
            cl0: 0.12,
            cl_slope: 4.18,
            cl_max: 1.33,
            cl_min: -0.90,
            stall_aoa: 19.0_f32.to_radians(),
            stall_aoa_neg: 17.7_f32.to_radians(),
            cd0: 0.0185,
            oswald: 0.82,
            cl_flap: 0.52,
            cd_flap: 0.095,
            mach_crit: 0.70,
            trim_alpha: 0.004,
            pitch_rate: 1.56,
            yaw_rate: 0.64,
            roll_rate: 2.02,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 100.0,
            aileron_effective_speed: 400.0 / 3.6,
            aileron_power_loss: 1.6,
            elevator_effective_speed: 430.0 / 3.6,
            elevator_power_loss: 1.9,
            rudder_effective_speed: 480.0 / 3.6,
            rudder_power_loss: 2.2,
            control_slew_rate: 6.5,
            responsiveness: 7.5,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 156.0,
            stiffening_onset_ias: 400.0 / 3.6,
            stiffening_mach: 0.82,
            max_ias: 837.0 / 3.6,
            g_limit: 11.5,
            prop_torque: 0.34,
            flap_speed_limits: [420.0 / 3.6, 340.0 / 3.6, 250.0 / 3.6],
            max_health: 102.0,
            body_color: [0.26, 0.33, 0.22],
            length: 9.74,
            wing_chord: 1.87,
            tail_span: 3.70,
            model: None,
            solid: Solid::default(),
            guns: vec![
                GunConfig {
                    name: "Ho-155 30mm".to_string(),
                    caliber_mm: 30.0,
                    rounds_per_second: 8.3,
                    muzzle_velocity: 700.0,
                    damage: 25.0,
                    spread: 0.0032,
                    muzzles: vec![[-2.1, -0.05, -0.9], [2.1, -0.05, -0.9]],
                    ammo: 140,
                },
                GunConfig {
                    name: "Ho-5 20mm".to_string(),
                    caliber_mm: 20.0,
                    rounds_per_second: 14.2,
                    muzzle_velocity: 800.0,
                    damage: 12.5,
                    spread: 0.0029,
                    muzzles: vec![[-0.32, 0.34, -3.2], [0.32, 0.34, -3.2]],
                    ammo: 300,
                },
            ],
        },
        // Spitfire F Mk 24 (BR 6.7, Rolls-Royce Griffon 61, 1360 hp mil / 1918 hp WEP, 4x 20mm Hispano V!).
        PlaneConfig {
            id: "spitfire-f-mk-24".to_string(),
            name: "Spitfire F Mk 24".to_string(),
            is_jet: false,
            mass: 3_795.0,
            wing_area: 22.68,
            wing_span: 11.25,
            max_power: 1_014_150.0,
            static_thrust: 23_800.0,
            prop_efficiency: 0.80,
            has_wep: true,
            wep_multiplier: 1.41,
            wep_manifold_ratio: 1.20,
            ram_air_factor: 0.65,
            engine_friction: 0.14,
            critical_altitude: 7_500.0,
            altitude_power_falloff: 7_000.0,
            cl0: 0.12,
            cl_slope: 4.526,
            cl_max: 1.32,
            cl_min: -0.88,
            stall_aoa: 17.8_f32.to_radians(),
            stall_aoa_neg: 17.0_f32.to_radians(),
            cd0: 0.0168,
            oswald: 0.92,
            cl_flap: 0.45,
            cd_flap: 0.072,
            mach_crit: 0.74,
            trim_alpha: 0.002,
            pitch_rate: 1.54,
            yaw_rate: 0.64,
            roll_rate: 2.15,
            pitch_stability: 2.2,
            yaw_stability: 3.0,
            control_ref_speed: 105.0,
            aileron_effective_speed: 482.0 / 3.6,
            aileron_power_loss: 2.4,
            elevator_effective_speed: 450.0 / 3.6,
            elevator_power_loss: 2.2,
            rudder_effective_speed: 400.0 / 3.6,
            rudder_power_loss: 1.6,
            control_slew_rate: 6.6,
            responsiveness: 7.5,
            pitch_damping: 0.0,
            yaw_damping: 0.0,
            roll_damping: 0.0,
            cruise_speed: 165.0,
            stiffening_onset_ias: 470.0 / 3.6,
            stiffening_mach: 0.87,
            max_ias: 875.0 / 3.6,
            g_limit: 12.0,
            prop_torque: 0.36,
            flap_speed_limits: [410.0 / 3.6, 330.0 / 3.6, 260.0 / 3.6],
            max_health: 112.0,
            body_color: [0.30, 0.34, 0.36],
            length: 9.96,
            wing_chord: 2.02,
            tail_span: 3.45,
            model: None,
            solid: Solid::default(),
            guns: vec![GunConfig {
                name: "Hispano Mk V".to_string(),
                caliber_mm: 20.0,
                rounds_per_second: 12.5,
                muzzle_velocity: 880.0,
                damage: 13.5,
                spread: 0.0027,
                muzzles: vec![
                    [-1.8, -0.05, -1.0],
                    [-2.4, -0.05, -1.0],
                    [1.8, -0.05, -1.0],
                    [2.4, -0.05, -1.0],
                ],
                ammo: 640,
            }],
        },
    ];
    let mut planes = base;
    planes.extend(crate::plane_roster_ext::extended_planes());
    planes.extend(crate::ussr_tree_data::ussr_extra_configs());
    planes.extend(crate::usa_tree_data::usa_extra_configs());
    planes.extend(crate::gbr_tree_data::gbr_extra_configs());
    planes.extend(crate::jpn_tree_data::jpn_extra_configs());
    planes.extend(crate::ger_tree_data::ger_extra_configs());
    planes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_planes_round_trip() {
        for plane in default_planes() {
            let text = plane.to_config_string();
            let parsed = PlaneConfig::parse(&plane.id, &text);
            assert_eq!(parsed, plane, "round-trip failed for {}", plane.name);
        }
    }

    #[test]
    fn parses_a_custom_plane_with_guns() {
        let text = "\
name = Test Fighter
mass = 2500
wing_span = 8.5
body_color = 0.1 0.2 0.3

[gun 0]
name = Test Cannon
caliber_mm = 20
rounds_per_second = 9
muzzle_velocity = 900
damage = 15
ammo = 100
muzzle = 1 2 3
muzzle = -1 2 3
";
        let plane = PlaneConfig::parse("test-fighter", text);
        assert_eq!(plane.name, "Test Fighter");
        assert_eq!(plane.mass, 2500.0);
        assert_eq!(plane.wing_span, 8.5);
        assert_eq!(plane.body_color, [0.1, 0.2, 0.3]);
        assert_eq!(plane.guns.len(), 1);
        assert_eq!(plane.guns[0].name, "Test Cannon");
        assert_eq!(plane.guns[0].caliber_mm, 20.0);
        assert_eq!(plane.guns[0].muzzles.len(), 2);
        assert_eq!(plane.guns[0].ammo, 100);
    }

    #[test]
    fn missing_keys_keep_defaults() {
        let plane = PlaneConfig::parse("blank", "name = Blank\n");
        assert_eq!(plane.name, "Blank");
        assert_eq!(plane.mass, PlaneConfig::default().mass);
    }

    #[test]
    fn parses_and_serializes_a_model_path() {
        let text = "name = Custom\nmodel = models/fighter.glb\n";
        let plane = PlaneConfig::parse("custom", text);
        assert_eq!(plane.model.as_deref(), Some("models/fighter.glb"));
        let again = PlaneConfig::parse("custom", &plane.to_config_string());
        assert_eq!(again.model, plane.model);
    }

    #[test]
    fn parses_and_serializes_boolean_parts() {
        let text = "name = Modelled\n\
                    [part]\nshape = box\nop = union\nposition = 0 0 0\nscale = 6 1 1\n\
                    [part]\nshape = sphere\nop = subtract\nposition = 2 0 0\nscale = 1.5 1.5 1.5\n";
        let plane = PlaneConfig::parse("modelled", text);
        assert_eq!(plane.solid.parts.len(), 2);
        assert_eq!(plane.solid.parts[0].primitive, crate::solid::Primitive::Box);
        assert_eq!(plane.solid.parts[1].op, crate::solid::BoolOp::Subtract);
        assert_eq!(plane.solid.parts[1].position, [2.0, 0.0, 0.0]);

        let again = PlaneConfig::parse("modelled", &plane.to_config_string());
        assert_eq!(again.solid, plane.solid, "parts should round-trip");
        assert_eq!(plane.guns.len(), 1, "the default gun survives");
    }
}
