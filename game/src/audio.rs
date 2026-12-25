//! Real-Time Procedural WWII Aviation Audio Engine (44.1 kHz Stereo PCM DSP).
//!
//! Zero external crate dependencies — streams low-latency stereo audio directly
//! to Windows Multimedia Audio (`winmm.dll` `waveOut`) on a dedicated audio
//! thread, with a clean silent fallback when headless or running unit tests.
//!
//! # Audio Layers
//! 1. **WWII Piston Engine Synthesizer** (V-12 Inline vs Radial profiles):
//!    - Warm harmonic cylinder exhaust pulse train driven by real `throttle`,
//!      `WEP`, `IAS` windmilling, and `engine_integrity` (misfiring sputter when
//!      damaged, silent windmilling when engine knocked out!).
//!    - Propeller blade-pass aerodynamic chop (`wub-wub-wub`).
//!    - Supercharger / WEP intake whine (stronger on Merlin / DB 605 V-12s).
//!    - Dynamic canopy slipstream rush & high-G airframe buffet rumble.
//!    - Closest enemy aircraft **3D spatial stereo Doppler flyby** engine!
//! 2. **Polyphonic Multi-Caliber Aircraft Guns & Combat SFX (32 voices)**:
//!    - 4 distinct caliber profiles (`<=9mm` Rifle MG, `12.7mm/.50` Heavy MG,
//!      `20–23mm` Autocannon, `30–37mm` Heavy Cannon) with stereo wing-gun pan
//!      and distance-muffled enemy gunfire!
//!    - Hit / Critical / Kill metallic crunch confirmation & heavy incoming
//!      cockpit impact thuds when enemy bullets strike your aircraft.
//!    - Supersonic enemy bullet near-miss flyby cracks, overheat bolt clank,
//!      and deep sub-bass aircraft explosion booms.
//!    - Dramatic cinema slow-motion pitch drop during Death Replay slow-mo!
//!    - Toggle mute anytime with `[M]`.

use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;

use crate::aircraft::{Aircraft, PlayerControlled};
use crate::camera::ChaseCamera;
use crate::damage::{AircraftPart, DamageModel};
use crate::death_replay::DeathReplayState;
use crate::menu::GameMenu;
use crate::p0_probe::AiControlled;
use crate::roguelike::{RoguelikeRun, RunPhase};

pub const SAMPLE_RATE: f32 = 44_100.0;
const MAX_VOICES: usize = 32;
const MAX_QUEUED_EVENTS: usize = 64;

/// WWII piston engine tonal signature (V-12 liquid-cooled inline vs air-cooled radial).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EngineKind {
    #[default]
    V12Inline,
    Radial,
}

impl EngineKind {
    /// Classify any of our 53 WWII aircraft into Radial vs V-12 Inline acoustics.
    pub fn for_plane(name: &str) -> Self {
        let lower = name.to_ascii_lowercase();
        let is_radial = lower.contains("p-36")
            || lower.contains("f2a")
            || lower.contains("f4u")
            || lower.contains("p-47")
            || lower.contains("f8f")
            || lower.contains("fw 190 a")
            || lower.contains("gladiator")
            || lower.contains("i-153")
            || lower.contains("i-16")
            || lower.contains("la-5")
            || lower.contains("la-7")
            || lower.contains("la-9")
            || lower.contains("i-185")
            || lower.contains("yak-3u")
            || lower.contains("ki-27")
            || lower.contains("ki-43")
            || lower.contains("ki-44")
            || lower.contains("ki-84")
            || lower.contains("a6m")
            || lower.contains("j2m")
            || lower.contains("n1k");
        if is_radial {
            EngineKind::Radial
        } else {
            EngineKind::V12Inline
        }
    }
}

/// Discrete one-shot combat audio events pushed from `combat.rs` / `vfx.rs`.
#[derive(Clone, Copy, Debug)]
pub enum SoundEvent {
    Gunshot {
        caliber_mm: f32,
        /// Stereo pan `-1.0` (left) .. `+1.0` (right).
        pan: f32,
        /// Distance & perspective gain `0.0..=1.0`.
        gain: f32,
        /// True when fired by the player's own aircraft (full crisp presence).
        is_player: bool,
    },
    HitConfirm {
        critical: bool,
        kill: bool,
    },
    PlayerHit {
        heavy: bool,
    },
    Explosion {
        pan: f32,
        gain: f32,
        scale: f32,
    },
    FlybyCrack {
        pan: f32,
        gain: f32,
    },
    OverheatClick,
}

/// Continuous flight & camera snapshot transferred from Bevy main thread to DSP thread.
#[derive(Clone, Copy, Debug)]
pub struct AudioFlightState {
    pub master_gain: f32,
    pub muted: bool,
    pub time_scale: f32,
    pub engine_kind: EngineKind,
    pub throttle: f32,
    pub wep: bool,
    pub ias_mps: f32,
    pub g_load: f32,
    pub engine_integrity: f32,
    pub engine_alive: bool,
    pub in_combat: bool,
    /// Closest airborne enemy Doppler flyby parameters.
    pub enemy_gain: f32,
    pub enemy_pan: f32,
    pub enemy_doppler: f32,
    pub enemy_kind: EngineKind,
}

impl Default for AudioFlightState {
    fn default() -> Self {
        Self {
            master_gain: 0.0,
            muted: false,
            time_scale: 1.0,
            engine_kind: EngineKind::V12Inline,
            throttle: 0.5,
            wep: false,
            ias_mps: 100.0,
            g_load: 1.0,
            engine_integrity: 1.0,
            engine_alive: true,
            in_combat: false,
            enemy_gain: 0.0,
            enemy_pan: 0.0,
            enemy_doppler: 1.0,
            enemy_kind: EngineKind::V12Inline,
        }
    }
}

/// Shared lock-protected mailbox between Bevy ECS and the real-time audio thread.
struct AudioMailbox {
    state: AudioFlightState,
    events: VecDeque<SoundEvent>,
}

/// Bevy resource allowing any game system (`combat.rs`, `vfx.rs`, `p0_probe.rs`)
/// to push spatial gunshots, impacts, flybys, and explosions!
#[derive(Resource, Default)]
pub struct AudioEventQueue {
    pub pending: Vec<SoundEvent>,
    pub muted: bool,
}

impl AudioEventQueue {
    pub fn push_gunshot(&mut self, caliber_mm: f32, pan: f32, gain: f32, is_player: bool) {
        if gain > 0.015 {
            self.pending.push(SoundEvent::Gunshot {
                caliber_mm,
                pan: pan.clamp(-1.0, 1.0),
                gain: gain.clamp(0.0, 1.0),
                is_player,
            });
        }
    }

    pub fn push_hit_confirm(&mut self, critical: bool, kill: bool) {
        self.pending.push(SoundEvent::HitConfirm { critical, kill });
    }

    pub fn push_player_hit(&mut self, heavy: bool) {
        self.pending.push(SoundEvent::PlayerHit { heavy });
    }

    pub fn push_explosion(&mut self, pan: f32, gain: f32, scale: f32) {
        if gain > 0.015 {
            self.pending.push(SoundEvent::Explosion {
                pan: pan.clamp(-1.0, 1.0),
                gain: gain.clamp(0.0, 1.0),
                scale: scale.clamp(0.5, 2.5),
            });
        }
    }

    pub fn push_flyby_crack(&mut self, pan: f32, gain: f32) {
        if gain > 0.02 {
            self.pending.push(SoundEvent::FlybyCrack {
                pan: pan.clamp(-1.0, 1.0),
                gain: gain.clamp(0.0, 1.0),
            });
        }
    }

    pub fn push_overheat(&mut self) {
        self.pending.push(SoundEvent::OverheatClick);
    }
}

// ============================================================================
// Pure-Rust Real-Time Stereo DSP Synthesizer (Zero Heap Allocations Per Frame!)
// ============================================================================

#[derive(Clone, Copy)]
enum VoiceKind {
    Gunshot {
        caliber_mm: f32,
        is_player: bool,
        pitch_jit: f32,
        lp_state: f32,
        bp_state: f32,
    },
    HitConfirm {
        critical: bool,
        kill: bool,
    },
    PlayerHit {
        heavy: bool,
        lp_state: f32,
    },
    Explosion {
        scale: f32,
        lp_state: f32,
        lp2_state: f32,
    },
    FlybyCrack {
        hp_prev: f32,
    },
    OverheatClick,
}

#[derive(Clone, Copy)]
struct SoundVoice {
    active: bool,
    age: f32,
    duration: f32,
    phase: f32,
    gain_l: f32,
    gain_r: f32,
    kind: VoiceKind,
}

impl Default for SoundVoice {
    fn default() -> Self {
        Self {
            active: false,
            age: 0.0,
            duration: 0.1,
            phase: 0.0,
            gain_l: 0.0,
            gain_r: 0.0,
            kind: VoiceKind::OverheatClick,
        }
    }
}

/// Real-time 44.1 kHz WWII aviation DSP synthesizer (fully testable offline too!).
pub struct AudioSynth {
    rng: u64,
    // Smoothed continuous parameters
    smooth_master: f32,
    smooth_rpm: f32,
    smooth_load: f32,
    smooth_ias: f32,
    smooth_buffet: f32,
    smooth_time_scale: f32,
    smooth_enemy_gain: f32,
    smooth_enemy_pan: f32,
    smooth_enemy_doppler: f32,
    // Engine oscillators & warm exhaust filters
    eng_phase: f32,
    prop_phase: f32,
    whine_phase: f32,
    misfire_phase: f32,
    eng_lp1: f32,
    eng_lp2: f32,
    prop_lp: f32,
    wind_lp_l: f32,
    wind_lp_r: f32,
    wind_hp_l: f32,
    wind_hp_r: f32,
    buffet_phase: f32,
    // Enemy Doppler flyby engine
    enemy_phase: f32,
    enemy_lp: f32,
    // Polyphonic one-shot gun / hit / explosion voices
    voices: [SoundVoice; MAX_VOICES],
    next_voice_slot: usize,
}

impl Default for AudioSynth {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioSynth {
    pub fn new() -> Self {
        Self {
            rng: 0xA0D1_0512_BEEF_1945,
            smooth_master: 0.0,
            smooth_rpm: 0.65,
            smooth_load: 0.55,
            smooth_ias: 100.0,
            smooth_buffet: 0.0,
            smooth_time_scale: 1.0,
            smooth_enemy_gain: 0.0,
            smooth_enemy_pan: 0.0,
            smooth_enemy_doppler: 1.0,
            eng_phase: 0.0,
            prop_phase: 0.0,
            whine_phase: 0.0,
            misfire_phase: 0.0,
            eng_lp1: 0.0,
            eng_lp2: 0.0,
            prop_lp: 0.0,
            wind_lp_l: 0.0,
            wind_lp_r: 0.0,
            wind_hp_l: 0.0,
            wind_hp_r: 0.0,
            buffet_phase: 0.0,
            enemy_phase: 0.0,
            enemy_lp: 0.0,
            voices: [SoundVoice::default(); MAX_VOICES],
            next_voice_slot: 0,
        }
    }

    #[inline]
    fn noise(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        ((x >> 40) as f32) * (2.0 / ((1u64 << 24) as f32)) - 1.0
    }

    #[inline]
    fn pan_gains(pan: f32, gain: f32) -> (f32, f32) {
        let p = pan.clamp(-1.0, 1.0);
        // Constant-power-like stereo law
        let angle = (p + 1.0) * 0.25 * std::f32::consts::PI;
        (gain * angle.cos(), gain * angle.sin())
    }

    /// Spawn one polyphonic combat SFX voice into the voice pool.
    pub fn trigger(&mut self, event: SoundEvent) {
        // Prefer an inactive slot; otherwise steal the oldest/round-robin slot.
        let slot = self
            .voices
            .iter()
            .position(|v| !v.active)
            .unwrap_or_else(|| {
                let s = self.next_voice_slot;
                self.next_voice_slot = (self.next_voice_slot + 1) % MAX_VOICES;
                s
            });

        let jitter = 1.0 + self.noise() * 0.075;
        let voice = match event {
            SoundEvent::Gunshot {
                caliber_mm,
                pan,
                gain,
                is_player,
            } => {
                let dur = if caliber_mm >= 26.0 {
                    0.24
                } else if caliber_mm >= 16.0 {
                    0.16
                } else if caliber_mm >= 10.0 {
                    0.10
                } else {
                    0.062
                };
                let (gl, gr) = Self::pan_gains(pan, gain);
                SoundVoice {
                    active: true,
                    age: 0.0,
                    duration: dur,
                    phase: 0.0,
                    gain_l: gl,
                    gain_r: gr,
                    kind: VoiceKind::Gunshot {
                        caliber_mm,
                        is_player,
                        pitch_jit: jitter,
                        lp_state: 0.0,
                        bp_state: 0.0,
                    },
                }
            }
            SoundEvent::HitConfirm { critical, kill } => {
                let dur = if kill { 0.24 } else if critical { 0.14 } else { 0.075 };
                let g = if kill { 0.72 } else if critical { 0.56 } else { 0.36 };
                SoundVoice {
                    active: true,
                    age: 0.0,
                    duration: dur,
                    phase: 0.0,
                    gain_l: g,
                    gain_r: g,
                    kind: VoiceKind::HitConfirm { critical, kill },
                }
            }
            SoundEvent::PlayerHit { heavy } => {
                let dur = if heavy { 0.20 } else { 0.12 };
                let g = if heavy { 0.85 } else { 0.58 };
                let pan = self.noise() * 0.45;
                let (gl, gr) = Self::pan_gains(pan, g);
                SoundVoice {
                    active: true,
                    age: 0.0,
                    duration: dur,
                    phase: 0.0,
                    gain_l: gl,
                    gain_r: gr,
                    kind: VoiceKind::PlayerHit {
                        heavy,
                        lp_state: 0.0,
                    },
                }
            }
            SoundEvent::Explosion { pan, gain, scale } => {
                let (gl, gr) = Self::pan_gains(pan, gain);
                SoundVoice {
                    active: true,
                    age: 0.0,
                    duration: (0.72 + scale * 0.22).clamp(0.55, 1.15),
                    phase: 0.0,
                    gain_l: gl,
                    gain_r: gr,
                    kind: VoiceKind::Explosion {
                        scale,
                        lp_state: 0.0,
                        lp2_state: 0.0,
                    },
                }
            }
            SoundEvent::FlybyCrack { pan, gain } => {
                let (gl, gr) = Self::pan_gains(pan, gain * 0.65);
                SoundVoice {
                    active: true,
                    age: 0.0,
                    duration: 0.032,
                    phase: 0.0,
                    gain_l: gl,
                    gain_r: gr,
                    kind: VoiceKind::FlybyCrack { hp_prev: 0.0 },
                }
            }
            SoundEvent::OverheatClick => SoundVoice {
                active: true,
                age: 0.0,
                duration: 0.14,
                phase: 0.0,
                gain_l: 0.42,
                gain_r: 0.42,
                kind: VoiceKind::OverheatClick,
            },
        };
        self.voices[slot] = voice;
    }

    /// Render `frames` stereo interleaved i16 PCM samples into `out` (`out.len() == frames * 2`).
    pub fn render_i16(&mut self, state: &AudioFlightState, out: &mut [i16]) {
        let dt = 1.0 / SAMPLE_RATE;
        let frames = out.len() / 2;
        let target_master = if state.muted {
            0.0
        } else {
            state.master_gain.clamp(0.0, 1.0)
        };
        let target_rpm = if state.engine_alive {
            let base = 0.24 + state.throttle.clamp(0.0, 1.0) * 0.72 + if state.wep { 0.16 } else { 0.0 };
            let wind_rpm = (state.ias_mps / 180.0).clamp(0.0, 0.30);
            base.max(wind_rpm).clamp(0.18, 1.18)
        } else {
            // Knocked-out engine windmills quietly with airspeed!
            (state.ias_mps / 240.0).clamp(0.0, 0.35)
        };
        let target_load = if state.engine_alive {
            (0.18 + state.throttle.clamp(0.0, 1.0) * 0.68 + if state.wep { 0.22 } else { 0.0 }).clamp(0.10, 1.15)
        } else {
            0.0
        };
        let target_buffet = if state.in_combat {
            ((state.g_load.abs() - 4.0) / 5.5).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let target_ts = state.time_scale.clamp(0.22, 1.0);

        let is_radial = state.engine_kind == EngineKind::Radial;
        let enemy_radial = state.enemy_kind == EngineKind::Radial;

        for f in 0..frames {
            // Smooth continuous parameters (eliminates clicks / zipper noise)
            self.smooth_master += (target_master - self.smooth_master) * 0.0025;
            self.smooth_rpm += (target_rpm - self.smooth_rpm) * 0.0008;
            self.smooth_load += (target_load - self.smooth_load) * 0.0012;
            self.smooth_ias += (state.ias_mps.clamp(0.0, 260.0) - self.smooth_ias) * 0.0010;
            self.smooth_buffet += (target_buffet - self.smooth_buffet) * 0.0015;
            self.smooth_time_scale += (target_ts - self.smooth_time_scale) * 0.0015;
            self.smooth_enemy_gain += (state.enemy_gain.clamp(0.0, 1.0) - self.smooth_enemy_gain) * 0.0018;
            self.smooth_enemy_pan += (state.enemy_pan.clamp(-1.0, 1.0) - self.smooth_enemy_pan) * 0.0020;
            self.smooth_enemy_doppler +=
                (state.enemy_doppler.clamp(0.65, 1.55) - self.smooth_enemy_doppler) * 0.0015;

            let n1 = self.noise();
            let n2 = self.noise();

            // ----------------------------------------------------------------
            // 1. PLAYER WWII PISTON ENGINE + PROP CHOP + SUPERCHARGER WHINE
            // ----------------------------------------------------------------
            let ts = self.smooth_time_scale;
            let base_fire_hz = if is_radial {
                44.0 + self.smooth_rpm * 94.0
            } else {
                58.0 + self.smooth_rpm * 118.0
            } * ts;
            self.eng_phase = (self.eng_phase + base_fire_hz * dt).fract();
            let th = self.eng_phase * TAU;

            // Rich multi-cylinder combustion waveform (sub-crankshaft + 1st/2nd/3rd harmonics + soft exhaust pulse)
            let exhaust_pulse = ((self.eng_phase - 0.5) * 2.4).tanh();
            let cyl_raw = if is_radial {
                // Throaty radial: stronger sub-bass & uneven radial firing thump
                (th * 0.5).sin() * 0.42
                    + th.sin() * 0.48
                    + (th * 2.0).sin() * 0.30
                    + (th * 3.0).sin() * 0.16
                    + exhaust_pulse * 0.28
                    + n1 * (0.14 * self.smooth_load)
            } else {
                // Snarling Merlin / DB 605 V-12: tighter harmonics + growling upper bite
                (th * 0.5).sin() * 0.28
                    + th.sin() * 0.46
                    + (th * 2.0).sin() * 0.38
                    + (th * 3.0).sin() * 0.24
                    + exhaust_pulse * 0.34
                    + n1 * (0.12 * self.smooth_load)
            };

            // Damaged engine misfire sputter when engine integrity < 45%!
            let mut sputter = 1.0_f32;
            if state.engine_alive && state.engine_integrity < 0.45 {
                let severity = ((0.45 - state.engine_integrity) / 0.45).clamp(0.0, 1.0);
                self.misfire_phase = (self.misfire_phase + (6.5 + severity * 5.0) * dt).fract();
                let dip = if self.misfire_phase < 0.16 * severity {
                    0.22
                } else {
                    1.0
                };
                sputter = dip;
            }

            // Two-pole warm exhaust low-pass filter (opens up smoothly as throttle -> WEP!)
            let cutoff_hz = ((if is_radial { 195.0 } else { 235.0 }) + self.smooth_load * 440.0) * ts;
            let alpha_eng = (TAU * cutoff_hz * dt / (1.0 + TAU * cutoff_hz * dt)).clamp(0.008, 0.45);
            self.eng_lp1 += alpha_eng * (cyl_raw * sputter - self.eng_lp1);
            self.eng_lp2 += alpha_eng * (self.eng_lp1 - self.eng_lp2);
            let engine_body = self.eng_lp2 * (0.20 + 0.24 * self.smooth_load);

            // Propeller blade-pass chop ("wub-wub-wub" low-frequency air throb)
            let prop_hz = base_fire_hz * if is_radial { 0.44 } else { 0.34 };
            self.prop_phase = (self.prop_phase + prop_hz * dt).fract();
            let prop_mod = 0.55 + 0.45 * (self.prop_phase * TAU).sin();
            let prop_alpha = (TAU * (180.0 + self.smooth_rpm * 140.0) * dt).min(0.20);
            self.prop_lp += prop_alpha * (n2 - self.prop_lp);
            let prop_chop = self.prop_lp * prop_mod * (0.18 + 0.18 * self.smooth_rpm);

            // Supercharger / WEP whine (subtle high-tech turbine whistle under high boost)
            let whine_hz = (980.0 + self.smooth_rpm * 960.0) * ts;
            self.whine_phase = (self.whine_phase + whine_hz * dt).fract();
            let whine_amt = ((self.smooth_load - 0.62) / 0.48).clamp(0.0, 1.0)
                * if is_radial { 0.016 } else { 0.032 }
                * if state.engine_alive { 1.0 } else { 0.0 };
            let supercharger = (self.whine_phase * TAU).sin() * whine_amt;

            // Dynamic airflow & high-speed dive canopy rush + high-G airframe buffet
            let ias_frac = (self.smooth_ias / 165.0).clamp(0.0, 1.55);
            let wind_gain = (ias_frac * ias_frac) * 0.11 * if state.in_combat { 1.0 } else { 0.22 };
            let wind_lp_a = (TAU * (420.0 + ias_frac * 650.0) * dt).clamp(0.02, 0.35);
            self.wind_lp_l += wind_lp_a * (n1 - self.wind_lp_l);
            self.wind_lp_r += wind_lp_a * (n2 - self.wind_lp_r);
            self.wind_hp_l += 0.015 * (self.wind_lp_l - self.wind_hp_l);
            self.wind_hp_r += 0.015 * (self.wind_lp_r - self.wind_hp_r);
            let wind_l = (self.wind_lp_l - self.wind_hp_l) * wind_gain;
            let wind_r = (self.wind_lp_r - self.wind_hp_r) * wind_gain;

            self.buffet_phase = (self.buffet_phase + (32.0 + self.smooth_buffet * 24.0) * dt).fract();
            let buffet = (self.buffet_phase * TAU).sin() * (0.6 + 0.4 * self.prop_lp) * self.smooth_buffet * 0.16;

            let eng_mix = (engine_body + prop_chop + supercharger + buffet) * 0.92;
            let mut mix_l = eng_mix + wind_l;
            let mut mix_r = eng_mix + wind_r;

            // ----------------------------------------------------------------
            // 2. NEAREST ENEMY 3D SPATIAL DOPPLER FLYBY ENGINE
            // ----------------------------------------------------------------
            if self.smooth_enemy_gain > 0.005 {
                let e_base = if enemy_radial { 112.0 } else { 142.0 };
                let e_hz = e_base * self.smooth_enemy_doppler * ts;
                self.enemy_phase = (self.enemy_phase + e_hz * dt).fract();
                let eth = self.enemy_phase * TAU;
                let e_raw = (eth * 0.5).sin() * 0.38
                    + eth.sin() * 0.50
                    + (eth * 2.0).sin() * 0.34
                    + (eth * 3.0).sin() * 0.18
                    + n2 * 0.12;
                let e_cut = (260.0 + self.smooth_enemy_gain * 540.0) * self.smooth_enemy_doppler.clamp(0.7, 1.3);
                let e_a = (TAU * e_cut * dt / (1.0 + TAU * e_cut * dt)).clamp(0.01, 0.35);
                self.enemy_lp += e_a * (e_raw - self.enemy_lp);
                let (eg_l, eg_r) = Self::pan_gains(self.smooth_enemy_pan, self.smooth_enemy_gain * 0.42);
                mix_l += self.enemy_lp * eg_l;
                mix_r += self.enemy_lp * eg_r;
            }

            // ----------------------------------------------------------------
            // 3. POLYPHONIC MULTI-CALIBER GUNS, CANNONS, HITS & EXPLOSIONS
            // ----------------------------------------------------------------
            let sfx_dt = dt * ts;
            for v in &mut self.voices {
                if !v.active {
                    continue;
                }
                v.age += sfx_dt;
                if v.age >= v.duration {
                    v.active = false;
                    continue;
                }
                let t = v.age;
                let frac = (t / v.duration).clamp(0.0, 1.0);
                // Generate white noise sample directly from xorshift (inline to avoid borrow conflict)
                let mut x = self.rng;
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                self.rng = x;
                let vn = ((x >> 40) as f32) * (2.0 / ((1u64 << 24) as f32)) - 1.0;

                let sample = match &mut v.kind {
                    VoiceKind::Gunshot {
                        caliber_mm,
                        is_player,
                        pitch_jit,
                        lp_state,
                        bp_state,
                    } => {
                        let cal = *caliber_mm;
                        // Caliber-scaled punch frequency sweep + gunpowder crack envelope
                        let (f_start, f_end, lp_cut, body_w, crack_w, env_pow) = if cal >= 26.0 {
                            // 30mm / 37mm Heavy Cannon: thunderous KA-THOOM!
                            (92.0, 26.0, 560.0, 0.95, 0.85, 2.2)
                        } else if cal >= 16.0 {
                            // 20mm / 23mm Autocannon: deep booming BOOM-CHUG!
                            (128.0, 38.0, 860.0, 0.82, 0.82, 2.6)
                        } else if cal >= 10.0 {
                            // .50 cal / 12.7mm Heavy MG: punchy TAK-TAK-TAK!
                            (178.0, 58.0, 1450.0, 0.65, 0.88, 3.0)
                        } else {
                            // 7.7mm / 7.92mm Rifle MG: rapid crisp BRRRRT!
                            (250.0, 88.0, 2400.0, 0.42, 0.92, 3.6)
                        };
                        let freq = (f_end + (f_start - f_end) * (1.0 - frac).powi(3)) * *pitch_jit * ts;
                        v.phase = (v.phase + freq * dt).fract();
                        let body = (v.phase * TAU).sin() * (1.0 - frac).powf(1.8);

                        // Distance-muffled vs cockpit-crisp blast noise
                        let eff_cut = if *is_player { lp_cut } else { lp_cut * 0.55 } * ts;
                        let a = (TAU * eff_cut * dt / (1.0 + TAU * eff_cut * dt)).clamp(0.02, 0.62);
                        *lp_state += a * (vn - *lp_state);
                        *bp_state += (a * 0.25) * (*lp_state - *bp_state);
                        let crack = if *is_player {
                            *lp_state * 0.72 + (*lp_state - *bp_state) * 0.55
                        } else {
                            *lp_state
                        };
                        // Sharp 2ms initial muzzle transient snap
                        let snap = if t < 0.0028 { (1.0 - t / 0.0028) * vn * 0.85 } else { 0.0 };
                        let env = (1.0 - frac).powf(env_pow);
                        (body * body_w + crack * crack_w * env + snap) * 0.85
                    }
                    VoiceKind::HitConfirm { critical, kill } => {
                        let f1 = if *kill { 520.0 } else if *critical { 880.0 } else { 1420.0 };
                        let f2 = if *kill { 210.0 } else { 2180.0 };
                        v.phase = (v.phase + f1 * dt).fract();
                        let env = (1.0 - frac).powi(3);
                        let ping = (v.phase * TAU).sin() * 0.60 + (v.phase * TAU * (f2 / f1)).sin() * 0.40;
                        let crunch = vn * (1.0 - frac).powi(4) * if *critical || *kill { 0.65 } else { 0.30 };
                        (ping * env + crunch) * 0.72
                    }
                    VoiceKind::PlayerHit { heavy, lp_state } => {
                        // Heavy aluminum-tearing hull slam inside cockpit
                        let f = if *heavy { 115.0 } else { 165.0 } * (1.0 - frac * 0.55);
                        v.phase = (v.phase + f * dt).fract();
                        let a = (TAU * 920.0 * dt / (1.0 + TAU * 920.0 * dt)).clamp(0.04, 0.50);
                        *lp_state += a * (vn - *lp_state);
                        let thud = (v.phase * TAU).sin() * (1.0 - frac).powi(2) * 0.85;
                        let tear = *lp_state * (1.0 - frac).powi(2) * 0.95;
                        (thud + tear) * 0.90
                    }
                    VoiceKind::Explosion {
                        scale,
                        lp_state,
                        lp2_state,
                    } => {
                        let f = (72.0 - frac * 52.0).max(18.0) * ts;
                        v.phase = (v.phase + f * dt).fract();
                        let sub = (v.phase * TAU).sin() * (1.0 - frac).powf(1.6) * 0.95;
                        let cut = (680.0 * (1.0 - frac * 0.78) + 110.0) * ts;
                        let a = (TAU * cut * dt / (1.0 + TAU * cut * dt)).clamp(0.01, 0.35);
                        *lp_state += a * (vn - *lp_state);
                        *lp2_state += a * (*lp_state - *lp2_state);
                        let roar = *lp2_state * (1.0 - frac).powf(1.3) * 1.45;
                        let shock = if t < 0.014 { (1.0 - t / 0.014) * vn * 0.95 } else { 0.0 };
                        (sub + roar + shock) * (0.75 * scale.min(1.5))
                    }
                    VoiceKind::FlybyCrack { hp_prev } => {
                        let hp = vn - *hp_prev * 0.88;
                        *hp_prev = vn;
                        let env = (1.0 - frac).powi(2);
                        hp * env * 0.85
                    }
                    VoiceKind::OverheatClick => {
                        v.phase = (v.phase + 640.0 * dt).fract();
                        let clank = if t < 0.025 {
                            (v.phase * TAU).sin() * (1.0 - t / 0.025) * 0.8
                        } else {
                            0.0
                        };
                        let hiss = vn * (1.0 - frac).powi(2) * 0.30;
                        clank + hiss
                    }
                };

                mix_l += sample * v.gain_l;
                mix_r += sample * v.gain_r;
            }

            // Master bus gain + warm tanh soft-limiter (zero digital clipping!)
            let out_l = (mix_l * self.smooth_master * 0.88).tanh();
            let out_r = (mix_r * self.smooth_master * 0.88).tanh();
            out[f * 2] = (out_l * 32_760.0).clamp(-32_767.0, 32_767.0) as i16;
            out[f * 2 + 1] = (out_r * 32_760.0).clamp(-32_767.0, 32_767.0) as i16;
        }
    }
}

// ============================================================================
// Windows Low-Latency `winmm.dll` Audio Output Stream (Zero Extra Crates!)
// ============================================================================

#[cfg(target_os = "windows")]
mod winmm_backend {
    use super::*;
    use std::ffi::c_void;
    use std::thread::JoinHandle;

    const WAVE_FORMAT_PCM: u16 = 1;
    const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
    const CALLBACK_EVENT: u32 = 0x0005_0000;
    const WHDR_DONE: u32 = 0x0000_0001;
    const WAIT_TIMEOUT_MS: u32 = 50;

    const NUM_BUFFERS: usize = 4;
    const BUFFER_FRAMES: usize = 512; // ~11.6 ms per buffer (~46 ms total ring)

    #[repr(C)]
    struct WaveFormatEx {
        w_format_tag: u16,
        n_channels: u16,
        n_samples_per_sec: u32,
        n_avg_bytes_per_sec: u32,
        n_block_align: u16,
        w_bits_per_sample: u16,
        cb_size: u16,
    }

    #[repr(C)]
    struct WaveHdr {
        lp_data: *mut u8,
        dw_buffer_length: u32,
        dw_bytes_recorded: u32,
        dw_user: usize,
        dw_flags: u32,
        dw_loops: u32,
        lp_next: *mut WaveHdr,
        reserved: usize,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveOutOpen(
            phwo: *mut *mut c_void,
            u_device_id: u32,
            pwfx: *const WaveFormatEx,
            dw_callback: usize,
            dw_instance: usize,
            fdw_open: u32,
        ) -> u32;
        fn waveOutPrepareHeader(hwo: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveOutUnprepareHeader(hwo: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveOutWrite(hwo: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveOutReset(hwo: *mut c_void) -> u32;
        fn waveOutClose(hwo: *mut c_void) -> u32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateEventW(
            lp_event_attributes: *mut c_void,
            b_manual_reset: i32,
            b_initial_state: i32,
            lp_name: *const u16,
        ) -> *mut c_void;
        fn SetEvent(h_event: *mut c_void) -> i32;
        fn WaitForSingleObject(h_handle: *mut c_void, dw_milliseconds: u32) -> u32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
    }

    pub struct AudioDriver {
        shutdown: Arc<AtomicBool>,
        wake_event: usize,
        handle: Option<JoinHandle<()>>,
    }

    impl AudioDriver {
        pub fn start(mailbox: Arc<Mutex<AudioMailbox>>) -> Option<Self> {
            let event = unsafe { CreateEventW(std::ptr::null_mut(), 0, 0, std::ptr::null()) };
            if event.is_null() {
                return None;
            }
            let shutdown = Arc::new(AtomicBool::new(false));
            let sd_thread = Arc::clone(&shutdown);
            let event_addr = event as usize;

            let handle = std::thread::Builder::new()
                .name("flight-audio-dsp".to_string())
                .spawn(move || {
                    let ev = event_addr as *mut c_void;
                    let fmt = WaveFormatEx {
                        w_format_tag: WAVE_FORMAT_PCM,
                        n_channels: 2,
                        n_samples_per_sec: SAMPLE_RATE as u32,
                        n_avg_bytes_per_sec: (SAMPLE_RATE as u32) * 4,
                        n_block_align: 4,
                        w_bits_per_sample: 16,
                        cb_size: 0,
                    };
                    let mut hwo: *mut c_void = std::ptr::null_mut();
                    let rc = unsafe {
                        waveOutOpen(
                            &mut hwo,
                            WAVE_MAPPER,
                            &fmt,
                            event_addr,
                            0,
                            CALLBACK_EVENT,
                        )
                    };
                    if rc != 0 || hwo.is_null() {
                        info!("Audio device unavailable (waveOutOpen rc={rc}); running muted.");
                        return;
                    }

                    let mut pcm_bufs: Vec<Vec<i16>> = (0..NUM_BUFFERS)
                        .map(|_| vec![0i16; BUFFER_FRAMES * 2])
                        .collect();
                    let mut headers: Vec<WaveHdr> = pcm_bufs
                        .iter_mut()
                        .map(|b| WaveHdr {
                            lp_data: b.as_mut_ptr() as *mut u8,
                            dw_buffer_length: (b.len() * std::mem::size_of::<i16>()) as u32,
                            dw_bytes_recorded: 0,
                            dw_user: 0,
                            dw_flags: 0,
                            dw_loops: 0,
                            lp_next: std::ptr::null_mut(),
                            reserved: 0,
                        })
                        .collect();

                    let hdr_size = std::mem::size_of::<WaveHdr>() as u32;
                    for hdr in &mut headers {
                        unsafe {
                            waveOutPrepareHeader(hwo, hdr, hdr_size);
                        }
                    }

                    let mut synth = AudioSynth::new();
                    let mut local_state = AudioFlightState::default();
                    let mut local_events: Vec<SoundEvent> = Vec::with_capacity(MAX_QUEUED_EVENTS);

                    // Prime all ring buffers so playback begins glitch-free immediately.
                    for i in 0..NUM_BUFFERS {
                        synth.render_i16(&local_state, &mut pcm_bufs[i]);
                        unsafe {
                            waveOutWrite(hwo, &mut headers[i], hdr_size);
                        }
                    }

                    while !sd_thread.load(Ordering::Relaxed) {
                        unsafe {
                            WaitForSingleObject(ev, WAIT_TIMEOUT_MS);
                        }
                        if sd_thread.load(Ordering::Relaxed) {
                            break;
                        }
                        if let Ok(mut guard) = mailbox.lock() {
                            local_state = guard.state;
                            while let Some(e) = guard.events.pop_front() {
                                local_events.push(e);
                            }
                        }
                        for ev_item in local_events.drain(..) {
                            synth.trigger(ev_item);
                        }
                        for i in 0..NUM_BUFFERS {
                            if (headers[i].dw_flags & WHDR_DONE) != 0 {
                                synth.render_i16(&local_state, &mut pcm_bufs[i]);
                                unsafe {
                                    waveOutWrite(hwo, &mut headers[i], hdr_size);
                                }
                            }
                        }
                    }

                    unsafe {
                        waveOutReset(hwo);
                        for hdr in &mut headers {
                            waveOutUnprepareHeader(hwo, hdr, hdr_size);
                        }
                        waveOutClose(hwo);
                    }
                })
                .ok()?;

            Some(Self {
                shutdown,
                wake_event: event_addr,
                handle: Some(handle),
            })
        }
    }

    impl Drop for AudioDriver {
        fn drop(&mut self) {
            self.shutdown.store(true, Ordering::SeqCst);
            unsafe {
                SetEvent(self.wake_event as *mut c_void);
            }
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
            unsafe {
                CloseHandle(self.wake_event as *mut c_void);
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod winmm_backend {
    use super::*;
    pub struct AudioDriver;
    impl AudioDriver {
        pub fn start(_mailbox: Arc<Mutex<AudioMailbox>>) -> Option<Self> {
            None
        }
    }
}

#[derive(Resource)]
struct AudioEngineHandle {
    mailbox: Arc<Mutex<AudioMailbox>>,
    _driver: Option<winmm_backend::AudioDriver>,
}

// ============================================================================
// Bevy Plugin & Live Flight / Camera / Combat Audio Synchronization
// ============================================================================

pub struct FlightAudioPlugin;

impl Plugin for FlightAudioPlugin {
    fn build(&self, app: &mut App) {
        let mailbox = Arc::new(Mutex::new(AudioMailbox {
            state: AudioFlightState::default(),
            events: VecDeque::with_capacity(MAX_QUEUED_EVENTS),
        }));
        // Never blast speakers during automated `--p0-probe` headless checks!
        let driver = if crate::p0_probe::enabled() {
            None
        } else {
            winmm_backend::AudioDriver::start(Arc::clone(&mailbox))
        };

        app.init_resource::<AudioEventQueue>()
            .insert_resource(AudioEngineHandle {
                mailbox,
                _driver: driver,
            })
            .add_systems(PostUpdate, sync_flight_audio);
    }
}

/// Helper to compute stereo pan `[-1..+1]` and inverse-square distance gain `0..=1`
/// for any 3D world-space sound relative to the active camera.
pub fn spatial_pan_and_gain(
    cam_tf: &Transform,
    sound_pos: Vec3,
    ref_dist_m: f32,
    max_dist_m: f32,
) -> (f32, f32) {
    let delta = sound_pos - cam_tf.translation;
    let dist = delta.length();
    if dist >= max_dist_m {
        return (0.0, 0.0);
    }
    let dir = if dist > 0.5 { delta / dist } else { Vec3::NEG_Z };
    let right = cam_tf.rotation * Vec3::X;
    let pan = right.dot(dir).clamp(-1.0, 1.0);
    let atten = 1.0 / (1.0 + (dist / ref_dist_m).powi(2));
    let edge = (1.0 - (dist / max_dist_m).powi(2)).clamp(0.0, 1.0);
    (pan, (atten * edge).clamp(0.0, 1.0))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_flight_audio(
    keys: Res<ButtonInput<KeyCode>>,
    menu: Option<Res<GameMenu>>,
    run: Option<Res<RoguelikeRun>>,
    replay: Option<Res<DeathReplayState>>,
    handle: Res<AudioEngineHandle>,
    mut queue: ResMut<AudioEventQueue>,
    cam_q: Query<&Transform, With<ChaseCamera>>,
    player_q: Query<(&Transform, &Aircraft, Option<&DamageModel>), With<PlayerControlled>>,
    enemy_q: Query<(&Transform, &Aircraft, Option<&DamageModel>), With<AiControlled>>,
) {
    if keys.just_pressed(KeyCode::KeyM) {
        queue.muted = !queue.muted;
    }

    let menu_open = menu.as_deref().is_some_and(|m| m.open);
    let (in_combat, master_gain, time_scale) = match run.as_deref() {
        Some(r) if r.active => match r.phase {
            RunPhase::InCombat => (true, if menu_open { 0.0 } else { 0.85 }, 1.0),
            RunPhase::DeathReplay => {
                let slow = replay.as_deref().is_some_and(|dr| dr.is_slow_mo);
                (true, if menu_open { 0.0 } else { 0.78 }, if slow { 0.36 } else { 1.0 })
            }
            RunPhase::Briefing | RunPhase::Hangar => (false, if menu_open { 0.0 } else { 0.24 }, 1.0),
            _ => (false, if menu_open { 0.0 } else { 0.14 }, 1.0),
        },
        _ => (true, if menu_open { 0.0 } else { 0.85 }, 1.0),
    };

    let mut state = AudioFlightState {
        master_gain,
        muted: queue.muted,
        time_scale,
        in_combat,
        ..default()
    };

    let mut listener_pos = Vec3::ZERO;
    let mut listener_vel = Vec3::ZERO;
    let mut listener_right = Vec3::X;
    if let Ok(cam_tf) = cam_q.single() {
        listener_pos = cam_tf.translation;
        listener_right = cam_tf.rotation * Vec3::X;
    }

    if let Ok((p_tf, p_ac, p_dmg)) = player_q.single() {
        listener_vel = p_ac.velocity;
        if cam_q.is_empty() {
            listener_pos = p_tf.translation;
            listener_right = p_tf.rotation * Vec3::X;
        }
        state.engine_kind = EngineKind::for_plane(&p_ac.spec.name);
        state.throttle = if in_combat { p_ac.throttle } else { 0.32 };
        state.wep = in_combat && p_ac.wep;
        state.ias_mps = if in_combat { p_ac.ias } else { 45.0 };
        state.g_load = p_ac.g_load;
        if let Some(dmg) = p_dmg {
            state.engine_integrity = dmg.integrity(AircraftPart::Engine);
            state.engine_alive = !dmg.is_destroyed(AircraftPart::Engine) && !dmg.is_out_of_action();
        }
    }

    // Closest live enemy Doppler flyby calculation (only during active combat / replay!)
    if in_combat {
        let mut best_gain = 0.0_f32;
        for (e_tf, e_ac, e_dmg) in &enemy_q {
            if e_dmg.is_some_and(|d| d.is_out_of_action() || d.is_destroyed(AircraftPart::Engine)) {
                continue;
            }
            let delta = e_tf.translation - listener_pos;
            let dist = delta.length();
            if dist > 780.0 || dist < 1.0 {
                continue;
            }
            let dir = delta / dist;
            let gain = (1.0 / (1.0 + (dist / 105.0).powi(2))) * (1.0 - dist / 780.0);
            if gain > best_gain {
                best_gain = gain;
                let rel_vel = (e_ac.velocity - listener_vel).dot(dir);
                state.enemy_gain = gain.clamp(0.0, 1.0);
                state.enemy_pan = listener_right.dot(dir).clamp(-1.0, 1.0);
                state.enemy_doppler = (343.0 / (343.0 + rel_vel)).clamp(0.65, 1.55);
                state.enemy_kind = EngineKind::for_plane(&e_ac.spec.name);
            }
        }
    }

    if let Ok(mut guard) = handle.mailbox.lock() {
        guard.state = state;
        for ev in queue.pending.drain(..) {
            if guard.events.len() >= MAX_QUEUED_EVENTS {
                guard.events.pop_front();
            }
            guard.events.push_back(ev);
        }
    } else {
        queue.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(samples: &[i16]) -> f32 {
        let sum_sq: f64 = samples
            .iter()
            .map(|&s| {
                let f = s as f64 / 32_768.0;
                f * f
            })
            .sum();
        (sum_sq / samples.len().max(1) as f64).sqrt() as f32
    }

    #[test]
    fn engine_synth_scales_loudness_with_throttle_wep_and_silences_when_muted() {
        let mut synth = AudioSynth::new();
        let mut buf = vec![0i16; 2048 * 2];

        // Warm up idle state
        let idle = AudioFlightState {
            master_gain: 0.85,
            throttle: 0.15,
            wep: false,
            ias_mps: 65.0,
            in_combat: true,
            ..default()
        };
        synth.render_i16(&idle, &mut buf);
        synth.render_i16(&idle, &mut buf);
        let rms_idle = rms(&buf);

        // Ramp to full WEP high-speed flight
        let wep = AudioFlightState {
            master_gain: 0.85,
            throttle: 1.0,
            wep: true,
            ias_mps: 175.0,
            in_combat: true,
            ..default()
        };
        for _ in 0..8 {
            synth.render_i16(&wep, &mut buf);
        }
        let rms_wep = rms(&buf);
        assert!(rms_idle > 0.02, "Idle engine must produce audible signal (rms={rms_idle})");
        assert!(
            rms_wep > rms_idle * 1.35,
            "Full WEP engine ({rms_wep:.4}) must roar noticeably louder than idle ({rms_idle:.4})"
        );

        // Muting smoothly silences output cleanly
        let muted = AudioFlightState {
            muted: true,
            ..wep
        };
        for _ in 0..8 {
            synth.render_i16(&muted, &mut buf);
        }
        let rms_muted = rms(&buf);
        assert!(rms_muted < 0.002, "Muted synth must decay to silence (rms={rms_muted})");
    }

    #[test]
    fn multi_caliber_gunshots_and_explosions_render_distinct_punchy_waveforms() {
        let silent_bg = AudioFlightState {
            master_gain: 0.9,
            throttle: 0.0,
            ias_mps: 0.0,
            engine_alive: false,
            in_combat: true,
            ..default()
        };

        let mut energies = Vec::new();
        for &cal in &[7.7_f32, 12.7, 20.0, 30.0] {
            let mut s = AudioSynth::new();
            let mut warmup = vec![0i16; 2048 * 2];
            s.render_i16(&silent_bg, &mut warmup);
            s.trigger(SoundEvent::Gunshot {
                caliber_mm: cal,
                pan: 0.0,
                gain: 0.9,
                is_player: true,
            });
            let mut out = vec![0i16; 4096 * 2];
            s.render_i16(&silent_bg, &mut out);
            let e = rms(&out);
            assert!(e > 0.03, "{cal}mm gunshot must produce strong audible impulse (rms={e})");
            energies.push(e);
        }
        // Heavier 30mm cannon carries significantly more sustained acoustic energy than 7.7mm MG!
        assert!(
            energies[3] > energies[0] * 1.45,
            "30mm cannon ({:.4}) should boom much harder than 7.7mm MG ({:.4})",
            energies[3],
            energies[0]
        );

        // Verify radial vs V12 engine classification on iconic fighters
        assert_eq!(EngineKind::for_plane("F4U-4 Corsair"), EngineKind::Radial);
        assert_eq!(EngineKind::for_plane("A6M3 Zero"), EngineKind::Radial);
        assert_eq!(EngineKind::for_plane("Fw 190 A-5"), EngineKind::Radial);
        assert_eq!(EngineKind::for_plane("Spitfire F Mk IXc"), EngineKind::V12Inline);
        assert_eq!(EngineKind::for_plane("Bf 109 G-6"), EngineKind::V12Inline);
        assert_eq!(EngineKind::for_plane("P-51H-5-NA"), EngineKind::V12Inline);
    }
}
