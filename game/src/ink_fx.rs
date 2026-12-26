//! World-space combat art. The queue supplies flashes and bursts, while bullets
//! and damage trails are sampled from the live simulation. No damage or trajectory
//! is computed here.
use super::{TrailTimer, VfxBurst, VfxQueue};
use crate::{
    aircraft::{Aircraft, PlayerControlled},
    camera::ChaseCamera,
    combat::{MAX_LIFE, Projectile},
    damage::{AircraftPart, DamageModel},
    lithograph::PrintSettings,
    wt_weather::WtWeatherState,
};
use bevy::prelude::*;
use std::collections::HashMap;

#[path = "ink_fx_render.rs"]
mod render;

// Origin + sprite number, longitudinal axis + width, opacity/roll/depth bias/hue.
type Stamp = [[f32; 4]; 3];
const MAX_PARTICLES: usize = 2500;

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u8)]
enum Art {
    Soot,
    Smoke,
    Steam,
    Blast,
    Flame,
    Cinder,
    Flash,
    Jet,
    Impact,
    Tracer,
    Spark,
}

#[derive(Clone, Copy)]
struct Fleck {
    art: Art,
    pos: Vec3,
    velocity: Vec3,
    age: f32,
    life: f32,
    size: Vec2,
    opacity: f32,
    roll: f32,
    spin: f32,
    fade_in: f32,
}

impl Fleck {
    fn new(art: Art, pos: Vec3, velocity: Vec3, life: f32, start: f32, end: f32) -> Self {
        Self {
            art,
            pos,
            velocity,
            age: 0.,
            life,
            size: Vec2::new(start, end),
            opacity: 1.,
            roll: 0.,
            spin: 0.,
            fade_in: 0.,
        }
    }

    fn stamp(&self) -> Stamp {
        let t = (self.age / self.life).clamp(0., 1.);
        let size = self.size.x + (self.size.y - self.size.x) * (t * (2. - t));
        let mut axis = Vec3::ZERO;
        let mut width = size;
        let mut bias = size * 0.22;
        let mut fade = 1. - t * t;
        match self.art {
            Art::Spark => {
                axis = -self.velocity * (size * 0.05);
                width = size * 0.13;
            }
            Art::Blast => {
                bias = size * 0.52;
                fade = (1. - t * t).powi(2);
            }
            Art::Impact | Art::Flash => bias = size * 0.45,
            Art::Soot | Art::Smoke | Art::Steam | Art::Cinder => {
                fade = (1. - t.powi(3)).powi(2);
            }
            _ => {}
        }
        [
            self.pos.extend(self.art as u8 as f32).to_array(),
            axis.extend(width).to_array(),
            [
                self.opacity
                    * fade
                    * if self.fade_in > 0. {
                        (self.age / self.fade_in).min(1.)
                    } else {
                        1.
                    },
                self.roll + self.spin * self.age,
                bias,
                0.,
            ],
        ]
    }
}

#[derive(Clone, Copy)]
struct Muzzle {
    base: Vec3,
    direction: Vec3,
    velocity: Vec3,
    size: f32,
    age: f32,
    roll: f32,
}

#[derive(Default)]
struct Wake {
    last: Vec3,
    kind: Option<Leak>,
    distance: f32,
    index: u32,
}

#[derive(Resource, Default)]
pub(super) struct Ink {
    pub(super) enabled: bool,
    batch: Vec<Stamp>,
    particles: Vec<Fleck>,
    muzzles: Vec<Muzzle>,
    wakes: HashMap<Entity, Wake>,
    rng: TrailTimer,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Ink>();
    render::install(app);
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Leak {
    Coolant,
    Oil,
    Fire,
}

fn leak(damage: &DamageModel, span: f32) -> Option<(Leak, Vec3)> {
    let engine = damage.integrity(AircraftPart::Engine);
    let hull = damage.overall_integrity();
    let left = damage.integrity(AircraftPart::LeftWing);
    let right = damage.integrity(AircraftPart::RightWing);
    let wing = left.min(right);
    let leak = if damage.on_fire || engine < 0.35 || hull < 0.42 {
        Leak::Fire
    } else if engine < 0.62 || hull < 0.60 || wing < 0.25 {
        Leak::Oil
    } else if engine < 0.85 || hull < 0.80 || wing < 0.55 {
        Leak::Coolant
    } else {
        return None;
    };
    let offset = if wing < 0.55 && wing < engine && !damage.on_fire {
        Vec3::new(if left < right { -0.29 } else { 0.29 } * span, 0.1, 0.15)
    } else {
        Vec3::new(0.54, 0.26, -1.8)
    };
    Some((leak, offset))
}

impl Ink {
    fn age(&mut self, dt: f32) {
        self.muzzles.retain_mut(|m| {
            m.age += dt;
            m.age < 0.046
        });
        self.particles.retain_mut(|p| {
            p.age += dt;
            if p.age >= p.life {
                return false;
            }
            let drag = match p.art {
                Art::Spark => {
                    p.velocity.y -= 16. * dt;
                    1.8
                }
                Art::Steam | Art::Smoke | Art::Soot => 0.55,
                _ => 1.5,
            };
            p.velocity *= (-drag * dt).exp();
            p.pos += p.velocity * dt;
            true
        });
    }

    fn add(&mut self, mut particle: Fleck) {
        if self.particles.len() >= MAX_PARTICLES {
            return;
        }
        particle.roll = self.rng.rand_signed() * std::f32::consts::PI;
        particle.spin = self.rng.rand_signed() * 0.82;
        if matches!(particle.art, Art::Soot | Art::Smoke | Art::Steam) {
            // Keep the painted sunlit rims on top as the smoke curls.
            particle.roll *= 0.22;
            particle.spin *= 0.36;
        }
        self.particles.push(particle);
    }

    fn radial(&mut self) -> Vec3 {
        Vec3::new(
            self.rng.rand_signed(),
            self.rng.rand_signed(),
            self.rng.rand_signed(),
        )
        .normalize_or(Vec3::Y)
    }

    fn sparks(&mut self, pos: Vec3, speed: f32, count: usize, scale: f32) {
        for _ in 0..count {
            let velocity = self.radial() * speed * (0.85 + self.rng.rand_signed() * 0.48);
            let life = 0.13 + speed * 0.0033 + self.rng.rand_signed() * 0.10;
            let width = scale * (1. + self.rng.rand_signed() * 0.53);
            self.add(Fleck::new(
                Art::Spark,
                pos,
                velocity,
                life,
                width,
                width * 0.30,
            ));
        }
    }

    fn burst(&mut self, event: &VfxBurst) {
        match *event {
            VfxBurst::MuzzleFlash {
                pos,
                dir,
                vel,
                caliber_mm,
            } => {
                let size = (0.49 + 0.028 * caliber_mm).min(1.62);
                self.muzzles.push(Muzzle {
                    base: pos,
                    direction: dir.normalize_or(Vec3::NEG_Z),
                    velocity: vel,
                    size,
                    age: 0.,
                    roll: self.rng.rand_signed() * 1.7,
                });
                // A few short chips travel with the muzzle blast.
                if caliber_mm >= 11. {
                    for _ in 0..3 {
                        let jitter = self.radial();
                        self.add(Fleck::new(
                            Art::Spark,
                            pos + dir * size * 1.25,
                            vel + dir * 46. + jitter * 17.,
                            0.065,
                            0.08,
                            0.02,
                        ));
                    }
                    let mut puff =
                        Fleck::new(Art::Steam, pos, vel * 0.36, 0.24, 0.26 * size, 1.32 * size);
                    puff.opacity = 0.20;
                    self.add(puff);
                }
            }
            VfxBurst::CannonTrail { pos, caliber_mm } => {
                let mut trail = Fleck::new(Art::Steam, pos, Vec3::Y, 0.43, 0.3, caliber_mm * 0.06);
                trail.opacity = 0.21;
                self.add(trail);
            }
            VfxBurst::HitSpark { pos, critical } => {
                let s = if critical { 1.6 } else { 1. };
                self.add(Fleck::new(
                    Art::Impact,
                    pos,
                    Vec3::ZERO,
                    0.20,
                    1.6 * s,
                    3.8 * s,
                ));
                self.sparks(pos, 30. * s, if critical { 9 } else { 5 }, 0.95);
                if critical {
                    self.add(Fleck::new(Art::Cinder, pos, Vec3::Y * 3., 0.55, 0.9, 3.7));
                }
            }
            VfxBurst::Explosion { pos, scale: s } => {
                // Expanding white-hot centre, secondary burning lobes, drifting soot.
                self.add(Fleck::new(Art::Blast, pos, Vec3::Y, 0.76, 6. * s, 17. * s));
                self.add(Fleck::new(
                    Art::Impact,
                    pos,
                    Vec3::ZERO,
                    0.34,
                    9. * s,
                    22. * s,
                ));
                // Keep a rolling column in the gap between expanding lobes.
                for i in 0..5 {
                    let drift = self.radial() * (3.3 * s) + Vec3::Y * 3.;
                    let mut core = Fleck::new(
                        if i == 0 { Art::Cinder } else { Art::Soot },
                        pos,
                        drift,
                        1.5 + 0.29 * i as f32,
                        2.5 * s,
                        12. * s,
                    );
                    core.fade_in = 0.27;
                    self.add(core);
                }
                for i in 0..10 {
                    let dir = self.radial();
                    let offset = pos + dir * (1.3 * s);
                    let drift = (dir + Vec3::Y * 0.34) * s;
                    let roll = self.rng.rand_signed();
                    let mut smoke = Fleck::new(
                        if i % 3 == 0 { Art::Smoke } else { Art::Soot },
                        offset,
                        drift * 10.,
                        2.6 + 0.42 * roll,
                        1.7 * s,
                        (9.6 + 2. * roll) * s,
                    );
                    smoke.opacity = 0.92;
                    self.add(smoke);
                    self.add(Fleck::new(
                        if i % 2 == 0 { Art::Cinder } else { Art::Flame },
                        offset,
                        drift * 15.,
                        0.78 + 0.23 * roll,
                        1.75 * s,
                        (8. + 1.7 * roll) * s,
                    ));
                }
                self.sparks(pos, 80. * s, 54, 1.42 * s);
            }
            _ => {}
        }
    }

    fn trail(&mut self, entity: Entity, pos: Vec3, kind: Leak, wind: Vec3, dt: f32) {
        if dt <= 0. {
            return;
        }
        let mut wake = self.wakes.remove(&entity).unwrap_or(Wake {
            last: pos,
            ..default()
        });
        let gap = pos.distance(wake.last);
        let spacing = match kind {
            Leak::Fire => 0.82,
            Leak::Oil => 0.86,
            Leak::Coolant => 1.42,
        };
        // Sample the path in metres, with a minimum emission rate for stalled planes.
        // Ignore discontinuities caused by spawning, teleportation or replay seeking.
        if gap > 80. || wake.kind != Some(kind) {
            wake = Wake {
                kind: Some(kind),
                last: pos,
                ..default()
            };
        }
        let travel = pos.distance(wake.last).max(dt * 11.);
        let mut step = if wake.index == 0 {
            0.
        } else {
            spacing - wake.distance
        };
        while step <= travel && travel > 0. {
            let source = wake.last.lerp(pos, step / travel);
            let jitter = self.radial();
            let curl = (wake.index as f32 * 0.25).sin();
            let drift = wind * 0.72 + jitter * 1.6 + Vec3::Y * (4. + curl * 1.75);
            let (art, life, width, opacity) = match kind {
                Leak::Fire => (
                    if wake.index % 3 == 0 {
                        Art::Smoke
                    } else {
                        Art::Soot
                    },
                    2.35,
                    10.8,
                    0.94,
                ),
                Leak::Oil => (
                    if wake.index % 3 == 0 {
                        Art::Soot
                    } else {
                        Art::Smoke
                    },
                    1.85,
                    6.9,
                    0.84,
                ),
                Leak::Coolant => (Art::Steam, 1.22, 3.6, 0.57),
            };
            let mut puff = Fleck::new(
                art,
                source + jitter * 0.13,
                drift,
                life,
                1.16,
                width * (1. + jitter.z * 0.18 + curl * 0.12),
            );
            puff.opacity = opacity;
            puff.fade_in = if kind == Leak::Fire { 0.13 } else { 0.019 };
            self.add(puff);
            if kind == Leak::Fire {
                self.add(Fleck::new(
                    if jitter.x < -0.42 {
                        Art::Cinder
                    } else {
                        Art::Flame
                    },
                    source + jitter * 0.10,
                    jitter * 2.1 + Vec3::Y * 3.,
                    0.077 + 0.025 * jitter.y,
                    0.78,
                    1.48 + 0.24 * jitter.z,
                ));
                if wake.index % 4 == 0 {
                    self.sparks(source, 26., 3, 0.67);
                }
            }
            wake.index = wake.index.wrapping_add(1);
            step += spacing;
        }
        wake.distance = (travel + spacing - step).clamp(0., spacing);
        wake.last = pos;
        self.wakes.insert(entity, wake);
    }

    fn sprites(&mut self, eye: Vec3) {
        self.batch.extend(self.particles.iter().map(Fleck::stamp));
        for m in &self.muzzles {
            let p = m.base + m.velocity * m.age;
            let t = m.age / 0.046;
            let s = m.size * (1. - 0.52 * t);
            let head_on = (p - eye).normalize_or_zero().dot(m.direction).abs();
            self.batch.push([
                p.extend(Art::Jet as u8 as f32).to_array(),
                (m.direction * (3.1 * s)).extend(2.65 * s).to_array(),
                [1. - t * t, 0., 0.16, 0.],
            ]);
            self.batch.push([
                (p + m.direction * (0.50 * s))
                    .extend(Art::Flash as u8 as f32)
                    .to_array(),
                [0., 0., 0., s * (0.52 + 0.76 * head_on)],
                [(1. - t * t) * (0.43 + 0.57 * head_on), m.roll, 0.24, 0.],
            ]);
        }
    }
}

pub(super) fn prepare(
    time: Res<Time>,
    camera: Query<(&Transform, &PrintSettings), With<ChaseCamera>>,
    queue: Res<VfxQueue>,
    weather: Res<WtWeatherState>,
    planes: Query<(
        Entity,
        &Transform,
        &Aircraft,
        &DamageModel,
        Has<PlayerControlled>,
    )>,
    mut rounds: Query<(&Projectile, &Transform, &mut Visibility)>,
    mut ink: ResMut<Ink>,
) {
    let ink = &mut *ink;
    let camera = camera.single().ok();
    ink.enabled = camera.is_some_and(|(_, print)| print.enabled());
    ink.batch.clear();
    let dt = time.delta_secs();
    for (round, tf, mut visibility) in &mut rounds {
        let mode = if ink.enabled {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *visibility != mode {
            *visibility = mode;
        }
        if !ink.enabled {
            continue;
        }
        let age = (MAX_LIFE - round.life).max(0.);
        if age >= 1.45 {
            continue;
        }
        let speed = round.velocity.length();
        let length = (speed * age).min(16. + round.caliber_mm * 0.46);
        let width = (0.126 + round.caliber_mm * 0.007).min(0.34);
        let enemy = !planes
            .get(round.owner)
            .is_ok_and(|(_, _, _, _, player)| player);
        ink.batch.push([
            tf.translation.extend(Art::Tracer as u8 as f32).to_array(),
            (-round.velocity.normalize_or_zero() * length)
                .extend(width)
                .to_array(),
            [
                (1. - (age - 0.62) / 0.83).clamp(0., 1.),
                0.,
                0.,
                if enemy { 1. } else { 0. },
            ],
        ]);
    }
    let Some((cam, _)) = camera.filter(|_| ink.enabled) else {
        ink.particles.clear();
        ink.muzzles.clear();
        ink.wakes.clear();
        return;
    };
    ink.age(dt);
    for event in &queue.bursts {
        ink.burst(event);
    }
    ink.wakes.retain(|entity, _| planes.contains(*entity));
    for (id, tf, ac, dmg, _) in &planes {
        if let Some((kind, offset)) = leak(dmg, ac.spec.wing_span) {
            ink.trail(
                id,
                tf.translation + tf.rotation * offset,
                kind,
                weather.wind_vel,
                dt,
            );
        } else {
            ink.wakes.remove(&id);
        }
    }
    ink.sprites(cam.translation);
    let forward = *cam.forward();
    let depth =
        |s: &Stamp| (Vec3::new(s[0][0], s[0][1], s[0][2]) - cam.translation).dot(forward) - s[2][2];
    // Avoid rasterising billboard quads behind the chase camera as the
    // aircraft flies through its own trail.
    ink.batch
        .retain(|s| s[2][0] > 0.002 && depth(s) + s[2][2] > 0.25);
    ink.batch
        .sort_unstable_by(|a, b| depth(b).total_cmp(&depth(a)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage_changes_source_and_repair_stops_emission() {
        let mut dmg = DamageModel::new(100.);
        assert_eq!(leak(&dmg, 12.), None);
        let wing = AircraftPart::LeftWing;
        let hp = dmg.part(wing).max_health;
        dmg.apply_damage(wing, hp * 0.5);
        let (kind, origin) = leak(&dmg, 12.).unwrap();
        assert_eq!(kind, Leak::Coolant);
        assert!(origin.x < -3.);
        dmg.apply_damage(wing, hp * 0.3);
        assert_eq!(leak(&dmg, 12.).unwrap().0, Leak::Oil);
        let engine = AircraftPart::Engine;
        dmg.apply_damage(engine, dmg.part(engine).max_health * 0.9);
        let (kind, origin) = leak(&dmg, 12.).unwrap();
        assert_eq!(kind, Leak::Fire);
        assert!(origin.z < -1.);
        dmg.repair_all();
        assert_eq!(leak(&dmg, 12.), None);
    }

    #[test]
    fn wake_spacing_tracks_distance_and_skips_teleports() {
        let emit = |frames| {
            let mut ink = Ink::default();
            for n in 0..=frames {
                let pos = Vec3::X * (n as f32 * 45. / frames as f32);
                ink.trail(
                    Entity::PLACEHOLDER,
                    pos,
                    Leak::Oil,
                    Vec3::ZERO,
                    0.5 / frames as f32,
                );
            }
            ink
        };
        let mut ink = emit(15);
        assert_eq!(ink.particles.len(), emit(60).particles.len());
        let before = ink.particles.len();
        ink.trail(
            Entity::PLACEHOLDER,
            Vec3::X * 1000.,
            Leak::Oil,
            Vec3::ZERO,
            0.02,
        );
        assert_eq!(ink.particles.len(), before + 1);
        assert!(ink.particles.last().unwrap().pos.x > 999.);
    }

    #[test]
    fn flash_follows_gun_and_disappears_between_rounds() {
        let mut ink = Ink::default();
        ink.burst(&VfxBurst::MuzzleFlash {
            pos: Vec3::ZERO,
            dir: Vec3::NEG_Z,
            vel: Vec3::NEG_Z * 100.,
            caliber_mm: 7.62,
        });
        ink.age(0.02);
        ink.sprites(Vec3::X * 10.);
        assert_eq!(ink.batch.len(), 2);
        assert_eq!(ink.batch[0][0][2], -2.);
        assert!(ink.batch[0][1][2] < 0.);
        ink.age(0.04);
        assert!(ink.muzzles.is_empty());
    }

    #[test]
    fn blast_cools_to_smoke_and_all_particles_expire() {
        let mut ink = Ink::default();
        ink.burst(&VfxBurst::Explosion {
            pos: Vec3::ZERO,
            scale: 1.35,
        });
        assert!(ink.particles.iter().any(|p| p.art == Art::Blast));
        assert!(ink.particles.iter().any(|p| p.art == Art::Spark));
        ink.age(1.6);
        assert!(!ink.particles.is_empty());
        assert!(
            ink.particles
                .iter()
                .all(|p| matches!(p.art, Art::Soot | Art::Smoke))
        );
        ink.age(2.);
        assert!(ink.particles.is_empty());
    }
}
