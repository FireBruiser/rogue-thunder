//! Combat: projectile guns and hit detection.
//!
//! Guns fire ballistic tracers (gravity + drag) that are swept against aircraft
//! every frame. A hit is resolved to a section (wing / engine / tail / fuselage)
//! and damages that section's [`DamageModel`], which the flight model already
//! reads to degrade lift, thrust and control.
//!
//! Fire with the left mouse button or the `fire` key (default `Space`).

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use openthunder::keybinds::FIRE;
use openthunder::protocol::ClientMessage;

use crate::aircraft::{Aircraft, PlayerControlled};
use crate::damage::{AircraftPart, DamageModel};
use crate::flight::Bindings;
use crate::menu::GameMenu;
use crate::net::{NetClient, RemotePlayer};
use crate::p0_probe::AiControlled;
use crate::wt_vfx::WtVfxLibrary;

/// Gravity applied to projectiles, m/s^2.
pub(crate) const GRAVITY: f32 = 9.81;
/// Projectile drag (per metre); slows rounds a little over distance.
pub(crate) const DRAG: f32 = 0.00018;
/// Projectile lifetime, seconds.
pub(crate) const MAX_LIFE: f32 = 6.0;
/// Aircraft hit box half-extents (m) in the aircraft's local frame.
pub(crate) const HIT_HALF_EXTENTS: Vec3 = Vec3::new(6.4, 0.9, 4.2);
/// Wing-mounted gun harmonization / convergence distance (m, War Thunder default 400 m).
pub(crate) const GUN_CONVERGENCE_M: f32 = 400.0;

/// A flying round.
#[derive(Component)]
pub struct Projectile {
    pub velocity: Vec3,
    pub damage: f32,
    pub caliber_mm: f32,
    /// Shooter, so you cannot shoot yourself.
    pub owner: Entity,
    pub life: f32,
    /// Ensures each enemy near-miss round only triggers a supersonic flyby crack once.
    pub whizzed: bool,
    /// Accumulator for emitting wispy cannon smoke puffs behind 20mm+ HEI rounds.
    pub smoke_acc: f32,
}

/// Builds a War Thunder-style 3-plane crossed tapered tracer streak mesh along `-Z`
/// (head at `z = -0.5`, tapered incandescent tail to `z = +0.5`, UV-mapped for WT `tracer_tail`).
pub fn build_wt_tracer_mesh() -> Mesh {
    let mut positions = Vec::with_capacity(12);
    let mut normals = Vec::with_capacity(12);
    let mut uvs = Vec::with_capacity(12);
    let mut indices = Vec::with_capacity(18);

    // 3 intersecting planes at 0°, 60°, 120° around Z so the bolt looks volumetric from EVERY camera angle!
    for k in 0..3 {
        let ang = (k as f32) * std::f32::consts::FRAC_PI_3;
        let (s, c) = ang.sin_cos();
        let hw_head = 0.50;
        let hw_tail = 0.16;
        let nx = -s;
        let ny = c;
        let base = positions.len() as u32;
        positions.push([-c * hw_head, -s * hw_head, -0.5]);
        positions.push([c * hw_head, s * hw_head, -0.5]);
        positions.push([c * hw_tail, s * hw_tail, 0.5]);
        positions.push([-c * hw_tail, -s * hw_tail, 0.5]);
        for _ in 0..4 {
            normals.push([nx, ny, 0.0]);
        }
        uvs.push([0.0, 0.0]);
        uvs.push([1.0, 0.0]);
        uvs.push([1.0, 1.0]);
        uvs.push([0.0, 1.0]);
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

/// Shared tracer mesh/materials (created once, not per shot).
#[derive(Resource)]
pub(crate) struct CombatAssets {
    pub(crate) mesh: Handle<Mesh>,
    pub(crate) player_material: Handle<StandardMaterial>,
    pub(crate) player_cannon_material: Handle<StandardMaterial>,
    enemy_material: Handle<StandardMaterial>,
}

/// Tiny deterministic RNG for weapon spread.
#[derive(Resource)]
struct CombatRng(u64);

impl CombatRng {
    /// A value in `[-0.5, 0.5)`.
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        ((x >> 40) as f32) / ((1u64 << 24) as f32) - 0.5
    }
}

/// Transient "you were hit" / "you hit an enemy" flashes + struck section + kill/bailout cause.
#[derive(Resource, Default)]
pub struct CombatFeedback {
    /// One notification per downed aircraft, independent of later bullet impacts.
    confirmed: std::collections::HashSet<Entity>,
    pub kill_notice: KillNotice,
    pub player_hit: f32,
    pub enemy_hit: f32,
    pub last_hit_part: Option<AircraftPart>,
    pub last_hit_was_player: bool,
    pub last_hit_critical: bool,
    pub last_hit_kill: bool,
    pub last_kill_reason: crate::damage::BailoutReason,
    /// Brief dedicated toast when any enemy bails out with a parachute!
    pub bailout_toast_timer: f32,
    pub bailout_reason: crate::damage::BailoutReason,
    /// Last enemy entity that landed a hit on the player (used by Death Replay Killer Cam!).
    pub last_player_attacker: Option<Entity>,
}

#[derive(Default)]
pub struct KillNotice {
    pub remaining: f32,
    /// Leave a clean combat frame between hiding the notification and the debrief.
    pub just_expired: bool,
    pub reason: crate::damage::BailoutReason,
    pub bvvd: bool,
}

impl KillNotice {
    pub fn shows_bvvd(&self) -> bool {
        self.bvvd && self.remaining > 0.
    }
}

pub const BVVD_SECS: f32 = 3.0;
const KILL_SECS: f32 = 1.45;
pub const BAILOUT_SECS: f32 = 2.6;

impl CombatFeedback {
    pub fn confirm_kill(
        &mut self,
        enemy: Entity,
        damage: &DamageModel,
        pilot: Option<crate::rewards::Perk>,
        aircraft: &str,
    ) {
        if !self.confirmed.insert(enemy) {
            return;
        }
        let bvvd = pilot == Some(crate::rewards::Perk::Bvvd)
            && crate::roguelike::plane_nation(aircraft) == "USSR";
        let duration = if bvvd {
            BVVD_SECS
        } else if damage.bailed_out {
            BAILOUT_SECS
        } else {
            KILL_SECS
        };
        self.kill_notice = KillNotice {
            remaining: duration.max(self.kill_notice.remaining),
            just_expired: false,
            reason: damage.bailout_reason,
            bvvd,
        };
    }
}

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15)
            | 1;
        app.insert_resource(CombatRng(seed))
            .init_resource::<CombatFeedback>()
            .add_systems(Startup, setup_combat_assets)
            .add_systems(
                Update,
                (fire_guns, update_projectiles, decay_feedback).chain().after(crate::rewards::fly),
            );
    }
}

fn setup_combat_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(CombatAssets {
        // War Thunder 3-plane crossed tapered tracer bolt (upgraded with WT `tracer_tail` once loaded).
        mesh: meshes.add(build_wt_tracer_mesh()),
        player_material: materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.94, 0.60, 0.92),
            emissive: LinearRgba::rgb(7.0, 5.0, 1.4),
            unlit: true,
            double_sided: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Add,
            ..default()
        }),
        player_cannon_material: materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.80, 0.34, 0.95),
            emissive: LinearRgba::rgb(9.2, 4.5, 0.95),
            unlit: true,
            double_sided: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Add,
            ..default()
        }),
        enemy_material: materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.44, 0.24, 0.92),
            emissive: LinearRgba::rgb(8.0, 1.8, 0.45),
            unlit: true,
            double_sided: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Add,
            ..default()
        }),
    });
}

/// Same heat and jam hysteresis for both sides in combat and the campaign sim.
pub(crate) fn step_gun_heat(aircraft: &mut Aircraft, want_fire: bool, dt: f32) {
    if aircraft.kit.cryo {
        aircraft.gun_heat = 0.0;
        aircraft.gun_overheated = false;
        return;
    }
    let has_ammo = aircraft.ammo.iter().any(|&a| a > 0);
    let cooling = aircraft.gun_cooling_mult.max(0.5);
    if want_fire && !aircraft.gun_overheated && has_ammo {
        aircraft.gun_heat = (aircraft.gun_heat + (0.18 / cooling) * dt).min(1.0);
        if aircraft.gun_heat >= 1.0 {
            aircraft.gun_overheated = true;
        }
    } else {
        aircraft.gun_heat = (aircraft.gun_heat - (0.24 * cooling) * dt).max(0.0);
        if aircraft.gun_overheated && aircraft.gun_heat <= 0.42 {
            aircraft.gun_overheated = false;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fire_guns(
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    bindings: Res<Bindings>,
    menu: Res<GameMenu>,
    assist: Option<Res<crate::pilot_assist::PilotAssistState>>,
    assets: Res<CombatAssets>,
    wt_vfx: Option<Res<WtVfxLibrary>>,
    mut vfx: Option<ResMut<crate::vfx::VfxQueue>>,
    mut audio: Option<ResMut<crate::audio::AudioEventQueue>>,
    cam_q: Query<&Transform, With<crate::camera::ChaseCamera>>,
    mut rng: ResMut<CombatRng>,
    mut commands: Commands,
    mut query: Query<
        (Entity, &Transform, &mut Aircraft, Option<&PlayerControlled>),
        Or<(With<PlayerControlled>, With<AiControlled>)>,
    >,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 || run.as_ref().is_some_and(|r| r.pending_victory.is_some()) {
        return;
    }
    let cam_tf = cam_q.single().ok();
    let autopilot = assist.as_deref().is_some_and(|a| a.is_autopilot());
    for (entity, transform, mut aircraft, player) in &mut query {
        if player.is_none() && run.as_ref().is_some_and(|r| r.time_stopped()) { continue; }
        // Cool down every gun.
        for timer in &mut aircraft.fire_timer {
            *timer = (*timer - dt).max(0.0);
        }

        let want_fire = if player.is_some() {
            if autopilot {
                !menu.open && aircraft.trigger
            } else {
                !menu.open
                    && (mouse.pressed(MouseButton::Left)
                        || (bindings.pressed(&keys, &mouse, FIRE)
                            && !(aircraft.kit.space() && bindings.name(FIRE) == "Space")))
            }
        } else {
            aircraft.trigger
        };

        let was_overheated = aircraft.gun_overheated;
        step_gun_heat(&mut aircraft, want_fire, dt);
        if player.is_some() && !was_overheated && aircraft.gun_overheated {
            if let Some(ref mut a) = audio {
                a.push_overheat();
            }
        }

        let firing = want_fire && !aircraft.gun_overheated;
        if !firing {
            continue;
        }

        // Empty ammo dry click when trigger held with 0 rounds left
        let total_ammo: u32 = aircraft.ammo.iter().copied().sum();
        if player.is_some() && firing && total_ammo == 0 && aircraft.fire_timer.iter().all(|&t| t <= 0.0) {
            if let Some(ref mut a) = audio {
                a.push_out_of_ammo();
            }
            for timer in &mut aircraft.fire_timer {
                *timer = 0.85;
            }
            continue;
        }

        // Clone the gun list so we can mutate the aircraft's ammo/timers below.
        let guns = aircraft.spec.guns.clone();
        let rotation = transform.rotation;
        let forward = rotation * Vec3::NEG_Z;
        let right = rotation * Vec3::X;
        let up = rotation * Vec3::Y;
        let base_velocity = aircraft.velocity;
        let wt = wt_vfx.as_deref().filter(|w| w.ready);

        for (index, gun) in guns.iter().enumerate() {
            if aircraft.fire_timer[index] > 0.0 || aircraft.ammo[index] == 0 {
                continue;
            }
            let mut fired_count = 0usize;
            let mut muzzle_x_sum = 0.0_f32;
            // Caliber-scaled War Thunder tracer geometry (sleek 7.7mm -> blazing 20/30/37mm shells!)
            let (bolt_w, bolt_len) = if gun.caliber_mm >= 28.0 {
                (0.68, 12.5)
            } else if gun.caliber_mm >= 18.0 {
                (0.48, 10.2)
            } else if gun.caliber_mm >= 11.0 {
                (0.32, 8.2)
            } else {
                (0.22, 6.4)
            };
            for muzzle in &gun.muzzles {
                if aircraft.ammo[index] == 0 {
                    break;
                }
                if aircraft.kit.pilot != Some(crate::rewards::Perk::Engineer) {
                    aircraft.ammo[index] -= 1;
                }
                fired_count += 1;
                muzzle_x_sum += muzzle.x;

                let origin = transform.translation + rotation * *muzzle;
                let convergence_point = transform.translation + forward * GUN_CONVERGENCE_M;
                let base_dir = (convergence_point - origin).normalize_or_zero();
                let jitter = right * rng.next() * gun.spread + up * rng.next() * gun.spread;
                let direction = (base_dir + jitter).normalize_or_zero();
                let velocity = base_velocity + direction * gun.muzzle_velocity;

                let tracer_mat = if player.is_some() {
                    if gun.caliber_mm >= 18.0 {
                        wt.and_then(|w| w.player_cannon_tracer_mat.clone())
                            .unwrap_or_else(|| assets.player_cannon_material.clone())
                    } else {
                        wt.and_then(|w| w.player_tracer_mat.clone())
                            .unwrap_or_else(|| assets.player_material.clone())
                    }
                } else {
                    wt.and_then(|w| w.enemy_tracer_mat.clone())
                        .unwrap_or_else(|| assets.enemy_material.clone())
                };
                let mut shot = commands.spawn((
                    Mesh3d(assets.mesh.clone()),
                    MeshMaterial3d(tracer_mat),
                    Transform::from_translation(origin)
                        .looking_to(direction, up)
                        .with_scale(Vec3::new(bolt_w, bolt_w, bolt_len)),
                    NotShadowCaster,
                    Projectile {
                        velocity,
                        damage: gun.damage,
                        caliber_mm: gun.caliber_mm,
                        owner: entity,
                        life: MAX_LIFE,
                        whizzed: false,
                        smoke_acc: 0.0,
                    },
                ));
                if gun.name == crate::rewards::MAGIC_GUN && let Some(target) = aircraft.kit.target {
                    shot.insert(crate::rewards::Track { target, missile: false });
                }
                if player.is_some() && aircraft.kit.proximity {
                    shot.insert(crate::rewards::ProximityFuse {
                        radius: 14.0,
                        damage_scale: 0.65,
                        blast_scale: 0.85,
                    });
                }
                if let Some(ref mut vfx_q) = vfx {
                    vfx_q.push_muzzle_flash(origin, direction, base_velocity, gun.caliber_mm);
                }
            }
            if fired_count > 0 {
                let gun_bank = crate::wt_audio::WtGunBank::for_gun(&gun.name, gun.caliber_mm);
                if let Some(ref mut a) = audio {
                    if player.is_some() {
                        let avg_x = muzzle_x_sum / (fired_count as f32);
                        let pan = (avg_x / 4.5).clamp(-0.30, 0.30);
                        let bank_boost = (0.58 + (fired_count as f32).sqrt() * 0.14).min(0.88);
                        a.push_gunshot(gun.caliber_mm, gun_bank, pan, bank_boost, true);
                    } else if let Some(ctf) = cam_tf {
                        let (pan, dist_g) = crate::audio::spatial_pan_and_gain(
                            ctf,
                            transform.translation,
                            210.0,
                            1350.0,
                        );
                        a.push_gunshot(gun.caliber_mm, gun_bank, pan, dist_g * 0.65, false);
                    }
                }
            }
            aircraft.fire_timer[index] = 1.0 / gun.rounds_per_second.max(0.01);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_projectiles(
    mut run: Option<ResMut<crate::roguelike::RoguelikeRun>>,
    time: Res<Time>,
    mut commands: Commands,
    client: Res<NetClient>,
    mut feedback: ResMut<CombatFeedback>,
    mut vfx: Option<ResMut<crate::vfx::VfxQueue>>,
    mut audio: Option<ResMut<crate::audio::AudioEventQueue>>,
    cam_q: Query<&Transform, (With<crate::camera::ChaseCamera>, Without<Projectile>)>,
    mut projectiles: Query<
        (
            Entity,
            &mut Transform,
            &mut Projectile,
            Option<&crate::rewards::Track>,
            Option<&crate::rewards::ProximityFuse>,
        ),
        Without<DamageModel>,
    >,
    mut targets: Query<
        (
            Entity,
            &Transform,
            &mut DamageModel,
            Option<&mut Aircraft>,
            Option<&PlayerControlled>,
            Option<&RemotePlayer>,
            Option<&crate::targets::TestTarget>,
            Option<&crate::targets::HitBox>,
        ),
        Without<Projectile>,
    >,
) {
    let dt = time.delta_secs();
    let cam_tf = cam_q.single().ok();
    let player_ent_pos: Option<(Entity, Vec3)> = targets
        .iter()
        .find(|(_, _, _, _, p, _, _, _)| p.is_some())
        .map(|(e, tf, _, _, _, _, _, _)| (e, tf.translation));

    let won = run.as_deref().is_some_and(|r| r.pending_victory.is_some());
    let stopped = run.as_deref().is_some_and(|r| r.time_stopped());
    for (entity, mut transform, mut projectile, track, prox) in &mut projectiles {
        if stopped && !player_ent_pos.is_some_and(|(e,_)| e == projectile.owner) { continue; }
        let p0 = transform.translation;

        // Ballistics: gravity + quadratic drag.
        let mut velocity = projectile.velocity;
        velocity += Vec3::NEG_Y * GRAVITY * dt;
        velocity *= 1.0 - DRAG * velocity.length() * dt;
        if let Some(track) = track
            && let Ok((_, target, health, ..)) = targets.get(track.target)
            && !health.is_out_of_action() {
            let speed = if track.missile { 810. } else { projectile.velocity.length() };
            velocity = (target.translation - p0).normalize_or_zero() * speed;
        }
        projectile.velocity = velocity;
        let p1 = p0 + velocity * dt;
        transform.translation = p1;
        if velocity.length_squared() > 1.0 {
            transform.rotation = Transform::from_translation(p1)
                .looking_to(velocity, Vec3::Y)
                .rotation;
        }

        // Heavy 20mm/30mm/37mm autocannon rounds trail wispy War Thunder cordite smoke!
        if projectile.caliber_mm >= 19.0 {
            projectile.smoke_acc += dt;
            if projectile.smoke_acc >= 0.045 {
                projectile.smoke_acc = 0.0;
                if let Some(ref mut vfx_q) = vfx {
                    vfx_q.push_cannon_trail(p1, projectile.caliber_mm);
                }
            }
        }

        projectile.life -= dt;
        let life = projectile.life;
        let damage_amount = projectile.damage;
        let owner = projectile.owner;
        if life <= 0.0 || p1.y < 0.0 {
            if p1.y < 0.0 && life > 0.0 {
                if let Some(ref mut vfx_q) = vfx {
                    let splash_pos = Vec3::new(p1.x, 0.2, p1.z);
                    vfx_q.push_water_splash(splash_pos, (0.6 + damage_amount * 0.05).clamp(0.6, 1.8));
                }
            }
            commands.entity(entity).despawn();
            continue;
        }

        // Supersonic bullet near-miss whip-crack when an enemy round zips past the player!
        if !projectile.whizzed {
            if let (Some((p_ent, p_pos)), Some(ctf)) = (player_ent_pos, cam_tf) {
                if owner != p_ent {
                    let dist_sq = p1.distance_squared(p_pos);
                    if dist_sq < 22.0 * 22.0 && dist_sq > 5.0 * 5.0 {
                        projectile.whizzed = true;
                        let (pan, _) = crate::audio::spatial_pan_and_gain(ctf, p1, 18.0, 40.0);
                        let gain = (1.0 - dist_sq.sqrt() / 22.0).clamp(0.15, 0.85);
                        if let Some(ref mut a) = audio {
                            a.push_flyby_crack(pan, gain);
                        }
                    }
                }
            }
        }

        // Let tracers finish their flight without changing the result or the final notice.
        if won { continue; }
        // Swept hit test against every aircraft and target (skip the shooter).
        let mut hit_resolved = false;
        for (target, target_transform, mut damage, mut target_ac, player, remote, test_target, hit_box) in
            &mut targets
        {
            if target == owner {
                continue;
            }
            let half = hit_box.map_or(HIT_HALF_EXTENTS, |hit_box| hit_box.0);
            let Some(t) = segment_hits_box(target_transform, p0, p1, half) else {
                continue;
            };
            if damage.invulnerable {
                commands.entity(entity).despawn();
                hit_resolved = true;
                break;
            }
            // Red Comet Newtype intuition: 35% chance to evade incoming enemy projectiles!
            if player.is_some()
                && target_ac
                    .as_deref_mut()
                    .is_some_and(|ac| ac.kit.roll_newtype_dodge())
            {
                let point = p0.lerp(p1, t);
                let pvel = target_ac.as_deref().map_or(Vec3::ZERO, |a| a.velocity);
                if let Some(ref mut vfx_q) = vfx {
                    vfx_q.push_newtype_flash(point, pvel);
                }
                if let Some(ref mut r) = run {
                    r.set_combat_toast(
                        "⚡ 红色有角：直觉闪避敌弹！",
                        "RED COMET — NEWTYPE DODGE!",
                        1.4,
                    );
                }
                commands.entity(entity).despawn();
                hit_resolved = true;
                break;
            }
            let was_destroyed = damage.is_out_of_action();
            let point = p0.lerp(p1, t);
            let hit_section = if test_target.is_some() || track.is_some_and(|t| t.missile) {
                // Ground targets have a single structure pool.
                damage.apply_damage(AircraftPart::Fuselage, damage_amount);
                AircraftPart::Fuselage
            } else {
                let section = classify_hit(target_transform, point);
                // Tell the server about hits on other players so everyone agrees
                // (the server relays it to the others; we apply it locally now).
                if let Some(remote) = remote {
                    if let Some(outgoing) = &client.outgoing {
                        let _ = outgoing.send(ClientMessage::Hit {
                            target: remote.id,
                            section: section.index() as u8,
                            damage: damage_amount,
                        });
                    }
                }
                damage.apply_damage(section, damage_amount);
                section
            };
            let now_destroyed = damage.is_out_of_action();
            let is_kill = !was_destroyed && now_destroyed;
            let is_crit = is_kill
                || damage.is_destroyed(hit_section)
                || hit_section == AircraftPart::Pilot
                || (matches!(hit_section, AircraftPart::Engine) && damage.integrity(hit_section) < 0.55);

            if let Some(ref mut vfx_q) = vfx {
                if is_kill && !damage.is_pilot_dead() {
                    vfx_q.push_explosion(target_transform.translation, 1.35);
                } else {
                    vfx_q.push_hit(point, is_crit);
                }
            }

            feedback.last_hit_part = Some(hit_section);
            feedback.last_hit_critical = is_crit;
            feedback.last_hit_kill = is_kill;
            if is_kill {
                feedback.last_kill_reason = damage.bailout_reason;
            }
            if player.is_some() {
                feedback.player_hit = 0.7;
                feedback.last_hit_was_player = true;
                feedback.last_player_attacker = Some(owner);
                if let Some(ref mut a) = audio {
                    a.push_player_hit(
                        damage_amount >= 8.0 || is_crit,
                        hit_section == AircraftPart::Pilot,
                    );
                }
            } else {
                feedback.enemy_hit = if is_kill { KILL_SECS } else { 0.55 };
                feedback.last_hit_was_player = false;
                if let Some(ref mut a) = audio {
                    a.push_hit_confirm(is_crit, is_kill);
                }
            }
            commands.entity(entity).despawn();
            hit_resolved = true;
            break;
        }

        // Proximity-fuse airburst for VT cannon rounds & Hydra HE rockets when passing close!
        if !hit_resolved
            && let Some(fuse) = prox
        {
            let seg = p1 - p0;
            let seg_len_sq = seg.length_squared().max(1e-6);
            let r_sq = fuse.radius * fuse.radius;
            for (target, target_transform, mut damage, _, player, _, _, _) in &mut targets {
                if target == owner || player.is_some() || damage.is_out_of_action() || damage.invulnerable {
                    continue;
                }
                let s = ((target_transform.translation - p0).dot(seg) / seg_len_sq).clamp(0.0, 1.0);
                let closest = p0 + seg * s;
                let dist_sq = closest.distance_squared(target_transform.translation);
                if dist_sq <= r_sq && (s < 0.999 || dist_sq <= (fuse.radius * 0.55).powi(2)) {
                    let was_destroyed = damage.is_out_of_action();
                    let section = classify_hit(target_transform, closest);
                    let blast_dmg = damage_amount * fuse.damage_scale;
                    damage.apply_damage(section, blast_dmg);
                    let now_destroyed = damage.is_out_of_action();
                    let is_kill = !was_destroyed && now_destroyed;
                    let is_crit = is_kill || damage.is_destroyed(section);
                    if let Some(ref mut vfx_q) = vfx {
                        if is_kill {
                            vfx_q.push_explosion(target_transform.translation, 1.35);
                        } else {
                            vfx_q.push_flak_burst(closest, fuse.blast_scale);
                        }
                    }
                    feedback.last_hit_part = Some(section);
                    feedback.last_hit_critical = is_crit;
                    feedback.last_hit_kill = is_kill;
                    feedback.enemy_hit = if is_kill { KILL_SECS } else { 0.55 };
                    feedback.last_hit_was_player = false;
                    if let Some(ref mut a) = audio {
                        a.push_hit_confirm(is_crit, is_kill);
                    }
                    commands.entity(entity).despawn();
                    break;
                }
            }
        }
    }
}

pub(crate) fn decay_feedback(time: Res<Time>, mut feedback: ResMut<CombatFeedback>) {
    let dt = time.delta_secs();
    let notice = &mut feedback.kill_notice;
    notice.just_expired = notice.remaining > 0. && notice.remaining <= dt;
    notice.remaining = (notice.remaining - dt).max(0.);
    feedback.player_hit = (feedback.player_hit - dt).max(0.0);
    feedback.enemy_hit = (feedback.enemy_hit - dt).max(0.0);
    feedback.bailout_toast_timer = (feedback.bailout_toast_timer - dt).max(0.0);
}

/// Sweeps the segment `p0 -> p1` against the target's oriented box. Returns the
/// entry parameter `t` in `[0, 1]`, if it hits.
pub(crate) fn segment_hits_box(target: &Transform, p0: Vec3, p1: Vec3, half: Vec3) -> Option<f32> {
    let inverse = target.rotation.inverse();
    let a = inverse * (p0 - target.translation);
    let b = inverse * (p1 - target.translation);
    let d = b - a;

    let mut t_min = 0.0f32;
    let mut t_max = 1.0f32;
    for axis in 0..3 {
        let origin = a[axis];
        let delta = d[axis];
        if delta.abs() < 1e-6 {
            if origin < -half[axis] || origin > half[axis] {
                return None;
            }
        } else {
            let inverse_delta = 1.0 / delta;
            let mut t1 = (-half[axis] - origin) * inverse_delta;
            let mut t2 = (half[axis] - origin) * inverse_delta;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_min = t_min.max(t1);
            t_max = t_max.min(t2);
            if t_min > t_max {
                return None;
            }
        }
    }
    Some(t_min)
}

/// Which section a hit at `point` (world space) struck (including raised Cockpit/Pilot zone!).
pub(crate) fn classify_hit(target: &Transform, point: Vec3) -> AircraftPart {
    let local = target.rotation.inverse() * (point - target.translation);
    if local.z > 2.8 {
        AircraftPart::Tail
    } else if local.z < -3.0 {
        AircraftPart::Engine
    } else if local.x < -1.6 {
        AircraftPart::LeftWing
    } else if local.x > 1.6 {
        AircraftPart::RightWing
    } else if local.y >= 0.02 && local.z >= -2.20 && local.z <= 1.15 && local.x.abs() <= 1.25 {
        AircraftPart::Pilot
    } else {
        AircraftPart::Fuselage
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_hits_a_box_ahead() {
        let target = Transform::from_translation(Vec3::new(0.0, 0.0, -100.0));
        let hit = segment_hits_box(
            &target,
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, -200.0),
            HIT_HALF_EXTENTS,
        );
        assert!(hit.is_some(), "should hit the box");
    }

    #[test]
    fn segment_misses_a_box_to_the_side() {
        let target = Transform::from_translation(Vec3::new(100.0, 0.0, -100.0));
        let hit = segment_hits_box(
            &target,
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, -200.0),
            HIT_HALF_EXTENTS,
        );
        assert!(hit.is_none(), "should miss the box");
    }

    #[test]
    fn hit_sections_are_classified() {
        let target = Transform::IDENTITY;
        assert_eq!(
            classify_hit(&target, Vec3::new(0.0, 0.0, 3.5)),
            AircraftPart::Tail
        );
        assert_eq!(
            classify_hit(&target, Vec3::new(0.0, 0.0, -3.6)),
            AircraftPart::Engine
        );
        assert_eq!(
            classify_hit(&target, Vec3::new(-3.0, 0.0, 0.0)),
            AircraftPart::LeftWing
        );
        assert_eq!(
            classify_hit(&target, Vec3::new(3.0, 0.0, 0.0)),
            AircraftPart::RightWing
        );
        assert_eq!(
            classify_hit(&target, Vec3::new(0.0, 0.0, 0.0)),
            AircraftPart::Fuselage
        );
        assert_eq!(
            classify_hit(&target, Vec3::new(0.0, 0.45, -0.30)),
            AircraftPart::Pilot
        );
    }

    #[test]
    fn rng_stays_in_range_and_varies() {
        let mut rng = CombatRng(12345);
        let mut saw_negative = false;
        let mut saw_positive = false;
        for _ in 0..1000 {
            let value = rng.next();
            assert!((-0.5..0.5).contains(&value), "out of range: {value}");
            saw_negative |= value < 0.0;
            saw_positive |= value > 0.0;
        }
        assert!(saw_negative && saw_positive);
    }

    /// A projectile aimed at a test target should damage it through the target's
    /// own (small) hit box, not the aircraft-sized default.
    #[test]
    fn projectiles_damage_test_targets() {
        use crate::net::NetClient;
        use crate::targets::{HitBox, TestTarget};

        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<CombatFeedback>()
            .insert_resource(NetClient::default())
            .add_systems(Update, update_projectiles);

        let target = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, 50.0, -100.0)),
                DamageModel::new(10.0),
                TestTarget {
                    kind: crate::targets::TargetKind::Tank,
                    alive: true,
                    respawn_in: 0.0,
                },
                HitBox(Vec3::new(1.0, 1.0, 1.0)),
            ))
            .id();
        let shooter = app.world_mut().spawn(()).id();
        app.world_mut().spawn((
            Transform::from_translation(Vec3::new(0.0, 50.0, -95.0)),
            Projectile {
                velocity: Vec3::new(0.0, 0.0, -800.0),
                damage: 5.0,
                caliber_mm: 20.0,
                owner: shooter,
                life: 1.0,
                whizzed: false,
                smoke_acc: 0.0,
            },
        ));

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.05));
        app.update();

        let damage = app.world().get::<DamageModel>(target).unwrap();
        assert!(
            damage.integrity(AircraftPart::Fuselage) < 1.0,
            "the target should take damage"
        );
    }
}
