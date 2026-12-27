//! Combat effects use the illustrated ink pass by default. F6 retains the
//! original particle materials, with the same queue, audio, casings and debris.
//! and sculpted high-detail meshes (zero low-poly cuboids or icosphere sparks!).
//!
//! * **Multi-plane gun muzzle flashes, cordite gunsmoke & ejecting brass shell casings**
//!   (`muzzle_flash_a_tex_a`, `muzzle_flash_front_a_tex_a`, `smoke_light_6x6_ab_tex_a`).
//! * **Velocity-aligned HDR impact spark streaks & flak bursts**
//!   (`tracer_head_0`, `explosion_small_hit_8x4_b_tex_a`).
//! * **Multi-stage fiery explosions, HDR blast shockwave & jagged twisted aluminum debris**
//!   (`misc_expl_glow_a`, `explosion_big_8x8_a_tex_a`, `smoke_soft_loop_6x6_a_tex_a`).
//! * **Heavy 20/30/37mm cannon tracer smoke ribbons** (`smoke_light_6x6_ab_tex_a`).
//! * **Coolant white vapor leaks, dark engine oil smoke & roaring fuel fire plumes**
//!   (`smoke_light_6x6_ab_tex_a`, `smoke_soft_loop_6x6_a_tex_a`, `fires_flames_big_6x6_ab_tex_a`).
//! * **Ocean water splashes** (`water_hit_foam_fall_8x7_a_tex_a`).
//! * **High-G wingtip vortices & high-altitude contrails** (`smoke_round_soft_tex_a`).
//! * **High-detail 16-gore scalloped silk bailout parachute & contoured WWII pilot**.

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::aircraft::Aircraft;
use crate::camera::ChaseCamera;
use crate::damage::{AircraftPart, DamageModel};
use crate::wt_vfx::WtVfxLibrary;

#[path = "ink_fx.rs"]
mod ink_fx;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct EffectsSet;

/// Queued 3D VFX bursts pushed by `combat.rs` / `targets.rs` / `p0_probe.rs`.
#[derive(Clone, Debug)]
pub enum VfxBurst {
    MuzzleFlash {
        pos: Vec3,
        dir: Vec3,
        vel: Vec3,
        caliber_mm: f32,
    },
    CannonTrail {
        pos: Vec3,
        caliber_mm: f32,
    },
    HitSpark {
        pos: Vec3,
        critical: bool,
    },
    Explosion {
        pos: Vec3,
        scale: f32,
    },
    WaterSplash {
        pos: Vec3,
        scale: f32,
    },
    Parachute {
        pos: Vec3,
        vel: Vec3,
    },
    FlakBurst {
        pos: Vec3,
        scale: f32,
    },
    ChaffFlareBurst {
        pos: Vec3,
        vel: Vec3,
        right: Vec3,
        up: Vec3,
    },
    NanoHeal {
        pos: Vec3,
        vel: Vec3,
    },
    NewtypeFlash {
        pos: Vec3,
        vel: Vec3,
    },
    HotSwapArrival {
        eject_pos: Vec3,
        arrive_pos: Vec3,
        arrive_fwd: Vec3,
        vel: Vec3,
    },
}

#[derive(Resource, Default)]
pub struct VfxQueue {
    pub bursts: Vec<VfxBurst>,
}

impl VfxQueue {
    pub fn push_muzzle_flash(&mut self, pos: Vec3, dir: Vec3, vel: Vec3, caliber_mm: f32) {
        self.bursts.push(VfxBurst::MuzzleFlash {
            pos,
            dir,
            vel,
            caliber_mm,
        });
    }
    pub fn push_cannon_trail(&mut self, pos: Vec3, caliber_mm: f32) {
        self.bursts.push(VfxBurst::CannonTrail { pos, caliber_mm });
    }
    pub fn push_hit(&mut self, pos: Vec3, critical: bool) {
        self.bursts.push(VfxBurst::HitSpark { pos, critical });
    }
    pub fn push_explosion(&mut self, pos: Vec3, scale: f32) {
        self.bursts.push(VfxBurst::Explosion { pos, scale });
    }
    pub fn push_water_splash(&mut self, pos: Vec3, scale: f32) {
        self.bursts.push(VfxBurst::WaterSplash { pos, scale });
    }
    pub fn push_parachute(&mut self, pos: Vec3, vel: Vec3) {
        self.bursts.push(VfxBurst::Parachute { pos, vel });
    }
    pub fn push_flak_burst(&mut self, pos: Vec3, scale: f32) {
        self.bursts.push(VfxBurst::FlakBurst { pos, scale });
    }
    pub fn push_chaff_flare(&mut self, pos: Vec3, vel: Vec3, right: Vec3, up: Vec3) {
        self.bursts.push(VfxBurst::ChaffFlareBurst {
            pos,
            vel,
            right,
            up,
        });
    }
    pub fn push_nano_heal(&mut self, pos: Vec3, vel: Vec3) {
        self.bursts.push(VfxBurst::NanoHeal { pos, vel });
    }
    pub fn push_newtype_flash(&mut self, pos: Vec3, vel: Vec3) {
        self.bursts.push(VfxBurst::NewtypeFlash { pos, vel });
    }
    pub fn push_hot_swap_arrival(
        &mut self,
        eject_pos: Vec3,
        arrive_pos: Vec3,
        arrive_fwd: Vec3,
        vel: Vec3,
    ) {
        self.bursts.push(VfxBurst::HotSwapArrival {
            eject_pos,
            arrive_pos,
            arrive_fwd,
            vel,
        });
    }
}

#[derive(Resource)]
struct VfxAssets {
    quad_mesh: Handle<Mesh>,
    spark_mesh: Handle<Mesh>,
    muzzle_cross_mesh: Handle<Mesh>,
    casing_mesh: Handle<Mesh>,
    debris_shard_mesh: Handle<Mesh>,
    canopy_mesh: Handle<Mesh>,
    line_mesh: Handle<Mesh>,
    helmet_mesh: Handle<Mesh>,
    torso_mesh: Handle<Mesh>,
    vest_mesh: Handle<Mesh>,
    limb_mesh: Handle<Mesh>,
    smoke_dark: Handle<StandardMaterial>,
    smoke_oil: Handle<StandardMaterial>,
    fire_core: Handle<StandardMaterial>,
    fire_outer: Handle<StandardMaterial>,
    spark_mat: Handle<StandardMaterial>,
    vapor_mat: Handle<StandardMaterial>,
    water_mat: Handle<StandardMaterial>,
    casing_mat: Handle<StandardMaterial>,
    debris_mat: Handle<StandardMaterial>,
    ink_debris: Handle<StandardMaterial>,
    chute_mat: Handle<StandardMaterial>,
    pilot_suit_mat: Handle<StandardMaterial>,
    pilot_vest_mat: Handle<StandardMaterial>,
    pilot_helmet_mat: Handle<StandardMaterial>,
    flare_mat: Handle<StandardMaterial>,
    chaff_mat: Handle<StandardMaterial>,
    nano_mat: Handle<StandardMaterial>,
    cyan_flash_mat: Handle<StandardMaterial>,
    gold_swap_mat: Handle<StandardMaterial>,
}

#[derive(Component)]
struct ParachuteVisual {
    velocity: Vec3,
    age: f32,
    sway_phase: f32,
}

#[derive(Component)]
struct Particle {
    velocity: Vec3,
    gravity: f32,
    drag: f32,
    age: f32,
    max_age: f32,
    start_scale: f32,
    end_scale: f32,
    billboard: bool,
    align_velocity: bool,
    roll: f32,
    roll_speed: f32,
    frames: Vec<Handle<StandardMaterial>>,
    last_frame_idx: usize,
    trail_smoke: bool,
    trail_acc: f32,
}

#[derive(Resource)]
struct TrailTimer {
    smoke_acc: f32,
    vapor_acc: f32,
    rng: u64,
}

impl Default for TrailTimer {
    fn default() -> Self {
        Self {
            smoke_acc: 0.0,
            vapor_acc: 0.0,
            rng: 0xDEAD_BEEF_CAFE_1234,
        }
    }
}

impl TrailTimer {
    fn rand_signed(&mut self) -> f32 {
        self.rng = self
            .rng
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.rng >> 40) as f32) / ((1u64 << 24) as f32) * 2.0 - 1.0
    }
}

pub struct VfxPlugin;

impl Plugin for VfxPlugin {
    fn build(&self, app: &mut App) {
        ink_fx::install(app);
        app.init_resource::<VfxQueue>()
            .init_resource::<TrailTimer>()
            .add_systems(Startup, setup_vfx_assets)
            .add_systems(Update, (step_particles, step_parachutes))
            // Consume all the simulation's events in the frame they were fired.
            .add_systems(
                PostUpdate,
                (ink_fx::prepare, consume_vfx_bursts, emit_aircraft_trails)
                    .chain()
                    .in_set(EffectsSet)
                    .before(TransformSystems::Propagate)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
    }
}

/// Builds a high-detail 16-gore scalloped WWII silk parachute canopy with apex vent & pleated skirt!
fn build_parachute_canopy_mesh() -> Mesh {
    let gores = 16usize;
    let segs_per_gore = 3usize;
    let u_steps = gores * segs_per_gore;
    let v_steps = 10usize;
    let radius = 3.85_f32;
    let height = 2.05_f32;

    let mut positions = Vec::with_capacity((u_steps + 1) * (v_steps + 1));
    let mut normals = Vec::with_capacity((u_steps + 1) * (v_steps + 1));
    let mut uvs = Vec::with_capacity((u_steps + 1) * (v_steps + 1));
    let mut indices = Vec::with_capacity(u_steps * v_steps * 6);

    for iv in 0..=v_steps {
        let vf = iv as f32 / v_steps as f32;
        // Start slightly open at apex vent (0.14 rad) down to full scalloped skirt (PI/2).
        let theta = 0.14 + vf * (std::f32::consts::FRAC_PI_2 - 0.14);
        let sin_t = theta.sin();
        let cos_t = theta.cos();
        for iu in 0..=u_steps {
            let uf = iu as f32 / u_steps as f32;
            let phi = uf * std::f32::consts::TAU;
            // Ribbed puff outward across each of the 16 silk gores!
            let gore_phase = (uf * gores as f32).fract() * std::f32::consts::PI;
            let billow = 1.0 + 0.055 * gore_phase.sin() * vf;
            let r = radius * sin_t * billow;
            let scallop = if iv == v_steps {
                -0.14 * gore_phase.sin()
            } else {
                0.0
            };
            let x = r * phi.cos();
            let z = r * phi.sin();
            let y = height * cos_t + scallop;
            positions.push([x, y, z]);
            normals.push(Vec3::new(x, y * 1.4 + 0.4, z).normalize_or(Vec3::Y).to_array());
            uvs.push([uf, vf]);
        }
    }

    let stride = (u_steps + 1) as u32;
    for iv in 0..v_steps as u32 {
        for iu in 0..u_steps as u32 {
            let a = iv * stride + iu;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

/// Builds a jagged, twisted torn-aluminum aircraft wreckage shard (replaces plain cuboids!).
fn build_twisted_shard_mesh() -> Mesh {
    let verts: [[f32; 3]; 10] = [
        [-0.55, 0.04, -0.72],
        [0.42, 0.10, -0.58],
        [0.64, -0.05, 0.14],
        [0.24, 0.08, 0.78],
        [-0.48, -0.06, 0.46],
        [-0.55, -0.04, -0.72],
        [0.42, 0.02, -0.58],
        [0.64, -0.12, 0.14],
        [0.24, 0.00, 0.78],
        [-0.48, -0.14, 0.46],
    ];
    let tris: &[[u32; 3]] = &[
        // Top torn aluminum skin
        [0, 1, 2], [0, 2, 3], [0, 3, 4],
        // Bottom skin
        [5, 7, 6], [5, 8, 7], [5, 9, 8],
        // Jagged bent edges
        [0, 5, 1], [1, 5, 6],
        [1, 6, 2], [2, 6, 7],
        [2, 7, 3], [3, 7, 8],
        [3, 8, 4], [4, 8, 9],
        [4, 9, 0], [0, 9, 5],
    ];
    let mut positions = Vec::with_capacity(tris.len() * 3);
    let mut normals = Vec::with_capacity(tris.len() * 3);
    let mut uvs = Vec::with_capacity(tris.len() * 3);
    let mut indices = Vec::with_capacity(tris.len() * 3);
    for t in tris {
        let a = Vec3::from(verts[t[0] as usize]);
        let b = Vec3::from(verts[t[1] as usize]);
        let c = Vec3::from(verts[t[2] as usize]);
        let n = (b - a).cross(c - a).normalize_or(Vec3::Y).to_array();
        let base = positions.len() as u32;
        positions.push(a.to_array());
        positions.push(b.to_array());
        positions.push(c.to_array());
        normals.push(n);
        normals.push(n);
        normals.push(n);
        uvs.push([0.0, 0.0]);
        uvs.push([1.0, 0.0]);
        uvs.push([0.5, 1.0]);
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

fn setup_vfx_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let quad_mesh = meshes.add(Rectangle::new(2.0, 2.0));
    let spark_mesh = meshes.add(crate::combat::build_wt_tracer_mesh());
    let muzzle_cross_mesh = meshes.add(crate::combat::build_wt_tracer_mesh());
    let casing_mesh = meshes.add(Cylinder::new(0.022, 0.11));
    let debris_shard_mesh = meshes.add(build_twisted_shard_mesh());
    let canopy_mesh = meshes.add(build_parachute_canopy_mesh());
    let line_mesh = meshes.add(Cylinder::new(0.018, 5.1));
    let helmet_mesh = meshes.add(Sphere::new(0.24).mesh().uv(16, 12));
    let torso_mesh = meshes.add(Capsule3d::new(0.24, 0.62));
    let vest_mesh = meshes.add(Capsule3d::new(0.27, 0.34));
    let limb_mesh = meshes.add(Capsule3d::new(0.09, 0.56));

    let smoke_dark = materials.add(StandardMaterial {
        base_color: Color::srgba(0.11, 0.11, 0.12, 0.72),
        perceptual_roughness: 1.0,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let smoke_oil = materials.add(StandardMaterial {
        base_color: Color::srgba(0.42, 0.44, 0.47, 0.50),
        perceptual_roughness: 1.0,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let fire_core = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.92, 0.55, 0.95),
        emissive: LinearRgba::rgb(6.5, 3.8, 0.85),
        unlit: true,
        double_sided: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Add,
        ..default()
    });
    let fire_outer = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.42, 0.10, 0.88),
        emissive: LinearRgba::rgb(4.6, 1.3, 0.18),
        unlit: true,
        double_sided: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Add,
        ..default()
    });
    let spark_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.92, 0.55, 0.95),
        emissive: LinearRgba::rgb(7.5, 4.6, 1.3),
        unlit: true,
        double_sided: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Add,
        ..default()
    });
    let vapor_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.92, 0.96, 1.0, 0.34),
        unlit: true,
        double_sided: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let water_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.90, 0.95, 1.0, 0.62),
        unlit: true,
        double_sided: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let casing_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.76, 0.28),
        emissive: LinearRgba::rgb(0.45, 0.32, 0.08),
        metallic: 0.92,
        perceptual_roughness: 0.22,
        ..default()
    });
    let debris_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.22, 0.21, 0.20),
        emissive: LinearRgba::rgb(2.2, 0.62, 0.10),
        perceptual_roughness: 0.55,
        metallic: 0.68,
        ..default()
    });
    let chute_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.93, 0.85),
        perceptual_roughness: 0.78,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let pilot_suit_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.26, 0.21, 0.16),
        perceptual_roughness: 0.82,
        ..default()
    });
    let pilot_vest_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.86, 0.72, 0.18), // WWII Mae West yellow life vest
        perceptual_roughness: 0.75,
        ..default()
    });
    let pilot_helmet_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.13, 0.10),
        perceptual_roughness: 0.60,
        ..default()
    });
    let flare_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.96, 0.78),
        emissive: LinearRgba::rgb(6.5, 5.2, 2.2),
        unlit: true,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let chaff_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.88, 0.95, 1.0),
        emissive: LinearRgba::rgb(2.4, 3.0, 3.6),
        metallic: 0.95,
        perceptual_roughness: 0.15,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let nano_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.25, 0.98, 0.78),
        emissive: LinearRgba::rgb(0.8, 5.5, 4.2),
        unlit: true,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let cyan_flash_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.96, 1.0),
        emissive: LinearRgba::rgb(1.5, 5.8, 7.2),
        unlit: true,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let gold_swap_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.72, 0.22),
        emissive: LinearRgba::rgb(7.5, 3.4, 0.65),
        unlit: true,
        double_sided: true,
        cull_mode: None,
        ..default()
    });

    commands.insert_resource(VfxAssets {
        quad_mesh,
        spark_mesh,
        muzzle_cross_mesh,
        casing_mesh,
        debris_shard_mesh,
        canopy_mesh,
        line_mesh,
        helmet_mesh,
        torso_mesh,
        vest_mesh,
        limb_mesh,
        smoke_dark,
        smoke_oil,
        fire_core,
        fire_outer,
        spark_mat,
        vapor_mat,
        water_mat,
        casing_mat,
        debris_mat,
        ink_debris: materials.add(StandardMaterial {
            base_color: Color::srgb(0.042, 0.094, 0.135),
            unlit: true,
            cull_mode: None,
            ..default()
        }),
        chute_mat,
        pilot_suit_mat,
        pilot_vest_mat,
        pilot_helmet_mat,
        flare_mat,
        chaff_mat,
        nano_mat,
        cyan_flash_mat,
        gold_swap_mat,
    });
}

#[allow(clippy::too_many_arguments)]
fn spawn_sprite(
    commands: &mut Commands,
    assets: &VfxAssets,
    frames: Vec<Handle<StandardMaterial>>,
    fallback: &Handle<StandardMaterial>,
    pos: Vec3,
    velocity: Vec3,
    gravity: f32,
    drag: f32,
    max_age: f32,
    start_scale: f32,
    end_scale: f32,
    roll: f32,
    roll_speed: f32,
) {
    let initial_mat = frames.first().cloned().unwrap_or_else(|| fallback.clone());
    commands.spawn((
        Mesh3d(assets.quad_mesh.clone()),
        MeshMaterial3d(initial_mat),
        Transform::from_translation(pos).with_scale(Vec3::splat(start_scale)),
        NotShadowCaster,
        Particle {
            velocity,
            gravity,
            drag,
            age: 0.0,
            max_age,
            start_scale,
            end_scale,
            billboard: true,
            align_velocity: false,
            roll,
            roll_speed,
            frames,
            last_frame_idx: 0,
            trail_smoke: false,
            trail_acc: 0.0,
        },
    ));
}

#[allow(clippy::too_many_arguments)]
fn consume_vfx_bursts(
    mut commands: Commands,
    assets: Res<VfxAssets>,
    wt_vfx: Option<Res<WtVfxLibrary>>,
    mut queue: ResMut<VfxQueue>,
    ink: Res<ink_fx::Ink>,
    mut audio: Option<ResMut<crate::audio::AudioEventQueue>>,
    cam_q: Query<&Transform, With<ChaseCamera>>,
    mut timer: ResMut<TrailTimer>,
) {
    if queue.bursts.is_empty() {
        return;
    }
    let cam_tf = cam_q.single().ok();
    let wt = wt_vfx.as_deref().filter(|w| w.ready);
    let bursts = std::mem::take(&mut queue.bursts);

    for burst in bursts {
        match burst {
            VfxBurst::CannonTrail { .. } | VfxBurst::HitSpark { .. } if ink.enabled => continue,
            VfxBurst::MuzzleFlash {
                pos,
                dir,
                vel,
                caliber_mm,
            } => {
                let s = (0.34 + caliber_mm * 0.025).clamp(0.45, 1.55);
                let fwd = dir.normalize_or(Vec3::NEG_Z);
                if !ink.enabled {
                    // 1. 3D longitudinal crossed muzzle flame cone along barrel direction!
                    let side_mat = wt
                        .and_then(|w| w.muzzle_flash_mat.clone())
                        .unwrap_or_else(|| assets.fire_core.clone());
                    commands.spawn((
                        Mesh3d(assets.muzzle_cross_mesh.clone()),
                        MeshMaterial3d(side_mat),
                        Transform::from_translation(pos + fwd * (s * 0.65))
                            .looking_to(fwd, Vec3::Y)
                            .with_scale(Vec3::new(s * 0.72, s * 0.72, s * 1.95)),
                        NotShadowCaster,
                        Particle {
                            velocity: vel * 0.96,
                            gravity: 0.0,
                            drag: 1.5,
                            age: 0.0,
                            max_age: 0.048,
                            start_scale: 1.0,
                            end_scale: 0.35,
                            billboard: false,
                            align_velocity: false,
                            roll: 0.0,
                            roll_speed: 0.0,
                            frames: Vec::new(),
                            last_frame_idx: 0,
                            trail_smoke: false,
                            trail_acc: 0.0,
                        },
                    ));
                    // 2. Front starburst flash billboard (`muzzle_flash_front_a_tex_a`)!
                    let front_frames = wt
                        .and_then(|w| w.muzzle_front_mat.clone().or_else(|| w.muzzle_flash_mat.clone()))
                        .map(|m| vec![m])
                        .unwrap_or_default();
                    let roll = timer.rand_signed() * std::f32::consts::PI;
                    spawn_sprite(
                        &mut commands,
                        &assets,
                        front_frames,
                        &assets.fire_core,
                        pos + fwd * (s * 0.25),
                        vel * 0.92,
                        0.0,
                        2.5,
                        0.052,
                        s * 0.85,
                        s * 0.28,
                        roll,
                        0.0,
                    );
                }
                // 3. Ejecting golden brass shell casing tumbling below the gun!
                if timer.rand_signed() > -0.15 {
                    let eject_dir = Vec3::new(
                        timer.rand_signed() * 3.5,
                        -5.5 - timer.rand_signed().abs() * 3.0,
                        timer.rand_signed() * 2.5,
                    );
                    commands.spawn((
                        Mesh3d(assets.casing_mesh.clone()),
                        MeshMaterial3d(assets.casing_mat.clone()),
                        Transform::from_translation(pos - fwd * 0.45),
                        NotShadowCaster,
                        Particle {
                            velocity: vel * 0.82 + eject_dir,
                            gravity: -16.0,
                            drag: 0.4,
                            age: 0.0,
                            max_age: 0.55,
                            start_scale: (0.8 + caliber_mm * 0.03).clamp(0.9, 2.0),
                            end_scale: (0.8 + caliber_mm * 0.03).clamp(0.9, 2.0),
                            billboard: false,
                            align_velocity: false,
                            roll: timer.rand_signed() * std::f32::consts::PI,
                            roll_speed: 22.0,
                            frames: Vec::new(),
                            last_frame_idx: 0,
                            trail_smoke: false,
                            trail_acc: 0.0,
                        },
                    ));
                }
                // 4. Wispy War Thunder gunsmoke puff!
                if !ink.enabled && caliber_mm >= 12.0 {
                    let smoke_frames = wt.map(|w| w.smoke_light_mats.clone()).unwrap_or_default();
                    let s_roll = timer.rand_signed() * std::f32::consts::PI;
                    let smoke_scale = if caliber_mm >= 18.0 { 1.65 } else { 0.85 };
                    spawn_sprite(
                        &mut commands,
                        &assets,
                        smoke_frames,
                        &assets.smoke_oil,
                        pos + fwd * 0.5,
                        vel * 0.35 + fwd * 6.0,
                        0.0,
                        3.2,
                        0.32,
                        0.35 * smoke_scale,
                        1.25 * smoke_scale,
                        s_roll,
                        1.8,
                    );
                }
            }
            VfxBurst::CannonTrail { pos, caliber_mm } => {
                let smoke_frames = wt.map(|w| w.smoke_light_mats.clone()).unwrap_or_default();
                let roll = timer.rand_signed() * std::f32::consts::PI;
                let s = (0.35 + (caliber_mm - 18.0) * 0.025).clamp(0.35, 0.95);
                spawn_sprite(
                    &mut commands,
                    &assets,
                    smoke_frames,
                    &assets.smoke_oil,
                    pos,
                    Vec3::Y * 0.6,
                    0.0,
                    2.0,
                    0.52,
                    s,
                    s * 3.4,
                    roll,
                    0.8,
                );
            }
            VfxBurst::HitSpark { pos, critical } => {
                let hit_frames = wt.map(|w| w.hit_mats.clone()).unwrap_or_default();
                let roll = timer.rand_signed() * std::f32::consts::PI;
                // Crisp War Thunder impact flak/spark billboard burst!
                spawn_sprite(
                    &mut commands,
                    &assets,
                    hit_frames,
                    &assets.spark_mat,
                    pos,
                    Vec3::ZERO,
                    0.0,
                    2.0,
                    if critical { 0.36 } else { 0.24 },
                    if critical { 1.5 } else { 0.90 },
                    if critical { 4.2 } else { 2.2 },
                    roll,
                    2.4,
                );
                // Velocity-aligned glowing HDR spark streaks (ZERO icosphere balls!)
                let spark_mat = wt
                    .and_then(|w| w.spark_streak_mat.clone())
                    .unwrap_or_else(|| assets.spark_mat.clone());
                let count = if critical { 9 } else { 5 };
                for _ in 0..count {
                    let dir = Vec3::new(
                        timer.rand_signed(),
                        timer.rand_signed(),
                        timer.rand_signed(),
                    )
                    .normalize_or(Vec3::Y);
                    let spd = if critical { 34.0 } else { 22.0 } * (0.7 + timer.rand_signed().abs() * 0.6);
                    commands.spawn((
                        Mesh3d(assets.spark_mesh.clone()),
                        MeshMaterial3d(spark_mat.clone()),
                        Transform::from_translation(pos)
                            .looking_to(dir, Vec3::Y)
                            .with_scale(Vec3::new(0.14, 0.14, if critical { 2.4 } else { 1.5 })),
                        NotShadowCaster,
                        Particle {
                            velocity: dir * spd,
                            gravity: -14.0,
                            drag: 1.5,
                            age: 0.0,
                            max_age: if critical { 0.36 } else { 0.22 },
                            start_scale: 1.0,
                            end_scale: 0.18,
                            billboard: false,
                            align_velocity: true,
                            roll: 0.0,
                            roll_speed: 0.0,
                            frames: Vec::new(),
                            last_frame_idx: 0,
                            trail_smoke: false,
                            trail_acc: 0.0,
                        },
                    ));
                }
                if critical {
                    let fire_frames = wt.map(|w| w.fire_mats.clone()).unwrap_or_default();
                    let fr = timer.rand_signed() * std::f32::consts::PI;
                    spawn_sprite(
                        &mut commands,
                        &assets,
                        fire_frames,
                        &assets.fire_outer,
                        pos,
                        Vec3::Y * 4.5,
                        0.0,
                        1.5,
                        0.48,
                        1.6,
                        4.4,
                        fr,
                        1.6,
                    );
                }
            }
            VfxBurst::Explosion { pos, scale } => {
                if let Some(ref mut a) = audio {
                    let (pan, gain) = cam_tf.map_or((0.0, 0.85), |ctf| {
                        crate::audio::spatial_pan_and_gain(ctf, pos, 320.0, 2600.0)
                    });
                    a.push_explosion(pan, gain.max(0.18), scale);
                }
                if !ink.enabled {
                    // 1. Intense War Thunder HDR blast shockwave glow (`misc_expl_glow_a`)
                    let glow_frames = wt
                        .and_then(|w| w.expl_glow_mat.clone())
                        .map(|m| vec![m])
                        .unwrap_or_default();
                    spawn_sprite(
                        &mut commands,
                        &assets,
                        glow_frames,
                        &assets.fire_core,
                        pos,
                        Vec3::ZERO,
                        0.0,
                        1.0,
                        0.36,
                        3.4 * scale,
                        14.5 * scale,
                        0.0,
                        0.0,
                    );
                    // 2. Expanding War Thunder 8x8 animated explosion flipbook fireballs!
                    let expl_frames = wt.map(|w| w.explosion_mats.clone()).unwrap_or_default();
                    for _ in 0..7 {
                        let dir = Vec3::new(
                            timer.rand_signed(),
                            timer.rand_signed() * 0.8 + 0.2,
                            timer.rand_signed(),
                        )
                        .normalize_or_zero();
                        let roll = timer.rand_signed() * std::f32::consts::PI;
                        let rspd = timer.rand_signed() * 1.4;
                        spawn_sprite(
                            &mut commands,
                            &assets,
                            expl_frames.clone(),
                            &assets.fire_outer,
                            pos + dir * (2.2 * scale),
                            dir * (19.0 * scale),
                            -2.0,
                            1.7,
                            0.92,
                            2.6 * scale,
                            9.5 * scale,
                            roll,
                            rspd,
                        );
                    }
                    // 3. Lingering dark volumetric War Thunder smoke clouds!
                    let smoke_frames = wt.map(|w| w.smoke_dark_mats.clone()).unwrap_or_default();
                    for _ in 0..8 {
                        let dir = Vec3::new(
                            timer.rand_signed(),
                            timer.rand_signed() * 0.6 + 0.45,
                            timer.rand_signed(),
                        )
                        .normalize_or_zero();
                        let roll = timer.rand_signed() * std::f32::consts::PI;
                        let rspd = timer.rand_signed() * 0.8;
                        spawn_sprite(
                            &mut commands,
                            &assets,
                            smoke_frames.clone(),
                            &assets.smoke_dark,
                            pos + dir * (2.6 * scale),
                            dir * (11.0 * scale) + Vec3::Y * 5.5,
                            1.5,
                            1.3,
                            2.4,
                            3.2 * scale,
                            13.5 * scale,
                            roll,
                            rspd,
                        );
                    }
                }
                // 4. Jagged twisted torn-aluminum wreckage shards trailing smoke!
                for _ in 0..7 {
                    let dir = Vec3::new(
                        timer.rand_signed(),
                        timer.rand_signed() * 0.7 + 0.3,
                        timer.rand_signed(),
                    )
                    .normalize_or(Vec3::Y);
                    let speed = (24.0 + timer.rand_signed().abs() * 30.0) * scale;
                    let rot_spd = 4.5 + timer.rand_signed().abs() * 6.5;
                    let (metal, size) = if ink.enabled {
                        (&assets.ink_debris, 0.36)
                    } else {
                        (&assets.debris_mat, 1.0)
                    };
                    let shard_s = (0.75 + timer.rand_signed().abs() * 0.85) * scale * size;
                    commands.spawn((
                        Mesh3d(assets.debris_shard_mesh.clone()),
                        MeshMaterial3d(metal.clone()),
                        Transform::from_translation(pos + dir * 1.6).with_scale(Vec3::splat(shard_s)),
                        Particle {
                            velocity: dir * speed,
                            gravity: -16.0,
                            drag: 0.45,
                            age: 0.0,
                            max_age: 2.3,
                            start_scale: shard_s,
                            end_scale: shard_s * 0.65,
                            billboard: false,
                            align_velocity: false,
                            roll: timer.rand_signed() * std::f32::consts::PI,
                            roll_speed: rot_spd,
                            frames: Vec::new(),
                            last_frame_idx: 0,
                            trail_smoke: !ink.enabled,
                            trail_acc: 0.0,
                        },
                    ));
                }
            }
            VfxBurst::WaterSplash { pos, scale } => {
                if let Some(ref mut a) = audio {
                    let (pan, gain) = cam_tf.map_or((0.0, 0.5), |ctf| {
                        crate::audio::spatial_pan_and_gain(ctf, pos, 180.0, 1400.0)
                    });
                    a.push_water_splash(pan, gain);
                }
                let water_frames = wt.map(|w| w.water_mats.clone()).unwrap_or_default();
                for _ in 0..3 {
                    let ox = timer.rand_signed() * 1.5 * scale;
                    let oz = timer.rand_signed() * 1.5 * scale;
                    let roll = timer.rand_signed() * 0.35;
                    spawn_sprite(
                        &mut commands,
                        &assets,
                        water_frames.clone(),
                        &assets.water_mat,
                        pos + Vec3::new(ox, 1.8 * scale, oz),
                        Vec3::new(ox * 2.0, 14.0 * scale, oz * 2.0),
                        -18.0,
                        1.1,
                        1.15,
                        1.8 * scale,
                        6.8 * scale,
                        roll,
                        0.2,
                    );
                }
            }
            VfxBurst::Parachute { pos, vel } => {
                if let Some(ref mut a) = audio {
                    a.push_bailout();
                }
                // High-detail 16-gore scalloped silk parachute canopy + 8 shroud lines + contoured WWII aviator!
                let phase = timer.rand_signed() * std::f32::consts::PI;
                commands
                    .spawn((
                        Transform::from_translation(pos + Vec3::Y * 5.5),
                        Visibility::default(),
                        ParachuteVisual {
                            velocity: vel * 0.28 + Vec3::Y * 10.0,
                            age: 0.0,
                            sway_phase: phase,
                        },
                    ))
                    .with_children(|root| {
                        // 16-gore scalloped silk dome
                        root.spawn((
                            Mesh3d(assets.canopy_mesh.clone()),
                            MeshMaterial3d(assets.chute_mat.clone()),
                            Transform::from_xyz(0.0, 4.35, 0.0),
                        ));
                        // 8 taut slender shroud suspension lines from canopy skirt to pilot risers
                        for k in 0..8 {
                            let ang = (k as f32) * std::f32::consts::TAU / 8.0;
                            let rim = Vec3::new(ang.cos() * 3.45, 4.35, ang.sin() * 3.45);
                            let riser = Vec3::new(ang.cos() * 0.28, 0.15, ang.sin() * 0.28);
                            let mid = rim.lerp(riser, 0.5);
                            let delta = rim - riser;
                            let len = delta.length();
                            root.spawn((
                                Mesh3d(assets.line_mesh.clone()),
                                MeshMaterial3d(assets.chute_mat.clone()),
                                Transform::from_translation(mid)
                                    .with_rotation(Quat::from_rotation_arc(Vec3::Y, delta / len))
                                    .with_scale(Vec3::new(1.0, len / 5.1, 1.0)),
                            ));
                        }
                        // Contoured WWII aviator (leather helmet, flight suit, Mae West life vest, arms & legs)
                        root.spawn((
                            Mesh3d(assets.helmet_mesh.clone()),
                            MeshMaterial3d(assets.pilot_helmet_mat.clone()),
                            Transform::from_xyz(0.0, -0.18, 0.0),
                        ));
                        root.spawn((
                            Mesh3d(assets.torso_mesh.clone()),
                            MeshMaterial3d(assets.pilot_suit_mat.clone()),
                            Transform::from_xyz(0.0, -0.78, 0.0),
                        ));
                        root.spawn((
                            Mesh3d(assets.vest_mesh.clone()),
                            MeshMaterial3d(assets.pilot_vest_mat.clone()),
                            Transform::from_xyz(0.0, -0.72, 0.03),
                        ));
                        for side in [-1.0_f32, 1.0] {
                            // Raised arms grasping harness risers
                            root.spawn((
                                Mesh3d(assets.limb_mesh.clone()),
                                MeshMaterial3d(assets.pilot_suit_mat.clone()),
                                Transform::from_xyz(side * 0.30, -0.32, 0.08)
                                    .with_rotation(Quat::from_rotation_z(-side * 0.35)),
                            ));
                            // Hanging legs & flight boots
                            root.spawn((
                                Mesh3d(assets.limb_mesh.clone()),
                                MeshMaterial3d(assets.pilot_suit_mat.clone()),
                                Transform::from_xyz(side * 0.14, -1.48, 0.04)
                                    .with_rotation(Quat::from_rotation_x(0.14)),
                            ));
                        }
                    });
            }
            VfxBurst::FlakBurst { pos, scale } => {
                // Airburst proximity-fuse / rocket flak puff + bright radial shrapnel!
                spawn_sprite(
                    &mut commands,
                    &assets,
                    Vec::new(),
                    &assets.smoke_dark,
                    pos,
                    Vec3::Y * 2.0,
                    0.0,
                    2.0,
                    0.95,
                    1.6 * scale,
                    6.8 * scale,
                    timer.rand_signed() * std::f32::consts::PI,
                    0.8,
                );
                spawn_sprite(
                    &mut commands,
                    &assets,
                    Vec::new(),
                    &assets.flare_mat,
                    pos,
                    Vec3::ZERO,
                    0.0,
                    1.0,
                    0.18,
                    1.2 * scale,
                    4.5 * scale,
                    0.0,
                    0.0,
                );
                for _ in 0..10 {
                    let dir = Vec3::new(
                        timer.rand_signed(),
                        timer.rand_signed(),
                        timer.rand_signed(),
                    )
                    .normalize_or(Vec3::Y);
                    commands.spawn((
                        Mesh3d(assets.spark_mesh.clone()),
                        MeshMaterial3d(assets.gold_swap_mat.clone()),
                        Transform::from_translation(pos)
                            .looking_to(dir, Vec3::Y)
                            .with_scale(Vec3::new(0.18 * scale, 0.18 * scale, 2.8 * scale)),
                        NotShadowCaster,
                        Particle {
                            velocity: dir * (42.0 * scale),
                            gravity: -9.8,
                            drag: 2.2,
                            age: 0.0,
                            max_age: 0.30,
                            start_scale: 1.0,
                            end_scale: 0.15,
                            billboard: false,
                            align_velocity: true,
                            roll: 0.0,
                            roll_speed: 0.0,
                            frames: Vec::new(),
                            last_frame_idx: 0,
                            trail_smoke: false,
                            trail_acc: 0.0,
                        },
                    ));
                }
            }
            VfxBurst::ChaffFlareBurst { pos, vel, right, up } => {
                if let Some(ref mut a) = audio {
                    a.push_flyby_crack(0.0, 0.9);
                }
                // 14 blazing white-gold magnesium flares fanning outward and trailing smoke
                for k in 0..14 {
                    let ang = std::f32::consts::TAU * (k as f32) / 14.0;
                    let fan = (right * ang.cos() + up * (ang.sin() * 0.7 - 0.35)).normalize_or(Vec3::NEG_Y);
                    let fvel = vel * 0.45 + fan * (28.0 + (k % 3) as f32 * 9.0);
                    commands.spawn((
                        Mesh3d(assets.spark_mesh.clone()),
                        MeshMaterial3d(assets.flare_mat.clone()),
                        Transform::from_translation(pos)
                            .looking_to(fvel.normalize_or(Vec3::NEG_Y), Vec3::Y)
                            .with_scale(Vec3::new(0.55, 0.55, 2.2)),
                        NotShadowCaster,
                        Particle {
                            velocity: fvel,
                            gravity: -14.0,
                            drag: 1.15,
                            age: 0.0,
                            max_age: 2.4,
                            start_scale: 1.0,
                            end_scale: 0.25,
                            billboard: false,
                            align_velocity: true,
                            roll: 0.0,
                            roll_speed: 0.0,
                            frames: Vec::new(),
                            last_frame_idx: 0,
                            trail_smoke: true,
                            trail_acc: 0.0,
                        },
                    ));
                }
                // 24 shimmering silver chaff foil ribbons fluttering behind the plane
                for _ in 0..24 {
                    let dir = Vec3::new(
                        timer.rand_signed(),
                        timer.rand_signed(),
                        timer.rand_signed(),
                    )
                    .normalize_or(Vec3::Y);
                    commands.spawn((
                        Mesh3d(assets.debris_shard_mesh.clone()),
                        MeshMaterial3d(assets.chaff_mat.clone()),
                        Transform::from_translation(pos + dir * 2.5)
                            .with_scale(Vec3::new(0.55, 0.14, 1.1)),
                        NotShadowCaster,
                        Particle {
                            velocity: vel * 0.25 + dir * (22.0 + timer.rand_signed().abs() * 24.0),
                            gravity: -2.8,
                            drag: 2.2,
                            age: 0.0,
                            max_age: 3.4,
                            start_scale: 0.9,
                            end_scale: 0.45,
                            billboard: false,
                            align_velocity: false,
                            roll: timer.rand_signed() * std::f32::consts::PI,
                            roll_speed: 9.0 + timer.rand_signed().abs() * 8.0,
                            frames: Vec::new(),
                            last_frame_idx: 0,
                            trail_smoke: false,
                            trail_acc: 0.0,
                        },
                    ));
                }
            }
            VfxBurst::NanoHeal { pos, vel } => {
                if let Some(ref mut a) = audio {
                    a.push_unlock_reward();
                }
                // Emerald-cyan swirling repair halo + ascending glowing nanite sparks
                for k in 0..26 {
                    let ang = std::f32::consts::TAU * (k as f32) / 26.0;
                    let ring = Vec3::new(ang.cos(), (k as f32 / 26.0 - 0.5) * 0.9, ang.sin()).normalize_or(Vec3::Y);
                    let start = pos + ring * (2.8 + (k % 3) as f32 * 1.4);
                    let out = Vec3::new(-ang.sin(), 0.75, ang.cos()).normalize_or(Vec3::Y);
                    commands.spawn((
                        Mesh3d(assets.spark_mesh.clone()),
                        MeshMaterial3d(assets.nano_mat.clone()),
                        Transform::from_translation(start)
                            .looking_to(out, Vec3::Y)
                            .with_scale(Vec3::new(0.30, 0.30, 2.6)),
                        NotShadowCaster,
                        Particle {
                            velocity: vel * 0.85 + ring * 10.0 + out * 14.0,
                            gravity: 4.0,
                            drag: 1.4,
                            age: 0.0,
                            max_age: 0.85,
                            start_scale: 1.1,
                            end_scale: 0.15,
                            billboard: false,
                            align_velocity: true,
                            roll: 0.0,
                            roll_speed: 0.0,
                            frames: Vec::new(),
                            last_frame_idx: 0,
                            trail_smoke: false,
                            trail_acc: 0.0,
                        },
                    ));
                }
            }
            VfxBurst::NewtypeFlash { pos, vel } => {
                if let Some(ref mut a) = audio {
                    a.push_flyby_crack(0.0, 0.75);
                }
                // Sharp cyan-gold electric instinct burst
                for k in 0..18 {
                    let ang = std::f32::consts::TAU * (k as f32) / 18.0;
                    let dir = Vec3::new(
                        ang.cos(),
                        ((k % 5) as f32 - 2.0) * 0.35,
                        ang.sin(),
                    )
                    .normalize_or(Vec3::Y);
                    let mat = if k % 3 == 0 {
                        assets.flare_mat.clone()
                    } else {
                        assets.cyan_flash_mat.clone()
                    };
                    commands.spawn((
                        Mesh3d(assets.spark_mesh.clone()),
                        MeshMaterial3d(mat),
                        Transform::from_translation(pos)
                            .looking_to(dir, Vec3::Y)
                            .with_scale(Vec3::new(0.24, 0.24, 4.2)),
                        NotShadowCaster,
                        Particle {
                            velocity: vel * 0.75 + dir * 48.0,
                            gravity: 0.0,
                            drag: 3.0,
                            age: 0.0,
                            max_age: 0.38,
                            start_scale: 1.0,
                            end_scale: 0.1,
                            billboard: false,
                            align_velocity: true,
                            roll: 0.0,
                            roll_speed: 0.0,
                            frames: Vec::new(),
                            last_frame_idx: 0,
                            trail_smoke: false,
                            trail_acc: 0.0,
                        },
                    ));
                }
            }
            VfxBurst::HotSwapArrival {
                eject_pos,
                arrive_pos,
                arrive_fwd,
                vel,
            } => {
                if let Some(ref mut a) = audio {
                    a.push_explosion(0.0, 0.95, 1.6);
                    a.push_engine_start();
                    a.push_medal();
                }
                // 1. Rocket ejection upward fire plume at the abandoned wreck!
                for k in 0..16 {
                    let ang = std::f32::consts::TAU * (k as f32) / 16.0;
                    let dir = Vec3::new(ang.cos() * 0.38, 1.0, ang.sin() * 0.38).normalize_or(Vec3::Y);
                    commands.spawn((
                        Mesh3d(assets.spark_mesh.clone()),
                        MeshMaterial3d(assets.gold_swap_mat.clone()),
                        Transform::from_translation(eject_pos + Vec3::Y * 3.0)
                            .looking_to(dir, Vec3::X)
                            .with_scale(Vec3::new(0.42, 0.42, 4.8)),
                        NotShadowCaster,
                        Particle {
                            velocity: dir * (52.0 + (k % 4) as f32 * 14.0),
                            gravity: -8.0,
                            drag: 1.1,
                            age: 0.0,
                            max_age: 1.1,
                            start_scale: 1.2,
                            end_scale: 0.2,
                            billboard: false,
                            align_velocity: true,
                            roll: 0.0,
                            roll_speed: 0.0,
                            frames: Vec::new(),
                            last_frame_idx: 0,
                            trail_smoke: true,
                            trail_acc: 0.0,
                        },
                    ));
                }
                // 2. Blazing golden-cyan energy arc linking ejection to the incoming reserve aircraft!
                for step in 1..16 {
                    let t = step as f32 / 16.0;
                    let arc = eject_pos.lerp(arrive_pos, t) + Vec3::Y * (t * (1.0 - t) * 95.0);
                    let mat = if step % 2 == 0 {
                        assets.cyan_flash_mat.clone()
                    } else {
                        assets.gold_swap_mat.clone()
                    };
                    spawn_sprite(
                        &mut commands,
                        &assets,
                        Vec::new(),
                        &mat,
                        arc,
                        Vec3::Y * 6.0,
                        0.0,
                        1.5,
                        0.75 + t * 0.45,
                        2.8,
                        9.5,
                        t * 4.0,
                        2.2,
                    );
                }
                // 3. Dramatic twin-ring sonic reinforcement starburst around the arriving aircraft!
                let fwd = arrive_fwd.normalize_or(Vec3::NEG_Z);
                let side = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
                let local_up = side.cross(fwd).normalize_or(Vec3::Y);
                for k in 0..32 {
                    let ang = std::f32::consts::TAU * (k as f32) / 32.0;
                    let ring_dir = (side * ang.cos() + local_up * ang.sin()).normalize_or(Vec3::X);
                    let burst_dir = (ring_dir * 0.88 - fwd * 0.48).normalize_or(ring_dir);
                    let mat = if k % 2 == 0 {
                        assets.gold_swap_mat.clone()
                    } else {
                        assets.cyan_flash_mat.clone()
                    };
                    commands.spawn((
                        Mesh3d(assets.spark_mesh.clone()),
                        MeshMaterial3d(mat),
                        Transform::from_translation(arrive_pos + ring_dir * 4.0)
                            .looking_to(burst_dir, Vec3::Y)
                            .with_scale(Vec3::new(0.45, 0.45, 7.5)),
                        NotShadowCaster,
                        Particle {
                            velocity: vel * 0.75 + burst_dir * (65.0 + (k % 3) as f32 * 18.0),
                            gravity: 0.0,
                            drag: 2.1,
                            age: 0.0,
                            max_age: 0.95,
                            start_scale: 1.35,
                            end_scale: 0.12,
                            billboard: false,
                            align_velocity: true,
                            roll: 0.0,
                            roll_speed: 0.0,
                            frames: Vec::new(),
                            last_frame_idx: 0,
                            trail_smoke: false,
                            trail_acc: 0.0,
                        },
                    ));
                }
                // Lingering glowing shockwave core halo
                spawn_sprite(
                    &mut commands,
                    &assets,
                    Vec::new(),
                    &assets.flare_mat,
                    arrive_pos,
                    vel * 0.55,
                    0.0,
                    2.0,
                    0.55,
                    5.0,
                    26.0,
                    0.0,
                    1.2,
                );
            }
        }
    }
}

fn emit_aircraft_trails(
    ink: Res<ink_fx::Ink>,
    time: Res<Time>,
    mut commands: Commands,
    assets: Res<VfxAssets>,
    wt_vfx: Option<Res<WtVfxLibrary>>,
    mut timer: ResMut<TrailTimer>,
    aircraft: Query<(&Transform, &Aircraft, &DamageModel)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    timer.smoke_acc += dt;
    timer.vapor_acc += dt;

    let emit_smoke = timer.smoke_acc >= 0.055;
    if emit_smoke {
        timer.smoke_acc = 0.0;
    }
    let emit_vapor = timer.vapor_acc >= 0.040;
    if emit_vapor {
        timer.vapor_acc = 0.0;
    }
    if !emit_smoke && !emit_vapor {
        return;
    }
    let wt = wt_vfx.as_deref().filter(|w| w.ready);

    for (tf, ac, dmg) in &aircraft {
        let eng_hp = dmg.integrity(AircraftPart::Engine);
        let overall = dmg.overall_integrity();
        let burning = dmg.on_fire || eng_hp < 0.35 || overall < 0.42;
        let heavy_oil = burning || eng_hp < 0.62 || overall < 0.60;
        let coolant_leak = !heavy_oil && (eng_hp < 0.85 || overall < 0.80);

        if !ink.enabled && emit_smoke && (heavy_oil || coolant_leak) {
            let jitter = Vec3::new(
                timer.rand_signed() * 0.55,
                timer.rand_signed() * 0.55,
                timer.rand_signed() * 0.55,
            );
            let origin = tf.translation + tf.rotation * Vec3::new(0.0, 0.0, -1.5) + jitter;
            let roll = timer.rand_signed() * std::f32::consts::PI;
            let rspd = timer.rand_signed() * 1.1;

            if coolant_leak {
                let light_frames = wt.map(|w| w.smoke_light_mats.clone()).unwrap_or_default();
                spawn_sprite(
                    &mut commands,
                    &assets,
                    light_frames,
                    &assets.smoke_oil,
                    origin,
                    ac.velocity * 0.12 + Vec3::Y * 2.2,
                    0.5,
                    1.6,
                    1.05,
                    0.65,
                    3.2,
                    roll,
                    rspd,
                );
            } else {
                let dark_frames = wt.map(|w| w.smoke_dark_mats.clone()).unwrap_or_default();
                spawn_sprite(
                    &mut commands,
                    &assets,
                    dark_frames,
                    &assets.smoke_dark,
                    origin,
                    ac.velocity * 0.14 + Vec3::Y * 4.5,
                    0.8,
                    1.5,
                    if burning { 1.65 } else { 1.25 },
                    if burning { 1.35 } else { 0.95 },
                    if burning { 7.4 } else { 4.8 },
                    roll,
                    rspd,
                );
            }

            if burning {
                let fire_frames = wt.map(|w| w.fire_mats.clone()).unwrap_or_default();
                let fr = timer.rand_signed() * std::f32::consts::PI;
                spawn_sprite(
                    &mut commands,
                    &assets,
                    fire_frames,
                    &assets.fire_outer,
                    origin + tf.rotation * Vec3::new(0.0, 0.1, 0.8),
                    ac.velocity * 0.25 + Vec3::Y * 2.4,
                    0.0,
                    2.0,
                    0.36,
                    1.25,
                    3.2,
                    fr,
                    2.4,
                );
            }
        }

        // Crisp high-G wingtip vortices during sharp maneuvers!
        if emit_vapor && ac.g_load.abs() > 3.9 && ac.ias > 76.0 && !ac.on_ground {
            let half_span = ac.spec.wing_span * 0.49;
            let vapor_frames = wt
                .and_then(|w| w.vapor_mat.clone())
                .map(|m| vec![m])
                .unwrap_or_default();
            for side in [-1.0_f32, 1.0] {
                let tip = tf.translation + tf.rotation * Vec3::new(side * half_span, 0.1, 0.5);
                let roll = timer.rand_signed() * std::f32::consts::PI;
                spawn_sprite(
                    &mut commands,
                    &assets,
                    vapor_frames.clone(),
                    &assets.vapor_mat,
                    tip,
                    ac.velocity * 0.05,
                    0.0,
                    2.2,
                    0.58,
                    0.34,
                    1.35,
                    roll,
                    1.8 * side,
                );
            }
        }

        // High-altitude engine condensation trail (> 4,800 m)!
        if emit_vapor && tf.translation.y > 4800.0 && !ac.on_ground {
            let vapor_frames = wt
                .and_then(|w| w.vapor_mat.clone())
                .map(|m| vec![m])
                .unwrap_or_default();
            let tail = tf.translation + tf.rotation * Vec3::new(0.0, 0.0, ac.spec.length * 0.55);
            let roll = timer.rand_signed() * std::f32::consts::PI;
            spawn_sprite(
                &mut commands,
                &assets,
                vapor_frames,
                &assets.vapor_mat,
                tail,
                ac.velocity * 0.03,
                0.0,
                1.2,
                1.6,
                0.45,
                2.4,
                roll,
                0.4,
            );
        }
    }
}

fn step_particles(
    time: Res<Time>,
    mut commands: Commands,
    assets: Res<VfxAssets>,
    wt_vfx: Option<Res<WtVfxLibrary>>,
    cam_q: Query<&Transform, (With<ChaseCamera>, Without<Particle>)>,
    mut query: Query<(
        Entity,
        &mut Transform,
        &mut MeshMaterial3d<StandardMaterial>,
        &mut Particle,
    )>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let cam_rot = cam_q.single().map_or(Quat::IDENTITY, |t| t.rotation);
    let wt = wt_vfx.as_deref().filter(|w| w.ready);

    for (entity, mut tf, mut mat_comp, mut p) in &mut query {
        p.age += dt;
        if p.age >= p.max_age {
            commands.entity(entity).despawn();
            continue;
        }
        let t = (p.age / p.max_age).clamp(0.0, 1.0);
        let grav = p.gravity;
        let damp = (1.0 - p.drag * dt).max(0.0);
        p.velocity.y += grav * dt;
        p.velocity *= damp;
        tf.translation += p.velocity * dt;

        p.roll += p.roll_speed * dt;

        if p.billboard {
            let scale = p.start_scale + (p.end_scale - p.start_scale) * t;
            tf.scale = Vec3::splat(scale.max(0.02));
            tf.rotation = cam_rot * Quat::from_rotation_z(p.roll);
            if p.frames.len() > 1 {
                let fi = ((t * (p.frames.len() as f32 - 0.001)) as usize)
                    .min(p.frames.len() - 1);
                if fi != p.last_frame_idx {
                    p.last_frame_idx = fi;
                    mat_comp.0 = p.frames[fi].clone();
                }
            }
        } else if p.align_velocity {
            let scale = p.start_scale + (p.end_scale - p.start_scale) * t;
            tf.scale = Vec3::new(0.14 * scale, 0.14 * scale, 2.0 * scale);
            if p.velocity.length_squared() > 0.25 {
                let v = p.velocity;
                tf.rotation = Transform::from_translation(tf.translation)
                    .looking_to(v, Vec3::Y)
                    .rotation;
            }
        } else {
            let scale = p.start_scale + (p.end_scale - p.start_scale) * t;
            if p.roll_speed != 0.0 {
                tf.scale = Vec3::splat(scale.max(0.02));
                tf.rotation = Quat::from_euler(EulerRot::XYZ, p.roll, p.roll * 0.73, p.roll * 0.41);
            }
        }

        // Tumbling burning wreckage emits trailing black smoke puffs + flame flickers!
        if p.trail_smoke {
            p.trail_acc += dt;
            if p.trail_acc >= 0.075 {
                p.trail_acc = 0.0;
                let smoke_frames = wt.map(|w| w.smoke_dark_mats.clone()).unwrap_or_default();
                spawn_sprite(
                    &mut commands,
                    &assets,
                    smoke_frames,
                    &assets.smoke_dark,
                    tf.translation,
                    p.velocity * 0.12 + Vec3::Y * 2.0,
                    0.5,
                    1.8,
                    0.95,
                    0.65,
                    3.4,
                    p.roll,
                    0.8,
                );
            }
        }
    }
}

fn step_parachutes(
    time: Res<Time>,
    mut commands: Commands,
    mut chutes: Query<(Entity, &mut Transform, &mut ParachuteVisual)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    for (entity, mut tf, mut chute) in &mut chutes {
        chute.age += dt;
        if chute.age > 32.0 || tf.translation.y <= 1.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let drag = (-2.6 * dt).exp();
        chute.velocity.x *= drag;
        chute.velocity.z *= drag;
        chute.velocity.y += (-6.5 - chute.velocity.y) * (1.0 - (-2.2 * dt).exp());
        tf.translation += chute.velocity * dt;

        let bloom = (chute.age / 0.55).clamp(0.18, 1.0);
        tf.scale = Vec3::splat(bloom);
        let sway = (chute.age * 1.4 + chute.sway_phase).sin() * 0.14;
        tf.rotation = Quat::from_rotation_z(sway);
    }
}
