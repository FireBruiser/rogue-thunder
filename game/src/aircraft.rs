//! Aircraft types, runtime state, and spawning.
//!
//! # Adding a new plane
//!
//! 1. Write a function returning an [`AircraftSpec`] (copy [`f4u_4_corsair`] as a
//!    template and change the numbers).
//! 2. Add it to the `specs` list in [`AircraftPlugin`].
//! 3. Spawn it with [`spawn_aircraft`].
//!
//! The visual model is generated from the spec (wing span, colour, ...), so a new
//! plane is *just data*. Nothing in the flight or damage code is plane-specific.

use bevy::prelude::*;

use openthunder::plane_config;
use openthunder::plane_config::PlaneConfig;

use crate::damage::DamageModel;

/// A gun group: one or more muzzles firing the same round.
#[derive(Clone, Debug)]
pub struct GunSpec {
    pub name: String,
    pub caliber_mm: f32,
    /// Rounds per second, per muzzle.
    pub rounds_per_second: f32,
    /// Muzzle velocity, m/s.
    pub muzzle_velocity: f32,
    /// Damage applied to a hit section.
    pub damage: f32,
    /// Cone of fire, radians.
    pub spread: f32,
    /// Muzzle positions in the aircraft's local frame.
    pub muzzles: Vec<Vec3>,
    /// Total rounds carried (shared across this gun's muzzles).
    pub ammo: u32,
}

/// Physical + aerodynamic description of an aircraft type.
///
/// Units are SI unless noted: metres, kilograms, newtons, watts, seconds, radians.
#[derive(Clone, Debug)]
pub struct AircraftSpec {
    pub name: String,
    pub is_jet: bool,

    // --- Mass & geometry ---
    /// Loaded mass in kg.
    pub mass: f32,
    /// Wing planform area in m^2.
    pub wing_area: f32,
    /// Tip-to-tip wing span in m (also used for the visual model and aspect ratio).
    pub wing_span: f32,

    // --- Propulsion ---
    /// Shaft power at full throttle, sea level, in watts.
    pub max_power: f32,
    /// Maximum static thrust (the low-speed cap on propeller thrust), newtons.
    pub static_thrust: f32,
    /// Propeller efficiency (0..1).
    pub prop_efficiency: f32,
    /// Whether this engine has war emergency power (water injection / boost).
    pub has_wep: bool,
    /// Power multiplier while war emergency power is engaged.
    pub wep_multiplier: f32,
    /// Manifold pressure ratio for WEP vs 100% military (lowers WEP critical altitude).
    pub wep_manifold_ratio: f32,
    /// Ram-air intake pressure boost factor (WT `SpeedManifoldMultiplier`).
    pub ram_air_factor: f32,
    /// Piston engine mechanical friction fraction (Gagg-Farrar curve).
    pub engine_friction: f32,
    /// Altitude (m) below which the engine makes full power.
    pub critical_altitude: f32,
    /// Height (m) over which power falls to zero above the critical altitude (legacy config field).
    #[allow(dead_code)]
    pub altitude_power_falloff: f32,

    // --- Lift / drag ---
    /// Zero-fuselage-AoA lift coefficient (camber + wing incidence).
    pub cl0: f32,
    /// Lift-curve slope, per radian.
    pub cl_slope: f32,
    /// Maximum positive lift coefficient (WT `ClCritHigh`).
    pub cl_max: f32,
    /// Maximum negative lift coefficient (WT `ClCritLow`).
    pub cl_min: f32,
    /// Positive angle of attack (radians) at which the wing stalls.
    pub stall_aoa: f32,
    /// Negative stall AoA magnitude (radians, WT `alphaCritLow`).
    pub stall_aoa_neg: f32,
    /// Zero-lift (parasitic) drag coefficient.
    pub cd0: f32,
    /// Oswald span efficiency factor.
    pub oswald: f32,
    /// Extra lift coefficient with full flaps.
    pub cl_flap: f32,
    /// Extra drag coefficient with full flaps.
    pub cd_flap: f32,
    /// Critical Mach number for transonic drag rise and compressibility.
    pub mach_crit: f32,

    // --- Handling ---
    /// Angle of attack (radians) the aircraft naturally trims to hands-off.
    pub trim_alpha: f32,
    /// Maximum pitch rate at full deflection, rad/s.
    pub pitch_rate: f32,
    /// Maximum yaw (rudder) rate, rad/s.
    pub yaw_rate: f32,
    /// Maximum roll rate, rad/s.
    pub roll_rate: f32,
    /// Pitch (weathervane) stability gain.
    pub pitch_stability: f32,
    /// Yaw (weathervane) stability gain.
    pub yaw_stability: f32,
    /// Airspeed (m/s) at which control surfaces reach full authority.
    pub control_ref_speed: f32,
    /// Per-axis stiffening onset IAS (m/s) & power-loss exponents (WT `*EffectiveSpeed` / `*PowerLoss`).
    pub aileron_effective_speed: f32,
    pub aileron_power_loss: f32,
    pub elevator_effective_speed: f32,
    pub elevator_power_loss: f32,
    pub rudder_effective_speed: f32,
    pub rudder_power_loss: f32,
    /// Control surface deflection slew rate in 1/s (WT `*MaxDv`).
    pub control_slew_rate: f32,
    /// How quickly the aircraft reaches a commanded rotation rate.
    pub responsiveness: f32,
    /// Pitch-rate damping (short-period damping), per second.
    pub pitch_damping: f32,
    /// Yaw-rate damping, per second.
    pub yaw_damping: f32,
    /// Roll-rate damping, per second.
    pub roll_damping: f32,
    /// Suggested cruise speed for spawning, m/s.
    pub cruise_speed: f32,

    // --- Limits (Air RB "realistic" behaviour) ---
    /// Indicated airspeed (m/s) at which control stiffening begins (legacy config field;
    /// per-axis `*_effective_speed` is used at runtime).
    #[allow(dead_code)]
    pub stiffening_onset_ias: f32,
    /// Mach number at which stiffening is at its worst.
    pub stiffening_mach: f32,
    /// Never-exceed indicated airspeed, m/s (structural).
    pub max_ias: f32,
    /// Positive structural g limit.
    pub g_limit: f32,
    /// Propeller torque-roll coefficient.
    pub prop_torque: f32,
    /// IAS (m/s) flap limits for the combat / takeoff / landing settings.
    pub flap_speed_limits: [f32; 3],

    // --- Damage ---
    /// Hit points given to every section.
    pub max_health: f32,

    // --- Armament ---
    /// Offensive guns.
    pub guns: Vec<GunSpec>,

    // --- Looks / model ---
    pub body_color: Color,
    /// Fuselage length (m).
    pub length: f32,
    /// Wing chord (m).
    pub wing_chord: f32,
    /// Tailplane span (m).
    pub tail_span: f32,
    /// Optional glTF/GLB model that replaces the procedural mesh.
    pub model: Option<String>,
    /// A boolean-modelled mesh (union / subtract / intersect primitives).
    pub solid: openthunder::solid::Solid,
}

/// Registry of every aircraft type the game knows about.
///
/// Inserted as a resource at startup. Look types up by name.
#[derive(Resource, Default)]
pub struct AircraftRegistry {
    pub specs: Vec<AircraftSpec>,
}

impl AircraftRegistry {
    pub fn get(&self, name: &str) -> Option<&AircraftSpec> {
        self.specs.iter().find(|spec| spec.name == name)
    }

    pub fn names(&self) -> Vec<&str> {
        self.specs.iter().map(|spec| spec.name.as_str()).collect()
    }
}

/// Control surface inputs, each in `[-1.0, 1.0]`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    /// +1 = nose up.
    pub pitch: f32,
    /// +1 = roll right.
    pub roll: f32,
    /// +1 = nose right.
    pub yaw: f32,
}

/// Flap position, as in War Thunder's combat / takeoff / landing settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlapSetting {
    Up,
    Combat,
    Takeoff,
    Landing,
}

impl FlapSetting {
    /// 0.0 (up) .. 1.0 (full landing flaps).
    pub fn factor(self) -> f32 {
        match self {
            FlapSetting::Up => 0.0,
            FlapSetting::Combat => 0.33,
            FlapSetting::Takeoff => 0.66,
            FlapSetting::Landing => 1.0,
        }
    }

    /// One step more flaps.
    pub fn more(self) -> Self {
        match self {
            FlapSetting::Up => FlapSetting::Combat,
            FlapSetting::Combat => FlapSetting::Takeoff,
            FlapSetting::Takeoff | FlapSetting::Landing => FlapSetting::Landing,
        }
    }

    /// One step fewer flaps.
    pub fn less(self) -> Self {
        match self {
            FlapSetting::Landing => FlapSetting::Takeoff,
            FlapSetting::Takeoff => FlapSetting::Combat,
            FlapSetting::Combat | FlapSetting::Up => FlapSetting::Up,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FlapSetting::Up => "up",
            FlapSetting::Combat => "combat",
            FlapSetting::Takeoff => "takeoff",
            FlapSetting::Landing => "landing",
        }
    }
}

/// Runtime state of a flying aircraft.
#[derive(Component, Clone, Debug)]
pub struct Aircraft {
    pub kit: crate::rewards::FlightKit,
    pub spec: AircraftSpec,

    /// Velocity in world space, m/s.
    pub velocity: Vec3,
    /// Body angular velocity in rad/s, ordered `(pitch about +X, yaw about +Y, roll about +Z)`.
    pub angular_velocity: Vec3,
    /// Rate of change of [`Aircraft::angular_velocity`] (rad/s²). Used by the
    /// mouse-aim instructor's predictive controller.
    pub angular_acceleration: Vec3,
    /// Throttle, `0.0..=1.0`.
    pub throttle: f32,
    /// Current commanded control inputs.
    pub controls: Controls,
    /// Actual deflected control surface positions (slew-rate limited at `control_slew_rate`, WT `MaxDv`).
    pub surface_controls: Controls,
    /// AI or probe auto-fire request (player fire comes from input devices).
    pub trigger: bool,

    /// War emergency power engaged.
    pub wep: bool,
    /// WEP heat, `0.0..=1.0`; at 1.0 WEP cuts out until it cools.
    pub wep_heat: f32,
    /// Selected flap setting.
    pub flaps: FlapSetting,
    /// Actual flap position, `0.0..=1.0` (moves toward the selected setting).
    pub flap_position: f32,

    // --- Landing gear ---
    /// Whether the gear is selected down.
    pub gear_down: bool,
    /// Gear position, `0.0` (up) .. `1.0` (down).
    pub gear_position: f32,
    /// Whether the wheels are on the ground.
    pub on_ground: bool,
    /// Instructor pitch trim: the angle of attack held when hands-off.
    pub trim_alpha: f32,

    /// Remaining rounds per gun (see `spec.guns`).
    pub ammo: Vec<u32>,
    /// Time until each gun can fire again, seconds.
    pub fire_timer: Vec<f32>,
    /// Normalized gun barrel heat, `0.0` (cool) .. `1.0` (jammed/overheated).
    pub gun_heat: f32,
    /// True after barrel heat hits `1.0` until cooled below `0.42`.
    pub gun_overheated: bool,
    /// Multiplier for barrel heat dissipation (enhanced by Roguelike rewards).
    pub gun_cooling_mult: f32,

    // --- Derived, refreshed every physics step (used by the HUD) ---
    pub airspeed: f32,
    /// Indicated airspeed, m/s.
    pub ias: f32,
    /// Angle of attack, radians.
    pub alpha: f32,
    /// Sideslip angle, radians.
    pub beta: f32,
    /// Signed load factor in g (positive = pulling, negative = pushing).
    pub g_load: f32,

    // --- Pilot physiology (see `pilot.rs`) ---
    /// Positive-g blackout veil, `0.0` (clear) .. `1.0` (unconscious).
    pub blackout: f32,
    /// Negative-g redout veil, `0.0` (clear) .. `1.0` (unconscious).
    pub redout: f32,
    /// Pilot stamina, `1.0` (fresh) .. `0.0` (exhausted). Low stamina lowers
    /// the pilot's g tolerance.
    pub stamina: f32,
}

impl Aircraft {
    pub fn new(spec: AircraftSpec) -> Self {
        let trim_alpha = spec.trim_alpha;
        let ammo = spec.guns.iter().map(|gun| gun.ammo).collect();
        let fire_timer = vec![0.0; spec.guns.len()];
        Self {
            spec,
            kit: Default::default(),
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            angular_acceleration: Vec3::ZERO,
            throttle: 0.8,
            controls: Controls::default(),
            surface_controls: Controls::default(),
            trigger: false,
            wep: false,
            wep_heat: 0.0,
            flaps: FlapSetting::Up,
            flap_position: 0.0,
            gear_down: false,
            gear_position: 0.0,
            on_ground: false,
            trim_alpha,
            ammo,
            fire_timer,
            gun_heat: 0.0,
            gun_overheated: false,
            gun_cooling_mult: 1.0,
            airspeed: 0.0,
            ias: 0.0,
            alpha: 0.0,
            beta: 0.0,
            g_load: 1.0,
            blackout: 0.0,
            redout: 0.0,
            stamina: 1.0,
        }
    }

    /// World-space forward direction (the nose), for a given orientation.
    pub fn forward(rotation: Quat) -> Vec3 {
        rotation * Vec3::NEG_Z
    }
}

/// Marks the aircraft the player is currently controlling.
#[derive(Component)]
pub struct PlayerControlled;

/// Marks a spinning propeller visual.
#[derive(Component)]
pub struct Propeller {
    pub angle: f32,
}

/// Where a freshly spawned aircraft appears.
pub const START_POSITION: Vec3 = Vec3::new(0.0, 1000.0, 0.0);

/// Builds a runtime [`AircraftSpec`] from a plane config — either one of the
/// built-in defaults or one received from a server.
impl AircraftSpec {
    pub fn from_config(config: &PlaneConfig) -> Self {
        Self {
            name: config.name.clone(),
            is_jet: config.is_jet,
            mass: config.mass,
            wing_area: config.wing_area,
            wing_span: config.wing_span,
            max_power: config.max_power,
            static_thrust: config.static_thrust,
            prop_efficiency: config.prop_efficiency,
            has_wep: config.has_wep,
            wep_multiplier: config.wep_multiplier,
            wep_manifold_ratio: config.wep_manifold_ratio,
            ram_air_factor: config.ram_air_factor,
            engine_friction: config.engine_friction,
            critical_altitude: config.critical_altitude,
            altitude_power_falloff: config.altitude_power_falloff,
            cl0: config.cl0,
            cl_slope: config.cl_slope,
            cl_max: config.cl_max,
            cl_min: config.cl_min,
            stall_aoa: config.stall_aoa,
            stall_aoa_neg: config.stall_aoa_neg,
            cd0: config.cd0,
            oswald: config.oswald,
            cl_flap: config.cl_flap,
            cd_flap: config.cd_flap,
            mach_crit: config.mach_crit,
            trim_alpha: config.trim_alpha,
            pitch_rate: config.pitch_rate,
            yaw_rate: config.yaw_rate,
            roll_rate: config.roll_rate,
            pitch_stability: config.pitch_stability,
            yaw_stability: config.yaw_stability,
            control_ref_speed: config.control_ref_speed,
            aileron_effective_speed: config.aileron_effective_speed,
            aileron_power_loss: config.aileron_power_loss,
            elevator_effective_speed: config.elevator_effective_speed,
            elevator_power_loss: config.elevator_power_loss,
            rudder_effective_speed: config.rudder_effective_speed,
            rudder_power_loss: config.rudder_power_loss,
            control_slew_rate: config.control_slew_rate,
            responsiveness: config.responsiveness,
            pitch_damping: config.pitch_damping,
            yaw_damping: config.yaw_damping,
            roll_damping: config.roll_damping,
            cruise_speed: config.cruise_speed,
            stiffening_onset_ias: config.stiffening_onset_ias,
            stiffening_mach: config.stiffening_mach,
            max_ias: config.max_ias,
            g_limit: config.g_limit,
            prop_torque: config.prop_torque,
            flap_speed_limits: config.flap_speed_limits,
            max_health: config.max_health,
            guns: config
                .guns
                .iter()
                .map(|gun| GunSpec {
                    name: gun.name.clone(),
                    caliber_mm: gun.caliber_mm,
                    rounds_per_second: gun.rounds_per_second,
                    muzzle_velocity: gun.muzzle_velocity,
                    damage: gun.damage,
                    spread: gun.spread,
                    muzzles: gun
                        .muzzles
                        .iter()
                        .map(|muzzle| Vec3::new(muzzle[0], muzzle[1], muzzle[2]))
                        .collect(),
                    ammo: gun.ammo,
                })
                .collect(),
            body_color: Color::srgb(
                config.body_color[0],
                config.body_color[1],
                config.body_color[2],
            ),
            length: config.length,
            wing_chord: config.wing_chord,
            tail_span: config.tail_span,
            model: config.model.clone(),
            solid: config.solid.clone(),
        }
    }
}

pub struct AircraftPlugin;

impl Plugin for AircraftPlugin {
    fn build(&self, app: &mut App) {
        // Built-in planes; replaced by the server's planes when connected.
        let specs = plane_config::default_planes()
            .iter()
            .map(AircraftSpec::from_config)
            .collect();
        app.insert_resource(AircraftRegistry { specs })
            .add_systems(Startup, log_aircraft_types)
            .add_systems(
                Update,
                (spin_propellers, update_gear_visual, queue_aircraft_models),
            );
    }
}

/// Logs the available aircraft types so it is obvious where to add new ones.
fn log_aircraft_types(registry: Res<AircraftRegistry>) {
    info!("Registered aircraft: {}", registry.names().join(", "));
}

/// Spawns an aircraft (root entity + visual children) and returns the root.
pub fn spawn_aircraft(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    aircraft: Aircraft,
    transform: Transform,
) -> Entity {
    spawn_aircraft_with_rank(
        commands,
        meshes,
        materials,
        aircraft,
        transform,
        crate::roguelike::EnemyRank::Regular,
    )
}

/// Spawns an aircraft with optional Mini-Boss / Big Boss ace warpaint accents.
pub fn spawn_aircraft_with_rank(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    aircraft: Aircraft,
    transform: Transform,
    rank: crate::roguelike::EnemyRank,
) -> Entity {
    let spec = aircraft.spec.clone();

    let root = commands
        .spawn((
            transform,
            Visibility::default(),
            aircraft,
            DamageModel::new(spec.max_health),
        ))
        .id();

    spawn_aircraft_model_styled(commands, meshes, materials, &spec, root, rank);
    root
}

/// Build a Bevy `Mesh` from a boolean-modelled solid.
pub fn solid_mesh(solid: &openthunder::solid::Solid, resolution: usize) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let size = (solid.extent() * 2.2).max(1.0);
    let built = solid.mesh(resolution, size);
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, built.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, built.normals)
    .with_inserted_indices(Indices::U32(built.indices))
}

/// Builds the visual model for `spec` as children of `root`.
///
/// Used for both the player's aircraft and remote (multiplayer) ones.
pub fn spawn_aircraft_model(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    spec: &AircraftSpec,
    root: Entity,
) {
    commands.entity(root).insert(crate::spotting::contacts::AirframeSize::from(spec));
    spawn_aircraft_model_styled(
        commands,
        meshes,
        materials,
        spec,
        root,
        crate::roguelike::EnemyRank::Regular,
    );
}

fn spawn_aircraft_model_styled(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    spec: &AircraftSpec,
    root: Entity,
    rank: crate::roguelike::EnemyRank,
) {
    // A boolean-modelled mesh replaces the procedural mesh.
    if !spec.solid.is_empty() {
        let mesh = solid_mesh(&spec.solid, 40);
        let material = materials.add(StandardMaterial {
            base_color: spec.body_color,
            perceptual_roughness: 0.6,
            metallic: 0.15,
            ..default()
        });
        let placeholder_root = commands
        .spawn((
            Transform::IDENTITY,
            Visibility::Inherited,
            crate::wt_assets::ProceduralAircraftVisual,
            ChildOf(root),
        ))
        .id();

    commands.entity(placeholder_root).with_children(|parent| {
            parent.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material),
                Transform::default(),
            ));
        });
        return;
    }
    // A custom glTF model replaces the procedural mesh (queued by
    // `queue_aircraft_models`).
    if spec.model.is_some() {
        return;
    }

    // Queue the authentic unpacked War Thunder `.grp` model + ACL movable-part rig.
    // When a local War Thunder client is present, NEVER spawn the legacy procedural
    // low-poly placeholder at all (eliminating any low-poly -> real-model pop on
    // startup or plane switching). Procedural meshes remain as clean fallback when
    // no War Thunder install is present (e.g. headless CI or unit tests).
    if crate::wt_assets::wt_aircraft_source(&spec.name).is_some() {
        commands
            .entity(root)
            .insert(crate::wt_assets::PendingWtAircraft {
                plane_id: spec.name.clone(),
                rank,
            });
        if crate::wt_assets::wt_assets_available() {
            return;
        }
    }

    let key = spec.name.to_ascii_lowercase();
    let flying_wing = spec.is_jet && key.starts_with("ho 229");
    let wing_engines = flying_wing
        || key.starts_with("me 262")
        || key.contains("meteor")
        || matches!(key.as_str(), "kikka" | "su-9");
    let swept_wing = spec.is_jet && (flying_wing || key.starts_with("f-86") || key.starts_with("mig-15"));
    let is_corsair = key.contains("f4u") || key.contains("corsair") || key.contains("f2a") || key.contains("f8f");
    let is_109 = key.contains("109");
    let is_190_or_ta = key.contains("190") || key.contains("ta 152") || key.contains("ta-152");
    let is_spitfire = key.contains("spitfire") || key.contains("typhoon") || key.contains("tempest");
    let is_zero_or_jp = key.contains("a6m")
        || key.contains("zero")
        || key.contains("ki-")
        || key.contains("j2m")
        || key.contains("n1k");
    let is_biplane = key.contains("i-153") || key.contains("gladiator");
    let is_soviet = key.contains("yak")
        || key.contains("la-")
        || key.contains("lagg")
        || key.contains("i-153")
        || key.contains("i-16")
        || key.contains("i-185");
    let is_mustang = key.contains("p-51") || key.contains("p-47");
    let is_p36 = key.contains("p-36");
    let is_he112 = key.contains("he 112") || key.contains("he-112") || key.contains("he 100");
    let is_hurricane = key.contains("hurricane") || key.contains("gladiator");
    let is_radial = is_corsair
        || is_zero_or_jp
        || is_biplane
        || is_p36
        || key.contains("190 a")
        || key.contains("la-5")
        || key.contains("la-7")
        || key.contains("la-9")
        || key.contains("i-16")
        || key.contains("p-47")
        || key.contains("yak-3u");

    // Authentic per-aircraft historical camo & accent palette, overridden with
    // imperial gold / blazing crimson ace warpaint for Mini-Boss & Big Boss!
    let (base_col, belly_col, nose_col, accent_col) = if spec.is_jet {
        (spec.body_color, Color::srgb(0.54, 0.58, 0.62), spec.body_color, Color::srgb(0.82, 0.16, 0.12))
    } else if is_corsair {
        (
            Color::srgb(0.11, 0.21, 0.36), // US Navy Glossy Sea Blue
            Color::srgb(0.16, 0.26, 0.42),
            Color::srgb(0.09, 0.15, 0.26),
            Color::srgb(0.92, 0.94, 0.96),
        )
    } else if is_mustang {
        (
            Color::srgb(0.76, 0.79, 0.83), // Bare polished aluminum Mustang!
            Color::srgb(0.68, 0.72, 0.78),
            Color::srgb(0.86, 0.18, 0.16), // Red-nose P-51H spinner & cowling
            Color::srgb(0.96, 0.80, 0.18), // Checkerboard yellow trim
        )
    } else if is_p36 {
        (
            Color::srgb(0.68, 0.71, 0.74), // Pre-war US silver aluminum
            Color::srgb(0.60, 0.64, 0.68),
            Color::srgb(0.88, 0.68, 0.16), // Pre-war US yellow-gold cowl
            Color::srgb(0.18, 0.34, 0.74), // US star blue accent
        )
    } else if is_109 || is_190_or_ta || is_he112 {
        (
            Color::srgb(0.30, 0.36, 0.38), // RLM 74/75 Luftwaffe grey-green
            Color::srgb(0.56, 0.63, 0.68), // RLM 76 light blue belly
            Color::srgb(0.94, 0.78, 0.14), // Iconic yellow cowling & rudder
            Color::srgb(0.94, 0.78, 0.14),
        )
    } else if is_spitfire || is_hurricane {
        (
            if key.contains("24") {
                Color::srgb(0.32, 0.37, 0.41) // Post-war Medium Sea Grey Griffon Spitfire!
            } else {
                Color::srgb(0.25, 0.33, 0.22) // RAF Dark Green / Earth
            },
            Color::srgb(0.62, 0.68, 0.64),
            Color::srgb(0.78, 0.80, 0.74),
            Color::srgb(0.84, 0.20, 0.22), // RAF roundel crimson
        )
    } else if is_soviet {
        (
            if key.contains("la-9") {
                Color::srgb(0.46, 0.51, 0.56) // Post-war Soviet blue-grey metal La-9
            } else {
                Color::srgb(0.30, 0.41, 0.26) // VVS AMT-4 Soviet olive green
            },
            Color::srgb(0.54, 0.68, 0.76), // AMT-7 sky-blue belly
            Color::srgb(0.84, 0.16, 0.16), // Red Star nose spinner
            Color::srgb(0.90, 0.16, 0.16), // Iconic Soviet Red Star
        )
    } else if is_zero_or_jp {
        (
            if key.contains("ki-84") {
                Color::srgb(0.26, 0.34, 0.22) // IJA Dark Army Green Ki-84
            } else {
                Color::srgb(0.58, 0.62, 0.56) // IJN/IJA Ame-iro light grey-green
            },
            Color::srgb(0.64, 0.68, 0.62),
            Color::srgb(0.10, 0.11, 0.13), // Matte black radial cowling
            Color::srgb(0.86, 0.14, 0.16), // Iconic crimson Hinomaru roundel
        )
    } else {
        (
            Color::srgb(0.27, 0.34, 0.23), // USAAF Olive Drab (P-40E)
            Color::srgb(0.54, 0.58, 0.56),
            Color::srgb(0.82, 0.18, 0.16),
            Color::srgb(0.90, 0.84, 0.68),
        )
    };

    let (body_mat, accent_mat, nose_mat) = match rank {
        crate::roguelike::EnemyRank::Regular => (
            materials.add(StandardMaterial {
                base_color: base_col,
                perceptual_roughness: 0.52,
                metallic: 0.22,
                ..default()
            }),
            materials.add(StandardMaterial {
                base_color: accent_col,
                perceptual_roughness: 0.45,
                metallic: 0.15,
                ..default()
            }),
            materials.add(StandardMaterial {
                base_color: nose_col,
                perceptual_roughness: 0.48,
                metallic: 0.25,
                ..default()
            }),
        ),
        crate::roguelike::EnemyRank::MiniBoss => (
            materials.add(StandardMaterial {
                base_color: base_col.mix(&Color::srgb(0.18, 0.14, 0.10), 0.35),
                perceptual_roughness: 0.38,
                metallic: 0.36,
                ..default()
            }),
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.98, 0.74, 0.18),
                emissive: LinearRgba::rgb(0.55, 0.34, 0.04),
                perceptual_roughness: 0.30,
                metallic: 0.55,
                ..default()
            }),
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.96, 0.70, 0.14),
                emissive: LinearRgba::rgb(0.40, 0.25, 0.03),
                perceptual_roughness: 0.35,
                metallic: 0.45,
                ..default()
            }),
        ),
        crate::roguelike::EnemyRank::BigBoss => (
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.16, 0.14, 0.18),
                perceptual_roughness: 0.34,
                metallic: 0.45,
                ..default()
            }),
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.98, 0.18, 0.24),
                emissive: LinearRgba::rgb(1.15, 0.14, 0.18),
                perceptual_roughness: 0.28,
                metallic: 0.40,
                ..default()
            }),
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.96, 0.72, 0.18),
                emissive: LinearRgba::rgb(0.60, 0.36, 0.04),
                perceptual_roughness: 0.30,
                metallic: 0.55,
                ..default()
            }),
        ),
    };

    let belly_mat = materials.add(StandardMaterial {
        base_color: belly_col,
        perceptual_roughness: 0.58,
        metallic: 0.18,
        ..default()
    });
    let dark = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.11, 0.13),
        perceptual_roughness: 0.42,
        metallic: 0.35,
        ..default()
    });
    let glass = materials.add(StandardMaterial {
        base_color: Color::srgba(0.42, 0.68, 0.82, 0.58),
        perceptual_roughness: 0.08,
        metallic: 0.12,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let len = spec.length.max(7.5);
    let half_len = len * 0.5;
    let span = spec.wing_span.max(8.5);
    let chord = spec.wing_chord.max(1.5);
    let tail_span = spec.tail_span.max(2.8);

    // Sculpted procedural meshes: tapered fuselage segments, cowling, airfoil wings, roundels!
    let main_fuse = meshes.add(Cylinder::new(0.58, len * 0.46));
    let nose_cowl = meshes.add(Cylinder::new(if is_radial { 0.62 } else { 0.50 }, len * 0.24));
    let tail_cone = if spec.is_jet && !wing_engines {
        meshes.add(ConicalFrustum {
            radius_top: 0.48,
            radius_bottom: 0.55,
            height: len * 0.36,
        })
    } else {
        meshes.add(Cone::new(0.55, len * 0.48))
    };
    let canopy_mesh = meshes.add(Sphere::new(0.46));
    let canopy_frame = meshes.add(Cuboid::new(0.62, 0.22, 1.55));
    let roundel = meshes.add(Cylinder::new(0.56, 0.05));
    let tailplane = meshes.add(Cuboid::new(tail_span, 0.13, 0.92));
    let fin = meshes.add(Cuboid::new(0.16, 1.45, 1.15));
    let rudder_tip = meshes.add(Cuboid::new(0.17, 1.25, 0.48));
    let strut = meshes.add(Cuboid::new(0.12, 0.9, 0.12));
    let wheel = meshes.add(Cylinder::new(0.28, 0.18));

    let placeholder_root = commands
        .spawn((
            Transform::IDENTITY,
            Visibility::Inherited,
            crate::wt_assets::ProceduralAircraftVisual,
            ChildOf(root),
        ))
        .id();

    commands.entity(placeholder_root).with_children(|parent| {
        // --- Sculpted Multi-Section Fuselage (aligned along -Z forward) ---
        let rx_90 = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        // Main center fuselage
        parent.spawn((
            Mesh3d(main_fuse),
            MeshMaterial3d(body_mat.clone()),
            Transform::from_xyz(0.0, 0.0, -len * 0.04)
                .with_rotation(rx_90)
                .with_scale(Vec3::new(0.92, 1.0, 1.12)),
        ));
        // Forward engine cowling
        parent.spawn((
            Mesh3d(nose_cowl),
            MeshMaterial3d(nose_mat.clone()),
            Transform::from_xyz(0.0, -0.02, -len * 0.34)
                .with_rotation(rx_90)
                .with_scale(Vec3::new(0.95, 1.0, 1.04)),
        ));
        // P-40E iconic deep chin radiator scoop under nose (or P-51H belly radiator scoop!)
        if key.contains("p-40") {
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.68, 0.48, 1.75))),
                MeshMaterial3d(belly_mat.clone()),
                Transform::from_xyz(0.0, -0.46, -len * 0.30),
            ));
        } else if is_mustang {
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.62, 0.44, 1.95))),
                MeshMaterial3d(belly_mat.clone()),
                Transform::from_xyz(0.0, -0.52, len * 0.06),
            ));
        }
        // Tapered rear tailboom cone pointing toward +Z
        parent.spawn((
            Mesh3d(tail_cone),
            MeshMaterial3d(body_mat.clone()),
            Transform::from_xyz(0.0, 0.04, len * 0.31)
                .with_rotation(rx_90)
                .with_scale(Vec3::new(0.84, 1.0, 1.08)),
        ));
        // Belly fairing strip
        parent.spawn((
            Mesh3d(meshes.add(Cuboid::new(0.74, 0.24, len * 0.56))),
            MeshMaterial3d(belly_mat.clone()),
            Transform::from_xyz(0.0, -0.46, -len * 0.02),
        ));

        // --- Streamlined Cockpit Canopy ---
        parent.spawn((
            Mesh3d(canopy_mesh),
            MeshMaterial3d(glass),
            Transform::from_xyz(0.0, 0.52, -len * 0.04).with_scale(Vec3::new(0.95, 0.92, 2.35)),
        ));
        parent.spawn((
            Mesh3d(canopy_frame),
            MeshMaterial3d(dark.clone()),
            Transform::from_xyz(0.0, 0.42, -len * 0.03),
        ));

        // --- Authentic Wing Planforms per Aircraft Archetype ---
        if swept_wing {
            let sweep = if flying_wing { 0.38_f32 } else { 0.55 };
            let panel = meshes.add(Cuboid::new(span * 0.5 / sweep.cos(), 0.18, chord));
            for side in [-1.0, 1.0] {
                parent.spawn((
                    Mesh3d(panel.clone()),
                    MeshMaterial3d(body_mat.clone()),
                    Transform::from_xyz(side * span * 0.25, -0.1, span * 0.25 * sweep.tan() - chord * 0.5)
                        .with_rotation(Quat::from_rotation_y(-side * sweep)),
                ));
            }
        } else if is_biplane {
            // Iconic I-153 Chaika Gull-Upper Biplane Wings + Interplane Struts!
            let upper_w = meshes.add(Cuboid::new(span * 0.96, 0.14, chord * 0.96));
            let lower_w = meshes.add(Cuboid::new(span * 0.78, 0.14, chord * 0.84));
            let i_strut = meshes.add(Cuboid::new(0.08, 1.18, 0.18));
            parent.spawn((
                Mesh3d(upper_w),
                MeshMaterial3d(body_mat.clone()),
                Transform::from_xyz(0.0, 0.86, -0.35),
            ));
            parent.spawn((
                Mesh3d(lower_w),
                MeshMaterial3d(body_mat.clone()),
                Transform::from_xyz(0.0, -0.26, -0.10),
            ));
            for side in [-1.0_f32, 1.0] {
                parent.spawn((
                    Mesh3d(i_strut.clone()),
                    MeshMaterial3d(dark.clone()),
                    Transform::from_xyz(side * span * 0.31, 0.30, -0.22),
                ));
                parent.spawn((
                    Mesh3d(roundel.clone()),
                    MeshMaterial3d(accent_mat.clone()),
                    Transform::from_xyz(side * span * 0.34, 0.94, -0.35),
                ));
            }
        } else if is_corsair {
            // Iconic F4U-4 Inverted Gull Wings!
            let inner_mesh = meshes.add(Cuboid::new(span * 0.22, 0.20, chord * 1.04));
            let outer_mesh = meshes.add(Cuboid::new(span * 0.33, 0.16, chord * 0.80));
            for side in [-1.0_f32, 1.0] {
                parent.spawn((
                    Mesh3d(inner_mesh.clone()),
                    MeshMaterial3d(body_mat.clone()),
                    Transform::from_xyz(side * span * 0.12, -0.26, -0.15)
                        .with_rotation(Quat::from_rotation_z(-side * 0.24)),
                ));
                parent.spawn((
                    Mesh3d(outer_mesh.clone()),
                    MeshMaterial3d(body_mat.clone()),
                    Transform::from_xyz(side * span * 0.35, -0.10, -0.05)
                        .with_rotation(Quat::from_rotation_z(side * 0.14)),
                ));
                // White Navy star stripe on outer wing
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(1.3, 0.05, 0.52))),
                    MeshMaterial3d(accent_mat.clone()),
                    Transform::from_xyz(side * span * 0.34, 0.01, -0.05)
                        .with_rotation(Quat::from_rotation_z(side * 0.14)),
                ));
            }
        } else if is_spitfire {
            // Iconic Spitfire Elliptical Multi-Segment Tapered Wings!
            let inner_w = meshes.add(Cuboid::new(span * 0.48, 0.19, chord * 1.05));
            let mid_w = meshes.add(Cuboid::new(span * 0.78, 0.15, chord * 0.78));
            let tip_w = meshes.add(Cuboid::new(span * 0.98, 0.11, chord * 0.46));
            for (m, z) in [(inner_w, -0.15), (mid_w, -0.08), (tip_w, 0.02)] {
                parent.spawn((
                    Mesh3d(m),
                    MeshMaterial3d(body_mat.clone()),
                    Transform::from_xyz(0.0, -0.14, z),
                ));
            }
            for side in [-1.0_f32, 1.0] {
                parent.spawn((
                    Mesh3d(roundel.clone()),
                    MeshMaterial3d(accent_mat.clone()),
                    Transform::from_xyz(side * span * 0.32, -0.04, -0.05),
                ));
            }
        } else {
            // Tapered WWII Fighter Wings (Bf 109 / P-40E / A6M3 Zero)
            let root_w = meshes.add(Cuboid::new(span * 0.44, 0.20, chord * 1.02));
            let outer_w = meshes.add(Cuboid::new(span * 0.34, 0.15, chord * 0.74));
            let tip_w = meshes.add(Cuboid::new(span * 0.14, 0.11, chord * 0.48));
            parent.spawn((
                Mesh3d(root_w),
                MeshMaterial3d(body_mat.clone()),
                Transform::from_xyz(0.0, -0.16, -0.18),
            ));
            for side in [-1.0_f32, 1.0] {
                parent.spawn((
                    Mesh3d(outer_w.clone()),
                    MeshMaterial3d(body_mat.clone()),
                    Transform::from_xyz(side * span * 0.34, -0.08, -0.10)
                        .with_rotation(Quat::from_rotation_z(side * 0.09)),
                ));
                parent.spawn((
                    Mesh3d(tip_w.clone()),
                    MeshMaterial3d(
                        if matches!(rank, crate::roguelike::EnemyRank::Regular) {
                            body_mat.clone()
                        } else {
                            accent_mat.clone()
                        },
                    ),
                    Transform::from_xyz(side * span * 0.48, 0.0, -0.02)
                        .with_rotation(Quat::from_rotation_z(side * 0.09)),
                ));
                // Wing insignia roundel / bar
                parent.spawn((
                    Mesh3d(roundel.clone()),
                    MeshMaterial3d(accent_mat.clone()),
                    Transform::from_xyz(side * span * 0.33, 0.03, -0.10)
                        .with_rotation(Quat::from_rotation_z(side * 0.09)),
                ));
            }
        }

        if !flying_wing {
            // --- Tailplane, Vertical Stabilizer & Accent Rudder ---
            parent.spawn((
                Mesh3d(tailplane),
                MeshMaterial3d(body_mat.clone()),
                Transform::from_xyz(0.0, 0.22, half_len - 0.65),
            ));
            parent.spawn((
                Mesh3d(fin),
                MeshMaterial3d(body_mat.clone()),
                Transform::from_xyz(0.0, 0.85, half_len - 0.70),
            ));
            parent.spawn((
                Mesh3d(rudder_tip),
                MeshMaterial3d(accent_mat.clone()),
                Transform::from_xyz(0.0, 0.84, half_len - 0.08),
            ));
            // Rear fuselage tactical band (Spitfire / Boss stripe)
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.42, 0.55))),
                MeshMaterial3d(accent_mat.clone()),
                Transform::from_xyz(0.0, 0.04, half_len * 0.48).with_rotation(rx_90),
            ));
        }

        if spec.is_jet {
            // Standalone visuals still need to distinguish jet intakes from propeller hubs.
            if wing_engines {
                let offset = span * if flying_wing { 0.08 } else { 0.18 };
                let pod = meshes.add(Cylinder::new(0.43, len * 0.38));
                let opening = meshes.add(Cylinder::new(0.35, 0.08));
                for x in [-offset, offset] {
                    parent.spawn((
                        Mesh3d(pod.clone()),
                        MeshMaterial3d(body_mat.clone()),
                        Transform::from_xyz(x, -0.22, 0.0).with_rotation(rx_90),
                    ));
                    for z in [-0.19 * len, 0.19 * len] {
                        parent.spawn((
                            Mesh3d(opening.clone()),
                            MeshMaterial3d(dark.clone()),
                            Transform::from_xyz(x, -0.22, z).with_rotation(rx_90),
                        ));
                    }
                }
            } else {
                let opening = meshes.add(Cylinder::new(0.36, 0.12));
                for z in [-0.46 * len, 0.49 * len] {
                    parent.spawn((
                        Mesh3d(opening.clone()),
                        MeshMaterial3d(dark.clone()),
                        Transform::from_xyz(0.0, 0.0, z).with_rotation(rx_90),
                    ));
                }
            }
        } else {
            let prop_blur = materials.add(StandardMaterial {
                base_color: Color::srgba(0.14, 0.15, 0.16, 0.26),
                perceptual_roughness: 0.2,
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });
            let spinner_mesh = meshes.add(Cone::new(0.32, 0.72));
            let blade = meshes.add(Cuboid::new(0.11, 1.55, 0.05));
            let blur_disc = meshes.add(Cylinder::new(1.52, 0.03));
            // --- Nose Spinner + 3-Blade Propeller + Translucent Blur Disc ---
            parent
                .spawn((
                    Transform::from_xyz(0.0, -0.02, -(half_len + 0.10)),
                    Visibility::default(),
                    Propeller { angle: 0.0 },
                ))
                .with_children(|hub| {
                    hub.spawn((
                        Mesh3d(spinner_mesh),
                        MeshMaterial3d(nose_mat.clone()),
                        Transform::from_xyz(0.0, 0.0, -0.25)
                            .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                    ));
                    hub.spawn((
                        Mesh3d(blur_disc),
                        MeshMaterial3d(prop_blur),
                        Transform::from_xyz(0.0, 0.0, 0.02)
                            .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                    ));
                    for index in 0..3 {
                        let rotation =
                            Quat::from_rotation_z(index as f32 * std::f32::consts::TAU / 3.0);
                        hub.spawn((
                            Mesh3d(blade.clone()),
                            MeshMaterial3d(dark.clone()),
                            Transform::from_rotation(rotation)
                                .with_translation(rotation * Vec3::new(0.0, 0.78, 0.0)),
                        ));
                    }
                });
        }

        // --- Retractable Landing Gear ---
        parent
            .spawn((Transform::default(), Visibility::default(), GearVisual))
            .with_children(|gear| {
                for side in [-1.0f32, 1.0] {
                    gear.spawn((
                        Mesh3d(strut.clone()),
                        MeshMaterial3d(dark.clone()),
                        Transform::from_xyz(side * 1.15, -0.7, -0.2),
                    ));
                    gear.spawn((
                        Mesh3d(wheel.clone()),
                        MeshMaterial3d(dark.clone()),
                        Transform::from_xyz(side * 1.15, -1.35, -0.2)
                            .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                    ));
                }
            });
    });
}

/// Marks the retractable landing-gear group of an aircraft model.
#[derive(Component)]
pub struct GearVisual;

/// Extend or retract the gear group as the aircraft's gear position changes.
fn update_gear_visual(
    aircraft: Query<&Aircraft>,
    parents: Query<&ChildOf>,
    mut gear: Query<(&ChildOf, &mut Transform, &mut Visibility), With<GearVisual>>,
) {
    for (child_of, mut transform, mut visibility) in &mut gear {
        let parent_ac = aircraft.get(child_of.parent()).ok().or_else(|| {
            parents
                .get(child_of.parent())
                .ok()
                .and_then(|gp| aircraft.get(gp.parent()).ok())
        });
        // Remote players do not network their gear, so default to down.
        let position = parent_ac.map(|aircraft| aircraft.gear_position).unwrap_or(1.0);
        *visibility = if position < 0.1 {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        // Slide the legs up into the fuselage as they retract.
        transform.translation.y = 1.2 * (1.0 - position);
    }
}

/// Queue a plane's custom glTF model the first time we see its entity.
fn queue_aircraft_models(
    mut commands: Commands,
    aircraft: Query<(Entity, &Aircraft), Added<Aircraft>>,
) {
    for (entity, aircraft) in &aircraft {
        if let Some(model) = &aircraft.spec.model {
            crate::models::queue_model(&mut commands, entity, model);
        }
    }
}

/// Spin the propeller visual at a rate proportional to engine throttle.
fn spin_propellers(
    time: Res<Time>,
    real: Res<Time<Real>>,
    menu: Option<Res<crate::menu::GameMenu>>,
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    player: Query<&Aircraft, With<PlayerControlled>>,
    mut propellers: Query<(&mut Transform, &mut Propeller)>,
) {
    let throttle = player.single().map(|ac| ac.throttle).unwrap_or(0.0);
    let dt = if run.as_deref().is_some_and(|r| r.phase == crate::roguelike::RunPhase::BossIntro)
        && !menu.as_deref().is_some_and(|m| m.open)
    {
        real.delta_secs().min(0.075)
    } else {
        time.delta_secs()
    };
    let spin_rate = 30.0 + throttle * 80.0; // rad/s (purely cosmetic)
    for (mut transform, mut propeller) in &mut propellers {
        // Wrap the angle so it never loses precision during long flights.
        propeller.angle =
            (propeller.angle + spin_rate * dt).rem_euclid(std::f32::consts::TAU);
        transform.rotation = Quat::from_rotation_z(propeller.angle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openthunder::planes::PLANES;

    #[test]
    fn built_in_jet_models_have_no_propeller() {
        let configs = plane_config::default_planes();
        for id in ["Me 262 C-2b", "Ho 229 V3", "F-86A-5", "MiG-9", "P-40E Warhawk"] {
            let spec = AircraftSpec::from_config(configs.iter().find(|c| c.name == id).unwrap());
            let mut world = World::new();
            let root = world.spawn_empty().id();
            spawn_aircraft_model(
                &mut world.commands(),
                &mut Assets::default(),
                &mut Assets::default(),
                &spec,
                root,
            );
            world.flush();
            assert!(world.query::<&Mesh3d>().iter(&world).count() > 0, "{id}");
            assert_eq!(world.query::<&Propeller>().iter(&world).count(), usize::from(!spec.is_jet), "{id}");
        }
    }

    /// Every plane offered by the launcher must have a spec in the game registry,
    /// and vice versa.
    #[test]
    fn registry_matches_plane_list() {
        let specs: Vec<AircraftSpec> = plane_config::default_planes()
            .iter()
            .map(AircraftSpec::from_config)
            .collect();
        let registry = AircraftRegistry {
            specs: specs.clone(),
        };
        for plane in PLANES.iter() {
            assert!(
                registry.get(plane.id).is_some(),
                "PLANES lists '{}' but the registry has no spec for it",
                plane.id
            );
        }
        assert_eq!(specs.len(), PLANES.len(), "registry/PLANES length mismatch");
    }

    /// Sanity-check that each aircraft's numbers are physically reasonable
    /// (covering ultralight biplanes like Po-2 through Tu-4 heavy bombers & Su-34 supersonic jets).
    #[test]
    fn aircraft_specs_are_sane() {
        for config in plane_config::default_planes() {
            let spec = AircraftSpec::from_config(&config);
            assert!(spec.mass > 700.0 && spec.mass < 50_000.0, "{}", spec.name);
            assert!(
                spec.max_power > 75_000.0 || spec.static_thrust > 8_000.0,
                "{}",
                spec.name
            );
            assert!(spec.g_limit >= 5.5, "{}", spec.name);
            assert!(spec.max_ias > 65.0, "{}", spec.name);
            assert!(!spec.guns.is_empty(), "{}", spec.name);
            assert!(
                spec.flap_speed_limits[0] >= spec.flap_speed_limits[1]
                    && spec.flap_speed_limits[1] >= spec.flap_speed_limits[2],
                "{}",
                spec.name
            );
        }
    }
}
