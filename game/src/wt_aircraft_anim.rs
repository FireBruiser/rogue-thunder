//! Live skeletal animation & movable-part controller for unpacked War Thunder
//! aircraft models.
//!
//! Drives **every movable aircraft mechanism** directly from the aircraft's
//! 6-DoF physics & damage state using War Thunder's real `.grp` skeleton
//! (`GeomNodeTree` exact 3D swept/dihedral hinge axes) AND decoded `ANIM`
//! v0x300 (ACL v2.1.0) keyframe tracks:
//! - Ailerons (`aileron_l/r`, `aileron1..4_l/r`, `flaperon*`, `elevon*`, `aileron*_traction`)
//! - Elevators (`elevator`, `elevator0..5`, `elevator*_traction`)
//! - Rudders (`rudder`, `rudder0..1`, `rudder*_traction`)
//! - Flaps (`flap_l/r`, `flap1..5_l/r`, `flap_airbrake*`) — ACL keyframes + exact hinge fallback
//! - Leading-edge auto-slats (`slat_l`, `slat_r`) — AoA/low-IAS deployment
//! - Airbrakes / dive brakes (`airbrake*`)
//! - Full retractable landing gear struts, linkages & bay doors (`gear_l*`, `gear_r*`, `gear_c*`) via ACL keyframes
//! - Rolling wheels (`wheel_l`, `wheel_r`, `wheel_c`) spinning with ground speed
//! - Carrier tailhook (`hook`, `hook_catch`)
//! - Propeller spin (`prop01..03_*`), cooling fan (`fan01_*`), and authentic WT RPM blur-disc switching + damaged bent blades (`prop01_*_dmg`)
//! - Engine/oil radiator shutters (`radiator*`, `radiator_oil*`) driven by throttle/WEP/heat
//! - Cockpit canopy (`blister*`, `cockpit_blister`) — closed in flight, opens on ground/hangar/bailout
//! - Gun muzzle flashes (`flare1..17`) and exhaust flames (`fire1_*`)
//! - Structural wing/tail severance visibility tied directly to [`DamageModel`]

use std::sync::Arc;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use wt_unpack::anim::{AircraftAnim, DagorPrs};

use crate::aircraft::Aircraft;
use crate::damage::{AircraftPart, DamageModel};
use crate::roguelike::{EnemyRank, RoguelikeRun, RunPhase};
use crate::wt_assets::CachedWtAircraft;

/// Functional category of a War Thunder aircraft skeleton node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WtNodeRole {
    Static,
    AileronLeft,
    AileronRight,
    Elevator,
    Rudder,
    FlapLeft,
    FlapRight,
    SlatLeft,
    SlatRight,
    Airbrake,
    Gear,
    Wheel,
    PropBlades,
    PropSlowBlur,
    PropFastBlur,
    PropSideBlur,
    PropDamaged,
    CoolingFan,
    Radiator,
    Canopy,
    Hook,
    MuzzleFlare,
    ExhaustFire,
    JetFlame,
    OrdnancePylon,
    WingLeftOuter,
    WingRightOuter,
    TailSection,
}

impl WtNodeRole {
    pub fn classify(raw_name: &str) -> Self {
        let n = raw_name.to_ascii_lowercase();
        if n.starts_with("flare") {
            return Self::MuzzleFlare;
        }
        if n.starts_with("jet_flame") || n.starts_with("afterburner") {
            return Self::JetFlame;
        }
        if n.starts_with("fire") && n.contains('_') {
            return Self::ExhaustFire;
        }
        if n.starts_with("pylon_bomb")
            || n.starts_with("pylon_rocket")
            || n.starts_with("bomb")
            || n.starts_with("rocket")
        {
            return Self::OrdnancePylon;
        }
        if n.starts_with("prop") {
            if n.contains("_dmg") {
                return Self::PropDamaged;
            }
            if n.starts_with("prop_side") {
                return Self::PropSideBlur;
            }
            if n.starts_with("prop03") {
                return Self::PropFastBlur;
            }
            if n.starts_with("prop02") {
                return Self::PropSlowBlur;
            }
            return Self::PropBlades;
        }
        if n.starts_with("fan0") || n.starts_with("fan_") {
            return Self::CoolingFan;
        }
        if n.starts_with("wheel") {
            return Self::Wheel;
        }
        if n.starts_with("gear_") && !n.ends_with("_dm") {
            return Self::Gear;
        }
        if n.starts_with("aileron") || n.starts_with("flaperon") || n.starts_with("elevon") {
            if n.ends_with("_dm") {
                return Self::Static;
            }
            if n.contains("_l") {
                return Self::AileronLeft;
            }
            if n.contains("_r") {
                return Self::AileronRight;
            }
        }
        if n.starts_with("elevator") && !n.ends_with("_dm") {
            return Self::Elevator;
        }
        if n.starts_with("rudder") && !n.ends_with("_dm") {
            return Self::Rudder;
        }
        if n.starts_with("flap") && !n.ends_with("_dm") {
            if n.contains("_r") {
                return Self::FlapRight;
            }
            return Self::FlapLeft;
        }
        if n.starts_with("slat") && !n.ends_with("_dm") {
            if n.contains("_r") {
                return Self::SlatRight;
            }
            return Self::SlatLeft;
        }
        if n.starts_with("airbrake") || n.starts_with("brake_") {
            if !n.ends_with("_dm") {
                return Self::Airbrake;
            }
        }
        if n.starts_with("radiator") && !n.ends_with("_dm") {
            return Self::Radiator;
        }
        if n.starts_with("blister") || n.contains("cockpit_blister") || n.starts_with("canopy") {
            if !n.ends_with("_dm") {
                return Self::Canopy;
            }
        }
        if n == "hook" || n.starts_with("hook_") {
            return Self::Hook;
        }
        if n == "spar1_l_dm" || n == "spar2_l_dm" || n == "wing1_l_dm" || n == "wing2_l_dm" {
            return Self::WingLeftOuter;
        }
        if n == "spar1_r_dm" || n == "spar2_r_dm" || n == "wing1_r_dm" || n == "wing2_r_dm" {
            return Self::WingRightOuter;
        }
        if n == "tail_dm" || n == "tail" {
            return Self::TailSection;
        }
        Self::Static
    }
}

/// Bind-pose skeleton metadata for one War Thunder aircraft node.
pub struct WtAnimNode {
    pub name: String,
    pub parent: Option<usize>,
    pub pivot_bevy: Vec3,
    pub dagor_wtm: Mat4,
    pub dagor_wtm_inv: Mat4,
    pub dagor_ltm: Mat4,
    pub role: WtNodeRole,
}

/// Live animation rig attached to an aircraft entity whose WT `.grp` model has been spawned.
#[derive(Component)]
pub struct WtAircraftRig {
    pub cached: Arc<CachedWtAircraft>,
    /// One Bevy entity per skeleton node (direct children of the aircraft root, moved by exact FK delta).
    pub node_entities: Vec<Entity>,
    /// Whether each skeleton node actually has visual meshes attached.
    pub node_has_mesh: Vec<bool>,
    /// Cached ancestor damage membership for instant wing/tail severance hiding.
    pub in_left_wing_outer: Vec<bool>,
    pub in_right_wing_outer: Vec<bool>,
    pub in_tail_section: Vec<bool>,
    /// Continuous propeller 3D-blade rotation phase (radians).
    pub prop_angle: f32,
    /// Separate stroboscopic blur-disc rotation phase (radians) so fast prop discs
    /// shimmer smoothly at 60–144 FPS like War Thunder instead of aliasing/freezing.
    pub prop_blur_angle: f32,
    /// Continuous wheel rolling phase (radians).
    pub wheel_angle: f32,
    /// Smoothly filtered radiator shutter opening (`0.0..=1.0`).
    pub radiator_pos: f32,
    /// Smoothly filtered leading-edge auto-slat extension (`0.0..=1.0`).
    pub slat_pos: f32,
    /// Smoothly filtered cockpit canopy opening (`0.0..=1.0`).
    pub canopy_pos: f32,
    /// Remaining seconds to keep muzzle flashes illuminated.
    pub muzzle_flash_timer: f32,
    /// Previous frame ammo count total (to detect exact shots fired!).
    pub last_total_ammo: u32,
    /// Flicker clock for exhaust flames.
    pub exhaust_phase: f32,
    pub has_prop_slow_blur: bool,
    pub has_prop_fast_blur: bool,
    pub has_prop_damaged: bool,
}

/// Reflection matrix `M` mapping Dagor left-handed `(dx, dy, dz)` -> Bevy OpenThunder `(-dz, dy, -dx)`.
/// Satisfies `M * M = I` and `det(M) = -1`.
#[inline]
fn dagor_to_bevy_mat() -> Mat4 {
    Mat4::from_cols(
        Vec4::new(0.0, 0.0, -1.0, 0.0), // Dagor +X (nose) -> Bevy -Z
        Vec4::new(0.0, 1.0, 0.0, 0.0),  // Dagor +Y (up)   -> Bevy +Y
        Vec4::new(-1.0, 0.0, 0.0, 0.0), // Dagor +Z (left) -> Bevy -X
        Vec4::new(0.0, 0.0, 0.0, 1.0),
    )
}

#[inline]
fn prs_to_mat4(prs: DagorPrs) -> Mat4 {
    let q = Quat::from_xyzw(
        prs.rotation[0],
        prs.rotation[1],
        prs.rotation[2],
        prs.rotation[3],
    )
    .normalize();
    let s = Vec3::from(prs.scale);
    let t = Vec3::from(prs.translation);
    Mat4::from_scale_rotation_translation(s, q, t)
}

/// Evaluates Dagor world matrices for all nodes at a uniform ACL sample time `t in [0.0, 1.0]`.
fn eval_dagor_world_at_t(nodes: &[WtAnimNode], anim: &AircraftAnim, t: f32) -> Vec<Mat4> {
    let mut world = vec![Mat4::IDENTITY; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        let local = anim
            .sample(&n.name, t)
            .map(prs_to_mat4)
            .unwrap_or(n.dagor_ltm);
        world[i] = match n.parent {
            Some(p) if p < i => world[p] * local,
            _ => local,
        };
    }
    world
}

fn mat_diff_sq(a: Mat4, b: Mat4) -> f32 {
    let ac = a.to_cols_array();
    let bc = b.to_cols_array();
    ac.iter()
        .zip(bc.iter())
        .map(|(x, y)| (x - y) * (x - y))
        .sum()
}

/// Auto-calibrates whether `t = 1.0` or `t = 0.0` in `<model>_anim` corresponds to the deployed/open
/// state for gear, flaps, canopy, radiators, slats, and tailhook.
pub fn calibrate_anim_directions(
    nodes: &[WtAnimNode],
    anim: Option<&AircraftAnim>,
) -> (bool, bool, bool, bool, bool, bool) {
    let Some(anim) = anim else {
        return (true, true, true, true, true, true);
    };
    let w0 = eval_dagor_world_at_t(nodes, anim, 0.0);
    let w1 = eval_dagor_world_at_t(nodes, anim, 1.0);

    // Gear: whichever endpoint places wheel_l / wheel_r / gear_l LOWER in Dagor Y is gear DOWN (extended)!
    let gear_extended_at_one = {
        let mut y0_sum = 0.0f32;
        let mut y1_sum = 0.0f32;
        let mut cnt = 0usize;
        for (i, n) in nodes.iter().enumerate() {
            if matches!(n.role, WtNodeRole::Wheel) {
                y0_sum += w0[i].w_axis.y;
                y1_sum += w1[i].w_axis.y;
                cnt += 1;
            }
        }
        if cnt > 0 && (y1_sum - y0_sum).abs() > 0.05 {
            y1_sum < y0_sum
        } else {
            // Fallback: compare gear_l world Y or closeness to bind pose.
            let mut g0 = 0.0f32;
            let mut g1 = 0.0f32;
            let mut gcnt = 0usize;
            for (i, n) in nodes.iter().enumerate() {
                if matches!(n.role, WtNodeRole::Gear) && anim.node_moves(&n.name) {
                    g0 += mat_diff_sq(w0[i], n.dagor_wtm);
                    g1 += mat_diff_sq(w1[i], n.dagor_wtm);
                    gcnt += 1;
                }
            }
            if gcnt > 0 { g0 <= g1 } else { true }
        }
    };

    // For flaps, canopy, radiator, slats, hook: whichever endpoint is CLOSER to the clean flight bind pose
    // (`dagor_wtm`) is stowed (0.0), so the opposite endpoint is deployed (1.0)!
    let deployed_at_one_for = |pred: fn(WtNodeRole) -> bool| -> bool {
        let mut d0 = 0.0f32;
        let mut d1 = 0.0f32;
        let mut cnt = 0usize;
        for (i, n) in nodes.iter().enumerate() {
            if pred(n.role) && anim.node_moves(&n.name) {
                d0 += mat_diff_sq(w0[i], n.dagor_wtm);
                d1 += mat_diff_sq(w1[i], n.dagor_wtm);
                cnt += 1;
            }
        }
        if cnt > 0 { d0 <= d1 } else { true }
    };

    let flap_extended_at_one =
        deployed_at_one_for(|r| matches!(r, WtNodeRole::FlapLeft | WtNodeRole::FlapRight));
    let canopy_open_at_one = deployed_at_one_for(|r| matches!(r, WtNodeRole::Canopy));
    let radiator_open_at_one = deployed_at_one_for(|r| matches!(r, WtNodeRole::Radiator));
    let slat_extended_at_one =
        deployed_at_one_for(|r| matches!(r, WtNodeRole::SlatLeft | WtNodeRole::SlatRight));
    let hook_extended_at_one = deployed_at_one_for(|r| matches!(r, WtNodeRole::Hook));

    (
        gear_extended_at_one,
        flap_extended_at_one,
        canopy_open_at_one,
        radiator_open_at_one,
        slat_extended_at_one,
        hook_extended_at_one,
    )
}

/// Spawns the authentic unpacked War Thunder aircraft node hierarchy and attaches [`WtAircraftRig`].
pub fn attach_wt_aircraft_hierarchy(
    commands: &mut Commands,
    root: Entity,
    cached: &Arc<CachedWtAircraft>,
    _rank: EnemyRank,
    aircraft: Option<&Aircraft>,
) {
    let n_count = cached.nodes.len();
    let mut node_entities = Vec::with_capacity(n_count);
    let mut node_has_mesh = vec![false; n_count];
    for sm in &cached.submeshes {
        if sm.node_idx < n_count {
            node_has_mesh[sm.node_idx] = true;
        }
    }

    // Precompute ancestor membership for clean wing/tail damage severance!
    let mut in_left_wing_outer = vec![false; n_count];
    let mut in_right_wing_outer = vec![false; n_count];
    let mut in_tail_section = vec![false; n_count];
    for i in 0..n_count {
        let mut cur = Some(i);
        while let Some(idx) = cur {
            match cached.nodes[idx].role {
                WtNodeRole::WingLeftOuter => in_left_wing_outer[i] = true,
                WtNodeRole::WingRightOuter => in_right_wing_outer[i] = true,
                WtNodeRole::TailSection => in_tail_section[i] = true,
                _ => {}
            }
            cur = cached.nodes[idx].parent;
        }
    }

    // Spawn each skeleton node directly under `root` at its Bevy bind pivot.
    // Every frame our FK solver sets `Transform` from `M * (W_anim * W_bind^-1) * M`,
    // eliminating mirrored-node scale inversions while preserving exact War Thunder kinematics!
    for node in &cached.nodes {
        let initial_vis = match node.role {
            WtNodeRole::MuzzleFlare
            | WtNodeRole::ExhaustFire
            | WtNodeRole::OrdnancePylon
            | WtNodeRole::PropDamaged
            | WtNodeRole::PropSlowBlur
            | WtNodeRole::PropFastBlur
            | WtNodeRole::PropSideBlur => Visibility::Hidden,
            _ => Visibility::Inherited,
        };
        let ent = commands
            .spawn((
                Name::new(format!("wt_node_{}", node.name)),
                Transform::from_translation(node.pivot_bevy),
                initial_vis,
                ChildOf(root),
            ))
            .id();
        node_entities.push(ent);
    }

    for sm in &cached.submeshes {
        let parent = node_entities[sm.node_idx];
        let mat = cached.materials[sm.material_idx].clone();
        let mut ent = commands.spawn((
            Mesh3d(sm.mesh.clone()),
            MeshMaterial3d(mat),
            Transform::IDENTITY,
            Visibility::Inherited,
            ChildOf(parent),
        ));
        if !sm.cast_shadows {
            ent.insert(NotShadowCaster);
        }
    }

    let initial_ammo: u32 = aircraft.map_or(0, |a| a.ammo.iter().copied().sum());
    let has_prop_slow_blur = cached
        .nodes
        .iter()
        .enumerate()
        .any(|(i, n)| node_has_mesh[i] && n.role == WtNodeRole::PropSlowBlur);
    let has_prop_fast_blur = cached
        .nodes
        .iter()
        .enumerate()
        .any(|(i, n)| node_has_mesh[i] && n.role == WtNodeRole::PropFastBlur);
    let has_prop_damaged = cached
        .nodes
        .iter()
        .enumerate()
        .any(|(i, n)| node_has_mesh[i] && n.role == WtNodeRole::PropDamaged);

    commands.entity(root).insert(WtAircraftRig {
        cached: cached.clone(),
        node_entities,
        node_has_mesh,
        in_left_wing_outer,
        in_right_wing_outer,
        in_tail_section,
        prop_angle: 0.0,
        prop_blur_angle: 0.0,
        wheel_angle: 0.0,
        radiator_pos: 0.25,
        slat_pos: 0.0,
        canopy_pos: 0.0,
        muzzle_flash_timer: 0.0,
        last_total_ammo: initial_ammo,
        exhaust_phase: 0.0,
        has_prop_slow_blur,
        has_prop_fast_blur,
        has_prop_damaged,
    });
}

/// Updates every movable part of every unpacked War Thunder aircraft every frame!
pub fn animate_wt_aircraft_parts(
    time: Res<Time>,
    real: Res<Time<Real>>,
    menu: Option<Res<crate::menu::GameMenu>>,
    run: Option<Res<RoguelikeRun>>,
    mut rigs: Query<(&Aircraft, Option<&DamageModel>, &mut WtAircraftRig)>,
    mut node_q: Query<(&mut Transform, &mut Visibility)>,
) {
    let dt = if run.as_deref().is_some_and(|r| r.phase == RunPhase::BossIntro)
        && !menu.as_deref().is_some_and(|m| m.open)
    {
        real.delta_secs()
    } else {
        time.delta_secs()
    }.clamp(0.0, 0.1);
    let in_hangar = run
        .as_deref()
        .is_some_and(|r| r.active && r.phase == RunPhase::Hangar);
    let m = dagor_to_bevy_mat();

    for (ac, dmg, mut rig) in &mut rigs {
        let engine_dead = dmg.is_some_and(|d| d.is_destroyed(AircraftPart::Engine));
        let left_wing_dead = dmg.is_some_and(|d| d.is_destroyed(AircraftPart::LeftWing));
        let right_wing_dead = dmg.is_some_and(|d| d.is_destroyed(AircraftPart::RightWing));
        let tail_dead = dmg.is_some_and(|d| d.is_destroyed(AircraftPart::Tail));
        let bailed_out = dmg.is_some_and(|d| d.bailed_out);

        // --- 1. Advance continuous & smoothly filtered actuator states ---
        let rpm_norm = if engine_dead {
            (ac.airspeed / 260.0).clamp(0.0, 0.18) // windmilling or stopped
        } else if in_hangar {
            0.18 // crisp idle spin in Hangar showcase so 3D blades are clearly visible!
        } else {
            (0.28 + ac.throttle * 0.62 + if ac.wep { 0.18 } else { 0.0 }).clamp(0.0, 1.15)
        };
        let prop_omega = if engine_dead {
            rpm_norm * 14.0
        } else if in_hangar {
            11.0
        } else {
            14.0 + rpm_norm * 42.0 // rad/s for 3D blades
        };
        // Smooth stroboscopic shimmer angular speed for the blurred prop discs (avoids 60 FPS temporal aliasing!).
        let blur_omega = 17.5 + rpm_norm * 19.0;
        rig.prop_angle = (rig.prop_angle + prop_omega * dt).rem_euclid(std::f32::consts::TAU);
        rig.prop_blur_angle =
            (rig.prop_blur_angle + blur_omega * dt).rem_euclid(std::f32::consts::TAU);

        if ac.on_ground && ac.gear_position > 0.5 {
            // Wheel radius ~0.32 m
            rig.wheel_angle =
                (rig.wheel_angle + (ac.airspeed / 0.32) * dt).rem_euclid(std::f32::consts::TAU);
        }

        // Radiator shutters: open smoothly with throttle, WEP, and engine heat!
        let rad_target = if engine_dead {
            0.0
        } else {
            (0.15 + ac.throttle * 0.35 + if ac.wep { 0.45 } else { 0.0 } + ac.wep_heat * 0.45)
                .clamp(0.0, 1.0)
        };
        rig.radiator_pos += (rad_target - rig.radiator_pos) * (3.0 * dt).min(1.0);

        // Leading-edge auto-slats (Bf 109 / La-5 / La-7 / La-9): deploy at high AoA or slow speed!
        let aoa_ratio = (ac.alpha / ac.spec.stall_aoa.max(0.18)).clamp(0.0, 1.2);
        let slat_target = if aoa_ratio > 0.48 || (ac.ias < 58.0 && !ac.on_ground) {
            ((aoa_ratio - 0.45) * 2.2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        rig.slat_pos += (slat_target - rig.slat_pos) * (6.0 * dt).min(1.0);

        // Cockpit canopy: closed tight in flight; opens cleanly in Hangar showcase, parked on ground, or bailout!
        let canopy_target = if bailed_out || in_hangar || (ac.on_ground && ac.airspeed < 18.0) {
            1.0
        } else {
            0.0
        };
        rig.canopy_pos += (canopy_target - rig.canopy_pos) * (2.6 * dt).min(1.0);

        // Gun muzzle flash detection from real ammo decrement!
        let cur_ammo: u32 = ac.ammo.iter().copied().sum();
        if cur_ammo < rig.last_total_ammo {
            rig.muzzle_flash_timer = 0.042;
        }
        rig.last_total_ammo = cur_ammo;
        rig.muzzle_flash_timer = (rig.muzzle_flash_timer - dt).max(0.0);
        rig.exhaust_phase = (rig.exhaust_phase + dt * 42.0).rem_euclid(std::f32::consts::TAU);

        // --- 2. Compute exact Dagor FK world matrices for every skeleton node ---
        let cached = rig.cached.clone();
        let nodes = &cached.nodes;
        let anim = cached.anim.as_deref();
        let n_count = nodes.len();

        let gear_t = if cached.gear_extended_at_one {
            ac.gear_position
        } else {
            1.0 - ac.gear_position
        };
        let flap_t = if cached.flap_extended_at_one {
            ac.flap_position
        } else {
            1.0 - ac.flap_position
        };
        let canopy_t = if cached.canopy_open_at_one {
            rig.canopy_pos
        } else {
            1.0 - rig.canopy_pos
        };
        let rad_t = if cached.radiator_open_at_one {
            rig.radiator_pos
        } else {
            1.0 - rig.radiator_pos
        };
        let slat_t = if cached.slat_extended_at_one {
            rig.slat_pos
        } else {
            1.0 - rig.slat_pos
        };
        let hook_t = if cached.hook_extended_at_one {
            ac.gear_position
        } else {
            1.0 - ac.gear_position
        };

        // Control surface deflections (radians) from slew-rate-limited `surface_controls`.
        let ctrl = ac.surface_controls;
        let aileron_max = 24.0f32.to_radians();
        let elevator_max = 26.0f32.to_radians();
        let rudder_max = 28.0f32.to_radians();
        let flap_max = 46.0f32.to_radians();
        let rad_max = 32.0f32.to_radians();

        let mut world_anim = vec![Mat4::IDENTITY; n_count];
        for (i, node) in nodes.iter().enumerate() {
            // Base Dagor local matrix: use decoded ACL keyframe track when this node moves in `<model>_anim`!
            let (mut local, used_acl) = if let Some(a) = anim {
                let sample_t = match node.role {
                    WtNodeRole::Gear | WtNodeRole::Wheel => Some(gear_t),
                    WtNodeRole::FlapLeft | WtNodeRole::FlapRight => Some(flap_t),
                    WtNodeRole::Canopy => Some(canopy_t),
                    WtNodeRole::Radiator => Some(rad_t),
                    WtNodeRole::SlatLeft | WtNodeRole::SlatRight => Some(slat_t),
                    WtNodeRole::Hook => Some(hook_t),
                    WtNodeRole::Airbrake => Some(ac.flap_position),
                    _ => None,
                };
                if let Some(t) = sample_t {
                    if a.node_moves(&node.name) || matches!(node.role, WtNodeRole::Gear | WtNodeRole::Wheel) {
                        if let Some(prs) = a.sample(&node.name, t) {
                            (prs_to_mat4(prs), true)
                        } else {
                            (node.dagor_ltm, false)
                        }
                    } else {
                        (node.dagor_ltm, false)
                    }
                } else {
                    (node.dagor_ltm, false)
                }
            } else {
                (node.dagor_ltm, false)
            };

            // Layer real-time procedural deflections around exact Dagor local hinge axes!
            let y_axis = node.dagor_wtm.y_axis;
            let sign_z = if y_axis.z >= 0.0 { 1.0 } else { -1.0 };
            let sign_y = if y_axis.y >= 0.0 { 1.0 } else { -1.0 };

            match node.role {
                WtNodeRole::AileronLeft => {
                    // Roll right (+1) -> left aileron trailing edge DOWN -> local Y rot `+roll * sign_z`.
                    let ang = ctrl.roll * aileron_max * sign_z;
                    local = local * Mat4::from_rotation_y(ang);
                }
                WtNodeRole::AileronRight => {
                    // Roll right (+1) -> right aileron trailing edge UP -> local Y rot `-roll * sign_z`.
                    let ang = -ctrl.roll * aileron_max * sign_z;
                    local = local * Mat4::from_rotation_y(ang);
                }
                WtNodeRole::Elevator => {
                    // Pitch up (+1) -> elevator trailing edge UP -> local Y rot `-pitch * sign_z`.
                    let ang = -ctrl.pitch * elevator_max * sign_z;
                    local = local * Mat4::from_rotation_y(ang);
                }
                WtNodeRole::Rudder => {
                    // Yaw right (+1) -> rudder trailing edge RIGHT (Dagor -Z) -> local Y rot `-yaw * sign_y`.
                    let ang = -ctrl.yaw * rudder_max * sign_y;
                    local = local * Mat4::from_rotation_y(ang);
                }
                WtNodeRole::FlapLeft | WtNodeRole::FlapRight if !used_acl => {
                    // Flaps always deflect trailing edge DOWN.
                    let ang = ac.flap_position * flap_max * sign_z;
                    local = local * Mat4::from_rotation_y(ang);
                }
                WtNodeRole::Radiator if !used_acl => {
                    let ang = rig.radiator_pos * rad_max * sign_z;
                    local = local * Mat4::from_rotation_y(ang);
                }
                WtNodeRole::PropBlades | WtNodeRole::CoolingFan => {
                    // Dagor prop nodes have local Y along thrust (+X).
                    local = local * Mat4::from_rotation_y(rig.prop_angle);
                }
                WtNodeRole::PropSlowBlur | WtNodeRole::PropFastBlur | WtNodeRole::PropSideBlur => {
                    local = local * Mat4::from_rotation_y(rig.prop_blur_angle);
                }
                WtNodeRole::Wheel => {
                    if rig.wheel_angle.abs() > 1e-4 {
                        // Find whichever local axis of the wheel is aligned with Dagor spanwise Z.
                        let ax = node.dagor_wtm.x_axis.z.abs();
                        let ay = node.dagor_wtm.y_axis.z.abs();
                        let az = node.dagor_wtm.z_axis.z.abs();
                        let rot = if ax >= ay && ax >= az {
                            Mat4::from_rotation_x(rig.wheel_angle)
                        } else if ay >= az {
                            Mat4::from_rotation_y(rig.wheel_angle)
                        } else {
                            Mat4::from_rotation_z(rig.wheel_angle)
                        };
                        local = local * rot;
                    }
                }
                _ => {}
            }

            world_anim[i] = match node.parent {
                Some(p) if p < i => world_anim[p] * local,
                _ => local,
            };

            // Skip ECS lookup for empty helper/emitter nodes without any mesh.
            if !rig.node_has_mesh[i] {
                continue;
            }
            let Ok((mut tf, mut vis)) = node_q.get_mut(rig.node_entities[i]) else {
                continue;
            };

            // --- 3. Visibility rules (WT propVisCtrl, muzzle flares, exhaust, pylons, wing/tail cut) ---
            let severed = (left_wing_dead && rig.in_left_wing_outer[i])
                || (right_wing_dead && rig.in_right_wing_outer[i])
                || (tail_dead && rig.in_tail_section[i]);

            let visible = if severed {
                false
            } else {
                match node.role {
                    WtNodeRole::OrdnancePylon => false,
                    WtNodeRole::MuzzleFlare => rig.muzzle_flash_timer > 0.0,
                    WtNodeRole::ExhaustFire => {
                        !engine_dead
                            && !in_hangar
                            && (ac.wep || ac.throttle > 0.85)
                            && rig.exhaust_phase.sin() > 0.25
                    }
                    WtNodeRole::JetFlame => {
                        !engine_dead && !in_hangar && (ac.wep || ac.throttle > 0.72)
                    }
                    // Mutually exclusive WT `propVisCtrl` LODs: prop01 (3D blades), prop02 (slow blur),
                    // prop03 (fast blur + side disc) ALL carry their own spinner cone, so ONLY ONE tier
                    // is visible at any instant — eliminating spinner Z-fighting and stacked double discs!
                    WtNodeRole::PropDamaged => engine_dead && rig.has_prop_damaged,
                    WtNodeRole::PropBlades => {
                        if engine_dead {
                            !rig.has_prop_damaged
                        } else if rig.has_prop_slow_blur {
                            rpm_norm < 0.25
                        } else if rig.has_prop_fast_blur {
                            rpm_norm < 0.45
                        } else {
                            true
                        }
                    }
                    WtNodeRole::PropSlowBlur => {
                        !engine_dead
                            && rpm_norm >= 0.25
                            && (!rig.has_prop_fast_blur || rpm_norm < 0.52)
                    }
                    WtNodeRole::PropFastBlur | WtNodeRole::PropSideBlur => {
                        !engine_dead && rpm_norm >= 0.52
                    }
                    _ => true,
                }
            };
            *vis = if visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if !visible {
                continue;
            }

            // --- 4. Apply exact Bevy bind-to-animated rigid transform: Delta_b = M * (W_anim * W_bind^-1) * M ---
            let delta_d = world_anim[i] * node.dagor_wtm_inv;
            let delta_b = m * delta_d * m;
            let pos = delta_b.transform_point3(node.pivot_bevy);
            let rot_mat = Mat3::from_cols(
                delta_b.x_axis.truncate().normalize_or(Vec3::X),
                delta_b.y_axis.truncate().normalize_or(Vec3::Y),
                delta_b.z_axis.truncate().normalize_or(Vec3::Z),
            );
            let rot = Quat::from_mat3(&rot_mat).normalize();
            if pos.is_finite() && rot.is_finite() {
                tf.translation = pos;
                tf.rotation = rot;
                if node.role == WtNodeRole::JetFlame {
                    let flicker = 0.94 + 0.12 * rig.exhaust_phase.sin();
                    let len_scale = if ac.wep && ac.spec.has_wep {
                        1.42 * flicker
                    } else {
                        ((ac.throttle - 0.65) * 2.2).clamp(0.35, 0.85) * flicker
                    };
                    let rad_scale = if ac.wep && ac.spec.has_wep { 1.05 } else { 0.78 };
                    tf.scale = Vec3::new(rad_scale, rad_scale, len_scale);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_role_classification_covers_all_wt_movable_parts() {
        assert_eq!(WtNodeRole::classify("aileron_l"), WtNodeRole::AileronLeft);
        assert_eq!(WtNodeRole::classify("aileron1_r"), WtNodeRole::AileronRight);
        assert_eq!(WtNodeRole::classify("elevator0"), WtNodeRole::Elevator);
        assert_eq!(WtNodeRole::classify("elevator1"), WtNodeRole::Elevator);
        assert_eq!(WtNodeRole::classify("rudder"), WtNodeRole::Rudder);
        assert_eq!(WtNodeRole::classify("flap_l"), WtNodeRole::FlapLeft);
        assert_eq!(WtNodeRole::classify("flap2_r"), WtNodeRole::FlapRight);
        assert_eq!(WtNodeRole::classify("slat_l"), WtNodeRole::SlatLeft);
        assert_eq!(WtNodeRole::classify("gear_l"), WtNodeRole::Gear);
        assert_eq!(WtNodeRole::classify("gear_l7"), WtNodeRole::Gear);
        assert_eq!(WtNodeRole::classify("wheel_l"), WtNodeRole::Wheel);
        assert_eq!(WtNodeRole::classify("prop01_1"), WtNodeRole::PropBlades);
        assert_eq!(WtNodeRole::classify("prop02_1"), WtNodeRole::PropSlowBlur);
        assert_eq!(WtNodeRole::classify("prop03_1"), WtNodeRole::PropFastBlur);
        assert_eq!(WtNodeRole::classify("prop_side_1"), WtNodeRole::PropSideBlur);
        assert_eq!(WtNodeRole::classify("prop01_1_dmg"), WtNodeRole::PropDamaged);
        assert_eq!(WtNodeRole::classify("fan01_1"), WtNodeRole::CoolingFan);
        assert_eq!(WtNodeRole::classify("radiator1"), WtNodeRole::Radiator);
        assert_eq!(WtNodeRole::classify("radiator_oil1"), WtNodeRole::Radiator);
        assert_eq!(WtNodeRole::classify("blister1"), WtNodeRole::Canopy);
        assert_eq!(WtNodeRole::classify("hook_catch"), WtNodeRole::Hook);
        assert_eq!(WtNodeRole::classify("flare3"), WtNodeRole::MuzzleFlare);
        assert_eq!(WtNodeRole::classify("fire1_12"), WtNodeRole::ExhaustFire);
        assert_eq!(WtNodeRole::classify("pylon_bomb1"), WtNodeRole::OrdnancePylon);
    }

    #[test]
    fn reflection_matrix_is_involution_and_preserves_proper_rotations() {
        let m = dagor_to_bevy_mat();
        let mm = m * m;
        for c in 0..4 {
            assert!((mm.col(c) - Mat4::IDENTITY.col(c)).length() < 1e-6);
        }
        // A pure rotation in Dagor space conjugated by M must remain a proper rotation (det == +1).
        let r_d = Mat4::from_rotation_y(0.6);
        let r_b = m * r_d * m;
        assert!((r_b.determinant() - 1.0).abs() < 1e-5);
        // Translating -0.746 along Dagor X (tailward canopy slide) becomes +0.746 along Bevy Z (tailward)!
        let slide_d = Mat4::from_translation(Vec3::new(-0.746, 0.0, 0.0));
        let slide_b = m * slide_d * m;
        let moved = slide_b.transform_point3(Vec3::ZERO);
        assert!((moved - Vec3::new(0.0, 0.0, 0.746)).length() < 1e-5);
    }
}
