//! 3D Combat & Atmospheric Visual Effects:
//!
//! * **Hit sparks & critical flashes** on bullet impacts.
//! * **Multi-stage fiery explosions & shockwave flashes** when an aircraft goes down.
//! * **Engine oil smoke & fire trails** on damaged / burning aircraft.
//! * **High-G wingtip vapor contrails** during aggressive combat maneuvers.

use bevy::prelude::*;

use crate::aircraft::Aircraft;
use crate::damage::{AircraftPart, DamageModel};

/// Queued 3D VFX bursts pushed by `combat.rs` / `p0_probe.rs`.
#[derive(Clone, Debug)]
pub enum VfxBurst {
    HitSpark { pos: Vec3, critical: bool },
    Explosion { pos: Vec3, scale: f32 },
    Parachute { pos: Vec3, vel: Vec3 },
}

#[derive(Resource, Default)]
pub struct VfxQueue {
    pub bursts: Vec<VfxBurst>,
}

impl VfxQueue {
    pub fn push_hit(&mut self, pos: Vec3, critical: bool) {
        self.bursts.push(VfxBurst::HitSpark { pos, critical });
    }
    pub fn push_explosion(&mut self, pos: Vec3, scale: f32) {
        self.bursts.push(VfxBurst::Explosion { pos, scale });
    }
    pub fn push_parachute(&mut self, pos: Vec3, vel: Vec3) {
        self.bursts.push(VfxBurst::Parachute { pos, vel });
    }
}

#[derive(Resource)]
struct VfxAssets {
    puff_mesh: Handle<Mesh>,
    canopy_mesh: Handle<Mesh>,
    pilot_mesh: Handle<Mesh>,
    line_mesh: Handle<Mesh>,
    smoke_dark: Handle<StandardMaterial>,
    smoke_oil: Handle<StandardMaterial>,
    fire_core: Handle<StandardMaterial>,
    fire_outer: Handle<StandardMaterial>,
    spark_mat: Handle<StandardMaterial>,
    vapor_mat: Handle<StandardMaterial>,
    chute_mat: Handle<StandardMaterial>,
    pilot_mat: Handle<StandardMaterial>,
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
    age: f32,
    max_age: f32,
    start_scale: f32,
    end_scale: f32,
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
        app.init_resource::<VfxQueue>()
            .init_resource::<TrailTimer>()
            .add_systems(Startup, setup_vfx_assets)
            .add_systems(
                Update,
                (
                    consume_vfx_bursts,
                    emit_aircraft_trails,
                    step_particles,
                    step_parachutes,
                ),
            );
    }
}

fn setup_vfx_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let puff_mesh = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
    let canopy_mesh = meshes.add(Sphere::new(3.6).mesh().ico(2).unwrap());
    let pilot_mesh = meshes.add(Cuboid::new(0.75, 1.85, 0.55));
    let line_mesh = meshes.add(Cuboid::new(0.06, 5.2, 0.06));
    let smoke_dark = materials.add(StandardMaterial {
        base_color: Color::srgba(0.11, 0.11, 0.12, 0.72),
        perceptual_roughness: 1.0,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let smoke_oil = materials.add(StandardMaterial {
        base_color: Color::srgba(0.24, 0.25, 0.27, 0.56),
        perceptual_roughness: 1.0,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let fire_core = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.92, 0.50, 0.95),
        emissive: LinearRgba::rgb(4.5, 2.8, 0.6),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let fire_outer = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.36, 0.08, 0.88),
        emissive: LinearRgba::rgb(3.2, 0.8, 0.12),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let spark_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.92, 0.55),
        emissive: LinearRgba::rgb(5.0, 3.6, 1.0),
        unlit: true,
        ..default()
    });
    let vapor_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.92, 0.96, 1.0, 0.34),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let chute_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.97, 0.95, 0.88),
        emissive: LinearRgba::rgb(0.28, 0.26, 0.22),
        perceptual_roughness: 0.75,
        ..default()
    });
    let pilot_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.20, 0.16),
        perceptual_roughness: 0.85,
        ..default()
    });

    commands.insert_resource(VfxAssets {
        puff_mesh,
        canopy_mesh,
        pilot_mesh,
        line_mesh,
        smoke_dark,
        smoke_oil,
        fire_core,
        fire_outer,
        spark_mat,
        vapor_mat,
        chute_mat,
        pilot_mat,
    });
}

fn spawn_puff(
    commands: &mut Commands,
    mesh: &Handle<Mesh>,
    mat: &Handle<StandardMaterial>,
    pos: Vec3,
    velocity: Vec3,
    max_age: f32,
    start_scale: f32,
    end_scale: f32,
) {
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(mat.clone()),
        Transform::from_translation(pos).with_scale(Vec3::splat(start_scale)),
        Particle {
            velocity,
            age: 0.0,
            max_age,
            start_scale,
            end_scale,
        },
    ));
}

fn consume_vfx_bursts(
    mut commands: Commands,
    assets: Res<VfxAssets>,
    mut queue: ResMut<VfxQueue>,
    mut audio: Option<ResMut<crate::audio::AudioEventQueue>>,
    cam_q: Query<&Transform, With<crate::camera::ChaseCamera>>,
    mut timer: ResMut<TrailTimer>,
) {
    if queue.bursts.is_empty() {
        return;
    }
    let cam_tf = cam_q.single().ok();
    let bursts = std::mem::take(&mut queue.bursts);
    for burst in bursts {
        match burst {
            VfxBurst::HitSpark { pos, critical } => {
                let count = if critical { 7 } else { 4 };
                for _ in 0..count {
                    let dir = Vec3::new(
                        timer.rand_signed(),
                        timer.rand_signed(),
                        timer.rand_signed(),
                    )
                    .normalize_or_zero();
                    spawn_puff(
                        &mut commands,
                        &assets.puff_mesh,
                        &assets.spark_mat,
                        pos,
                        dir * (if critical { 26.0 } else { 18.0 }),
                        if critical { 0.32 } else { 0.20 },
                        if critical { 0.85 } else { 0.55 },
                        0.08,
                    );
                }
                if critical {
                    spawn_puff(
                        &mut commands,
                        &assets.puff_mesh,
                        &assets.fire_outer,
                        pos,
                        Vec3::Y * 4.0,
                        0.45,
                        1.4,
                        3.6,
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
                // Bright flash core
                spawn_puff(
                    &mut commands,
                    &assets.puff_mesh,
                    &assets.fire_core,
                    pos,
                    Vec3::ZERO,
                    0.42,
                    2.5 * scale,
                    9.5 * scale,
                );
                // Expanding fireballs
                for _ in 0..8 {
                    let dir = Vec3::new(
                        timer.rand_signed(),
                        timer.rand_signed() * 0.8 + 0.2,
                        timer.rand_signed(),
                    )
                    .normalize_or_zero();
                    spawn_puff(
                        &mut commands,
                        &assets.puff_mesh,
                        &assets.fire_outer,
                        pos + dir * (1.8 * scale),
                        dir * (18.0 * scale),
                        0.75,
                        2.0 * scale,
                        6.8 * scale,
                    );
                }
                // Lingering black smoke clouds
                for _ in 0..7 {
                    let dir = Vec3::new(
                        timer.rand_signed(),
                        timer.rand_signed() * 0.6 + 0.5,
                        timer.rand_signed(),
                    )
                    .normalize_or_zero();
                    spawn_puff(
                        &mut commands,
                        &assets.puff_mesh,
                        &assets.smoke_dark,
                        pos + dir * (2.2 * scale),
                        dir * (10.0 * scale) + Vec3::Y * 5.0,
                        1.85,
                        2.6 * scale,
                        11.0 * scale,
                    );
                }
            }
            VfxBurst::Parachute { pos, vel } => {
                // Crisp 3D silk parachute canopy + shroud lines + descending pilot figure!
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
                        // Flattened cream-white silk canopy dome
                        root.spawn((
                            Mesh3d(assets.canopy_mesh.clone()),
                            MeshMaterial3d(assets.chute_mat.clone()),
                            Transform::from_xyz(0.0, 4.8, 0.0)
                                .with_scale(Vec3::new(1.0, 0.46, 1.0)),
                        ));
                        // 4 suspension shroud lines
                        for (sx, sz) in [(-1.3, -1.3), (1.3, -1.3), (-1.3, 1.3), (1.3, 1.3)] {
                            root.spawn((
                                Mesh3d(assets.line_mesh.clone()),
                                MeshMaterial3d(assets.chute_mat.clone()),
                                Transform::from_xyz(sx * 0.65, 2.0, sz * 0.65)
                                    .with_rotation(Quat::from_euler(
                                        EulerRot::XYZ,
                                        sz * 0.20,
                                        0.0,
                                        -sx * 0.20,
                                    )),
                            ));
                        }
                        // Hanging pilot silhouette beneath harness
                        root.spawn((
                            Mesh3d(assets.pilot_mesh.clone()),
                            MeshMaterial3d(assets.pilot_mat.clone()),
                            Transform::from_xyz(0.0, -0.7, 0.0),
                        ));
                    });
            }
        }
    }
}

fn emit_aircraft_trails(
    time: Res<Time>,
    mut commands: Commands,
    assets: Res<VfxAssets>,
    mut timer: ResMut<TrailTimer>,
    aircraft: Query<(&Transform, &Aircraft, &DamageModel)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    timer.smoke_acc += dt;
    timer.vapor_acc += dt;

    let emit_smoke = timer.smoke_acc >= 0.065;
    if emit_smoke {
        timer.smoke_acc = 0.0;
    }
    let emit_vapor = timer.vapor_acc >= 0.045;
    if emit_vapor {
        timer.vapor_acc = 0.0;
    }
    if !emit_smoke && !emit_vapor {
        return;
    }

    for (tf, ac, dmg) in &aircraft {
        let eng_hp = dmg.integrity(AircraftPart::Engine);
        let overall = dmg.overall_integrity();
        let burning = dmg.on_fire || eng_hp < 0.35 || overall < 0.42;
        let smoking = burning || eng_hp < 0.78 || overall < 0.72;

        if emit_smoke && (smoking || burning) {
            let jitter = Vec3::new(
                timer.rand_signed() * 0.6,
                timer.rand_signed() * 0.6,
                timer.rand_signed() * 0.6,
            );
            let origin = tf.translation + tf.rotation * Vec3::new(0.0, 0.0, -1.8) + jitter;
            let smoke_mat = if burning {
                &assets.smoke_dark
            } else {
                &assets.smoke_oil
            };
            spawn_puff(
                &mut commands,
                &assets.puff_mesh,
                smoke_mat,
                origin,
                ac.velocity * 0.14 + Vec3::Y * 4.5,
                if burning { 1.45 } else { 1.05 },
                if burning { 1.1 } else { 0.75 },
                if burning { 6.2 } else { 3.8 },
            );
            if burning {
                spawn_puff(
                    &mut commands,
                    &assets.puff_mesh,
                    &assets.fire_outer,
                    origin,
                    ac.velocity * 0.22 + Vec3::Y * 2.0,
                    0.34,
                    0.95,
                    2.6,
                );
            }
        }

        // Crisp high-G wingtip vapor trails during sharp turns!
        if emit_vapor && ac.g_load.abs() > 4.2 && ac.ias > 82.0 && !ac.on_ground {
            let half_span = ac.spec.wing_span * 0.49;
            for side in [-1.0_f32, 1.0] {
                let tip = tf.translation + tf.rotation * Vec3::new(side * half_span, 0.1, 0.5);
                spawn_puff(
                    &mut commands,
                    &assets.puff_mesh,
                    &assets.vapor_mat,
                    tip,
                    ac.velocity * 0.06,
                    0.55,
                    0.28,
                    1.05,
                );
            }
        }
    }
}

fn step_particles(
    time: Res<Time>,
    mut commands: Commands,
    mut query: Query<(Entity, &mut Transform, &mut Particle)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    for (entity, mut tf, mut p) in &mut query {
        p.age += dt;
        if p.age >= p.max_age {
            commands.entity(entity).despawn();
            continue;
        }
        let t = (p.age / p.max_age).clamp(0.0, 1.0);
        tf.translation += p.velocity * dt;
        p.velocity *= (1.0 - 1.8 * dt).max(0.0);
        let scale = p.start_scale + (p.end_scale - p.start_scale) * t;
        tf.scale = Vec3::splat(scale.max(0.02));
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
        // High canopy drag rapidly arrests horizontal aircraft momentum and settles to -6.5 m/s sink!
        let drag = (-2.6 * dt).exp();
        chute.velocity.x *= drag;
        chute.velocity.z *= drag;
        chute.velocity.y += (-6.5 - chute.velocity.y) * (1.0 - (-2.2 * dt).exp());
        tf.translation += chute.velocity * dt;

        // Canopy blooms open in the first 0.55s and gently sways as it drifts down.
        let bloom = (chute.age / 0.55).clamp(0.18, 1.0);
        tf.scale = Vec3::splat(bloom);
        let sway = (chute.age * 1.4 + chute.sway_phase).sin() * 0.14;
        tf.rotation = Quat::from_rotation_z(sway);
    }
}
