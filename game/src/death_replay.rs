//! Cinematic Death Replay System (Req #9):
//!
//! 1. **Live 10.5s Combat Ring Buffer (`30 Hz`)**: Continuously records player
//!    transform, every AI fighter's transform/plane/rank, and active ballistic
//!    tracer segments during live combat with negligible CPU cost.
//! 2. **Stage 1 — Killer Cam (`0.0s -> 2.0s`)**: The instant the player is shot
//!    down, smoothly tracks the enemy killer aircraft for 2.0 seconds!
//! 3. **Stage 2 — God's-Eye 10s Rewind + Kill-Moment Slow-Mo (`0.22×`)**:
//!    Spawns real 3D ghost models of the player & enemies, glowing flight
//!    trajectory trails, and lethal tracer bursts replaying the final 10 seconds
//!    before death with dramatic slow-motion around the fatal hit!
//! 4. **Interruptible & Auto-Looping From Random Angles**:
//!    Once Stage 2 begins, the player can interrupt immediately (`Enter`/`R`/click)
//!    to launch the next run, or watch idle as each completed replay automatically
//!    picks a new randomized God's-Eye camera angle and plays again!

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::ai::FighterAi;
use crate::aircraft::{
    Aircraft, AircraftRegistry, PlayerControlled, spawn_aircraft_with_rank,
};
use crate::combat::Projectile;
use crate::damage::DamageModel;
use crate::p0_probe::AiControlled;
use crate::roguelike::{EnemyRank, RoguelikeRun, RunPhase};
use crate::vfx::VfxQueue;

const SAMPLE_INTERVAL_SECS: f32 = 1.0 / 30.0;
const MAX_RECORD_SECS: f32 = 10.6;
const KILLER_CAM_SECS: f32 = 2.0;

#[derive(Clone, Debug)]
pub struct ReplayActorFrame {
    pub entity_bits: u64,
    pub plane_name: String,
    pub pos: Vec3,
    pub rot: Quat,
    pub rank: EnemyRank,
}

#[derive(Clone, Debug)]
pub struct ReplayTracerSeg {
    pub pos: Vec3,
    pub dir: Vec3,
}

#[derive(Clone, Debug)]
pub struct ReplayFrame {
    pub t: f32,
    pub player_plane: String,
    pub player_pos: Vec3,
    pub player_rot: Quat,
    pub player_bailed: bool,
    pub enemies: Vec<ReplayActorFrame>,
    pub tracers: Vec<ReplayTracerSeg>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ReplayStage {
    #[default]
    Idle,
    /// Stage 1: Track the enemy aircraft that shot you down for 2.0s.
    KillerCam,
    /// Stage 2: God's-Eye 10s replay with slow-mo kill moment & auto-looping angles!
    GodEyeRewind,
}

#[derive(Resource)]
pub struct DeathReplayState {
    pub stage: ReplayStage,
    pub frames: VecDeque<ReplayFrame>,
    pub sample_accum: f32,
    pub combat_clock: f32,

    // --- Trigger metadata ---
    pub killer_entity: Option<Entity>,
    pub killer_name: String,
    pub cause_zh: String,
    pub death_pos: Vec3,

    // --- Playback state ---
    pub stage_timer: f32,
    pub playback_t: f32,
    pub t_start: f32,
    pub t_end: f32,
    pub is_slow_mo: bool,
    pub death_vfx_fired: bool,
    pub loop_count: u32,
    pub angle_az_rad: f32,
    pub angle_elev_rad: f32,
    pub angle_dist_m: f32,
    pub angle_rng: u64,

    // --- Live camera pose written for `chase_camera` to read cleanly ---
    pub active_cam_pos: Vec3,
    pub active_cam_look: Vec3,
    pub active_cam_fov: f32,
    pub ghosts_spawned: bool,
}

impl Default for DeathReplayState {
    fn default() -> Self {
        Self {
            stage: ReplayStage::Idle,
            frames: VecDeque::with_capacity(360),
            sample_accum: 0.0,
            combat_clock: 0.0,
            killer_entity: None,
            killer_name: String::new(),
            cause_zh: String::new(),
            death_pos: Vec3::new(0.0, 1000.0, 0.0),
            stage_timer: 0.0,
            playback_t: 0.0,
            t_start: 0.0,
            t_end: 0.0,
            is_slow_mo: false,
            death_vfx_fired: false,
            loop_count: 0,
            angle_az_rad: 0.6,
            angle_elev_rad: 0.85,
            angle_dist_m: 340.0,
            angle_rng: 0xDEAD_4100_9999_u64,
            active_cam_pos: Vec3::new(0.0, 1200.0, 300.0),
            active_cam_look: Vec3::new(0.0, 1000.0, 0.0),
            active_cam_fov: 44.0_f32.to_radians(),
            ghosts_spawned: false,
        }
    }
}

impl DeathReplayState {
    pub fn reset_for_new_combat(&mut self) {
        self.stage = ReplayStage::Idle;
        self.frames.clear();
        self.sample_accum = 0.0;
        self.combat_clock = 0.0;
        self.killer_entity = None;
        self.killer_name.clear();
        self.cause_zh.clear();
        self.stage_timer = 0.0;
        self.is_slow_mo = false;
        self.death_vfx_fired = false;
        self.loop_count = 0;
        self.ghosts_spawned = false;
    }

    pub fn begin_death_replay(
        &mut self,
        killer_entity: Option<Entity>,
        killer_name: String,
        death_pos: Vec3,
        cause_zh: String,
        seed: u64,
    ) {
        self.stage = ReplayStage::KillerCam;
        self.stage_timer = 0.0;
        self.killer_entity = killer_entity;
        self.killer_name = if killer_name.is_empty() {
            "敌方战机".into()
        } else {
            killer_name
        };
        self.death_pos = death_pos;
        self.cause_zh = cause_zh;
        self.loop_count = 0;
        self.ghosts_spawned = false;
        self.death_vfx_fired = false;
        self.is_slow_mo = false;
        self.angle_rng = (seed ^ 0xA55A_55AA_1234_5678) | 1;

        self.t_end = self.frames.back().map_or(self.combat_clock, |f| f.t);
        self.t_start = self
            .frames
            .front()
            .map_or((self.t_end - 10.0).max(0.0), |f| f.t.max(self.t_end - 10.0));
        self.playback_t = self.t_start;
        self.pick_new_random_angle();
    }

    fn next_rand_f32(&mut self) -> f32 {
        let mut x = self.angle_rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.angle_rng = x;
        ((x >> 40) as f32) / ((1u64 << 24) as f32)
    }

    /// Pick a noticeably different randomized God's-Eye camera angle for each replay pass!
    pub fn pick_new_random_angle(&mut self) {
        let delta_az = 1.15 + self.next_rand_f32() * 2.1; // +66° .. +186° shift every loop!
        self.angle_az_rad = (self.angle_az_rad + delta_az).rem_euclid(std::f32::consts::TAU);
        self.angle_elev_rad = (36.0 + self.next_rand_f32() * 34.0).to_radians(); // 36°..70° God's-eye
        self.angle_dist_m = 250.0 + self.next_rand_f32() * 190.0; // 250m..440m tactical framing
    }

    pub fn can_interrupt(&self) -> bool {
        self.stage != ReplayStage::Idle
    }

    pub fn next_angle(&mut self) {
        if !self.can_interrupt() { return; }
        self.pick_new_random_angle();
        if self.stage == ReplayStage::KillerCam {
            // Let the normal stage transition clean up live aircraft first.
            self.stage_timer = KILLER_CAM_SECS;
        } else {
            self.playback_t = self.t_start;
            self.death_vfx_fired = false;
            self.loop_count += 1;
        }
    }

    pub fn progress_frac(&self) -> f32 {
        let span = (self.t_end - self.t_start).max(0.1);
        ((self.playback_t - self.t_start) / span).clamp(0.0, 1.0)
    }

    pub fn sample_frame(&self, t: f32) -> Option<(&ReplayFrame, &ReplayFrame, f32)> {
        if self.frames.is_empty() {
            return None;
        }
        if self.frames.len() == 1 {
            return Some((&self.frames[0], &self.frames[0], 0.0));
        }
        let mut hi = self.frames.len() - 1;
        for i in 1..self.frames.len() {
            if self.frames[i].t >= t {
                hi = i;
                break;
            }
        }
        let lo = hi.saturating_sub(1);
        let a = &self.frames[lo];
        let b = &self.frames[hi];
        let denom = (b.t - a.t).max(1e-4);
        let alpha = ((t - a.t) / denom).clamp(0.0, 1.0);
        Some((a, b, alpha))
    }
}

#[derive(Component)]
struct ReplayGhost;

#[derive(Component)]
struct ReplayPlayerGhost;

#[derive(Component)]
struct ReplayEnemyGhost(u64);

#[derive(Component)]
struct ReplayTracerVisual(usize);

pub struct DeathReplayPlugin;

impl Plugin for DeathReplayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DeathReplayState>().add_systems(
            Update,
            (
                record_combat_replay,
                step_death_replay
                    .after(crate::roguelike_ui::PreparePage)
                    .before(crate::camera::CameraSet)
                    .run_if(|cut: Option<Res<crate::roguelike_ui::BattleCut>>| {
                        cut.is_none_or(|c| c.pullback.is_none())
                    }),
            ),
        );
    }
}

/// Continuously sample the last 10.5 seconds of live 3D combat at 30 Hz.
#[allow(clippy::type_complexity)]
fn record_combat_replay(
    time: Res<Time>,
    run: Res<RoguelikeRun>,
    mut replay: ResMut<DeathReplayState>,
    player_q: Query<(&Transform, &Aircraft, &DamageModel), With<PlayerControlled>>,
    enemy_q: Query<
        (Entity, &Transform, &Aircraft, &DamageModel, &FighterAi),
        (With<AiControlled>, Without<PlayerControlled>),
    >,
    proj_q: Query<(&Transform, &Projectile)>,
) {
    if !run.active || run.phase != RunPhase::InCombat {
        return;
    }
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    replay.combat_clock += dt;
    replay.sample_accum += dt;
    if replay.sample_accum < SAMPLE_INTERVAL_SECS {
        return;
    }
    replay.sample_accum = 0.0;

    let Ok((p_tf, p_ac, p_dmg)) = player_q.single() else {
        return;
    };

    let mut enemies = Vec::new();
    for (ent, tf, ac, _dmg, _ai) in &enemy_q {
        let rank = run
            .active_encounter
            .as_ref()
            .and_then(|enc| enc.enemies.iter().find(|s| s.plane_name == ac.spec.name))
            .map(|s| s.rank)
            .unwrap_or(EnemyRank::Regular);
        enemies.push(ReplayActorFrame {
            entity_bits: ent.to_bits(),
            plane_name: ac.spec.name.clone(),
            pos: tf.translation,
            rot: tf.rotation,
            rank,
        });
    }

    let mut tracers = Vec::with_capacity(40);
    let p_pos = p_tf.translation;
    for (ptf, proj) in &proj_q {
        if tracers.len() >= 40 {
            break;
        }
        if ptf.translation.distance_squared(p_pos) < 900.0 * 900.0 {
            tracers.push(ReplayTracerSeg {
                pos: ptf.translation,
                dir: proj.velocity.normalize_or_zero(),
            });
        }
    }

    let now = replay.combat_clock;
    replay.frames.push_back(ReplayFrame {
        t: now,
        player_plane: p_ac.spec.name.clone(),
        player_pos: p_tf.translation,
        player_rot: p_tf.rotation,
        player_bailed: p_dmg.bailed_out,
        enemies,
        tracers,
    });

    while let Some(front) = replay.frames.front() {
        if now - front.t > MAX_RECORD_SECS {
            replay.frames.pop_front();
        } else {
            break;
        }
    }
}

/// Drive Stage 1 (2.0s Killer Cam) -> Stage 2 (Looping God's-Eye 10s Slow-Mo Rewind).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn step_death_replay(
    mut commands: Commands,
    real_time: Res<Time<Real>>,
    run: Res<RoguelikeRun>,
    registry: Res<AircraftRegistry>,
    mut replay: ResMut<DeathReplayState>,
    mut vfx: Option<ResMut<VfxQueue>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    live_aircraft: Query<
        (Entity, &Transform, &Aircraft, Option<&AiControlled>),
        (
            Or<(With<PlayerControlled>, With<AiControlled>)>,
            Without<ReplayGhost>,
        ),
    >,
    live_proj: Query<Entity, (With<Projectile>, Without<ReplayGhost>)>,
    ghosts: Query<Entity, With<ReplayGhost>>,
    mut p_ghost_q: Query<
        &mut Transform,
        (
            With<ReplayPlayerGhost>,
            Without<ReplayEnemyGhost>,
            Without<ReplayTracerVisual>,
            Without<PlayerControlled>,
            Without<AiControlled>,
        ),
    >,
    mut e_ghost_q: Query<
        (&ReplayEnemyGhost, &mut Transform),
        (
            Without<ReplayPlayerGhost>,
            Without<ReplayTracerVisual>,
            Without<PlayerControlled>,
            Without<AiControlled>,
        ),
    >,
    mut tracer_q: Query<
        (&ReplayTracerVisual, &mut Transform, &mut Visibility),
        (
            Without<ReplayPlayerGhost>,
            Without<ReplayEnemyGhost>,
            Without<PlayerControlled>,
            Without<AiControlled>,
        ),
    >,
) {
    if !run.is_death_replay() {
        if replay.ghosts_spawned || !ghosts.is_empty() {
            for e in &ghosts {
                commands.entity(e).despawn();
            }
            replay.ghosts_spawned = false;
            replay.stage = ReplayStage::Idle;
        }
        return;
    }

    let rdt = real_time.delta_secs().min(0.05);
    replay.stage_timer += rdt;

    match replay.stage {
        ReplayStage::Idle => {}
        // === STAGE 1: 2.0-SECOND KILLER CAM ===
        ReplayStage::KillerCam => {
            // Locate killer aircraft live in 3D space (fallback: nearest surviving enemy or death_pos)
            let killer_pose = replay
                .killer_entity
                .and_then(|ke| live_aircraft.get(ke).ok())
                .or_else(|| {
                    live_aircraft
                        .iter()
                        .filter(|(_, _, _, ai)| ai.is_some())
                        .min_by(|a, b| {
                            a.1.translation
                                .distance_squared(replay.death_pos)
                                .total_cmp(&b.1.translation.distance_squared(replay.death_pos))
                        })
                });

            if let Some((_, k_tf, _, _)) = killer_pose {
                let k_fwd = k_tf.rotation * Vec3::NEG_Z;
                let k_right = k_tf.rotation * Vec3::X;
                let orbit = replay.stage_timer * 0.55;
                let cam_offset = -k_fwd * 24.0 + k_right * (orbit.sin() * 9.0) + Vec3::Y * 7.5;
                replay.active_cam_pos = k_tf.translation + cam_offset;
                replay.active_cam_look = k_tf.translation + k_fwd * 4.0;
                replay.active_cam_fov = 40.0_f32.to_radians();
            } else {
                let orbit = replay.stage_timer * 0.8;
                replay.active_cam_pos = replay.death_pos
                    + Vec3::new(orbit.sin() * 48.0, 18.0, orbit.cos() * 48.0);
                replay.active_cam_look = replay.death_pos;
                replay.active_cam_fov = 44.0_f32.to_radians();
            }

            // After 2.0 seconds on the killer -> transition to Stage 2 God's-Eye 10s Rewind!
            if replay.stage_timer >= KILLER_CAM_SECS {
                // Despawn live combat planes/projectiles so ghost replay actors own the sky cleanly
                for (ent, _, _, _) in &live_aircraft {
                    commands.entity(ent).despawn();
                }
                for p in &live_proj {
                    commands.entity(p).despawn();
                }
                replay.stage = ReplayStage::GodEyeRewind;
                replay.stage_timer = 0.0;
                replay.playback_t = replay.t_start;
                replay.death_vfx_fired = false;
                replay.is_slow_mo = false;
                replay.loop_count = 1;
            }
        }
        // === STAGE 2: GOD'S-EYE 10s REWIND + SLOW-MO KILL MOMENT + RANDOM ANGLE LOOP ===
        ReplayStage::GodEyeRewind => {
            // Spawn 3D ghost models + glowing flight trajectory ribbons once on entering Stage 2!
            if !replay.ghosts_spawned && !replay.frames.is_empty() {
                replay.ghosts_spawned = true;
                let first = replay.frames.front().unwrap().clone();
                let last = replay.frames.back().unwrap().clone();

                // 1. Player 3D ghost fighter
                if let Some(p_spec) = registry
                    .get(&first.player_plane)
                    .or_else(|| registry.specs.first())
                    .cloned()
                {
                    let ghost_ent = spawn_aircraft_with_rank(
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        Aircraft::new(p_spec),
                        Transform::from_translation(first.player_pos)
                            .with_rotation(first.player_rot),
                        EnemyRank::Regular,
                    );
                    commands
                        .entity(ghost_ent)
                        .insert((ReplayGhost, ReplayPlayerGhost));
                }

                // 2. Enemy 3D ghost fighters (collect union of enemies from first & last frame)
                let mut seen_ids = Vec::new();
                for actor in first.enemies.iter().chain(last.enemies.iter()) {
                    if seen_ids.contains(&actor.entity_bits) {
                        continue;
                    }
                    seen_ids.push(actor.entity_bits);
                    if let Some(e_spec) = registry
                        .get(&actor.plane_name)
                        .or_else(|| registry.specs.first())
                        .cloned()
                    {
                        let ghost_ent = spawn_aircraft_with_rank(
                            &mut commands,
                            &mut meshes,
                            &mut materials,
                            Aircraft::new(e_spec),
                            Transform::from_translation(actor.pos).with_rotation(actor.rot),
                            actor.rank,
                        );
                        commands
                            .entity(ghost_ent)
                            .insert((ReplayGhost, ReplayEnemyGhost(actor.entity_bits)));
                    }
                }

                // 3. Glowing 3D tactical trajectory breadcrumb ribbons (Cyan = Player, Red = Killer/Enemies!)
                let dot_mesh = meshes.add(Sphere::new(3.2));
                let p_trail_mat = materials.add(StandardMaterial {
                    base_color: Color::srgba(0.24, 0.88, 1.0, 0.72),
                    emissive: LinearRgba::rgb(0.4, 1.6, 2.2),
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    ..default()
                });
                let e_trail_mat = materials.add(StandardMaterial {
                    base_color: Color::srgba(1.0, 0.28, 0.24, 0.65),
                    emissive: LinearRgba::rgb(2.0, 0.35, 0.25),
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    ..default()
                });
                let killer_bits = replay.killer_entity.map(|e| e.to_bits());
                for (fi, frame) in replay.frames.iter().enumerate() {
                    if fi % 4 != 0 {
                        continue;
                    }
                    commands.spawn((
                        Mesh3d(dot_mesh.clone()),
                        MeshMaterial3d(p_trail_mat.clone()),
                        Transform::from_translation(frame.player_pos),
                        ReplayGhost,
                    ));
                    for e in &frame.enemies {
                        if killer_bits.is_none() || killer_bits == Some(e.entity_bits) {
                            commands.spawn((
                                Mesh3d(dot_mesh.clone()),
                                MeshMaterial3d(e_trail_mat.clone()),
                                Transform::from_translation(e.pos),
                                ReplayGhost,
                            ));
                        }
                    }
                }

                // 4. Pooled War Thunder crossed-quad textured HDR tracer bolts (40 reusable slots)
                let t_mesh = meshes.add(crate::combat::build_wt_tracer_mesh());
                let t_mat = materials.add(StandardMaterial {
                    base_color: Color::srgba(1.0, 0.45, 0.22, 0.96),
                    emissive: LinearRgba::rgb(8.0, 1.8, 0.45),
                    unlit: true,
                    double_sided: true,
                    cull_mode: None,
                    alpha_mode: AlphaMode::Add,
                    ..default()
                });
                for i in 0..40 {
                    commands.spawn((
                        Mesh3d(t_mesh.clone()),
                        MeshMaterial3d(t_mat.clone()),
                        Transform::from_scale(Vec3::new(0.42, 0.42, 11.0)),
                        bevy::light::NotShadowCaster,
                        Visibility::Hidden,
                        ReplayGhost,
                        ReplayTracerVisual(i),
                    ));
                }
            }

            // Advance replay time with dramatic 0.22x SLOW-MOTION around the lethal impact moment!
            let time_to_death = replay.t_end - replay.playback_t;
            let in_slow_mo = time_to_death <= 1.25 && time_to_death >= -0.45;
            replay.is_slow_mo = in_slow_mo;
            let rate = if in_slow_mo { 0.22 } else { 1.0 };
            replay.playback_t += rdt * rate;

            // Fire dramatic explosion / parachute VFX right at the moment of death!
            if !replay.death_vfx_fired && replay.playback_t >= replay.t_end - 0.08 {
                replay.death_vfx_fired = true;
                if let Some(ref mut v) = vfx {
                    let bailed = replay.frames.back().is_some_and(|f| f.player_bailed);
                    if bailed {
                        v.push_parachute(replay.death_pos, Vec3::ZERO);
                    }
                    v.push_explosion(replay.death_pos, 1.65);
                }
            }

            // Auto-loop from a brand-new random God's-Eye camera angle if user takes no action!
            if replay.playback_t > replay.t_end + 0.55 {
                replay.playback_t = replay.t_start;
                replay.death_vfx_fired = false;
                replay.loop_count += 1;
                replay.pick_new_random_angle();
            }

            // Interpolate ghost poses & tracers at `replay.playback_t`
            let sample_t = replay.playback_t.clamp(replay.t_start, replay.t_end);
            if let Some((fa, fb, alpha)) = replay.sample_frame(sample_t) {
                let p_pos = fa.player_pos.lerp(fb.player_pos, alpha);
                let p_rot = fa.player_rot.slerp(fb.player_rot, alpha);

                if let Ok(mut ptf) = p_ghost_q.single_mut() {
                    ptf.translation = p_pos;
                    ptf.rotation = p_rot;
                }

                let killer_bits = replay.killer_entity.map(|e| e.to_bits());
                let mut focus_enemy_pos = None;
                for (eg, mut etf) in &mut e_ghost_q {
                    if let Some(ea) = fa.enemies.iter().find(|e| e.entity_bits == eg.0) {
                        let eb = fb.enemies.iter().find(|e| e.entity_bits == eg.0).unwrap_or(ea);
                        let pos = ea.pos.lerp(eb.pos, alpha);
                        let rot = ea.rot.slerp(eb.rot, alpha);
                        etf.translation = pos;
                        etf.rotation = rot;
                        if killer_bits == Some(eg.0) || focus_enemy_pos.is_none() {
                            focus_enemy_pos = Some(pos);
                        }
                    }
                }

                // Update pooled tracers
                for (tv, mut ttf, mut vis) in &mut tracer_q {
                    if let Some(seg) = fa.tracers.get(tv.0) {
                        *vis = Visibility::Visible;
                        ttf.translation = seg.pos;
                        if seg.dir.length_squared() > 0.01 {
                            ttf.look_to(seg.dir, Vec3::Y);
                        }
                    } else {
                        *vis = Visibility::Hidden;
                    }
                }

                // Compute sweeping God's-Eye camera framing both player and killer!
                let anchor = if let Some(ep) = focus_enemy_pos {
                    p_pos.lerp(ep, 0.25)
                } else {
                    p_pos
                };
                // Gently sweep azimuth during playback + zoom slightly closer during slow-mo!
                let sweep = replay.angle_az_rad + replay.progress_frac() * 0.42;
                let dist = replay.angle_dist_m * if replay.is_slow_mo { 0.68 } else { 1.0 };
                let elev = replay.angle_elev_rad;
                let horiz = dist * elev.cos();
                let cam_offset = Vec3::new(
                    sweep.sin() * horiz,
                    dist * elev.sin(),
                    sweep.cos() * horiz,
                );
                replay.active_cam_pos = anchor + cam_offset;
                replay.active_cam_look = p_pos;
                replay.active_cam_fov = if replay.is_slow_mo {
                    34.0_f32.to_radians()
                } else {
                    44.0_f32.to_radians()
                };
            }
        }
    }
}
