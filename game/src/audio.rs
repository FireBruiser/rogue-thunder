//! Real-Time Procedural WWII Aviation Audio Engine (44.1 kHz Stereo PCM DSP).
//!
//! Streams low-latency stereo audio directly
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
use crate::wt_audio::{StereoClip, WtEngineProfile, WtGunBank, WtSoundBank};

#[path = "bgm.rs"]
pub(crate) mod bgm;
#[path = "motion_audio.rs"]
mod motion;
pub(crate) use motion::Cue;

fn slipstream(input: f32, hz: f32, low: &mut f32, high: &mut f32) -> f32 {
    *low += (TAU * hz / SAMPLE_RATE).clamp(0.02, 0.35) * (input - *low);
    *high += 0.015 * (*low - *high);
    *low - *high
}

fn mechanical_click(t: f32, frac: f32, phase: f32, noise: f32) -> f32 {
    let clank = if t < 0.025 {
        (phase * TAU).sin() * (1.0 - t / 0.025) * 0.8
    } else {
        0.0
    };
    clank + noise * (1.0 - frac).powi(2) * 0.30
}

pub const SAMPLE_RATE: f32 = 44_100.0;
const MAX_VOICES: usize = 48;
const MAX_QUEUED_EVENTS: usize = 96;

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

/// Discrete one-shot combat, flight, weather & UI audio events.
#[derive(Clone, Copy, Debug)]
pub enum SoundEvent {
    Gunshot {
        caliber_mm: f32,
        gun_bank: WtGunBank,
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
        cockpit: bool,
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
    OutOfAmmo,
    FlapsMove,
    GearToggle,
    BailoutEject,
    WaterSplash {
        pan: f32,
        gain: f32,
    },
    Thunder {
        pan: f32,
        gain: f32,
    },
    StallWarning,
    WepAlarm,
    RedoutBreath,
    EngineStart,
    EngineStop,
    UiMotion(Cue),
    UiClick,
    UiChoose,
    UiMenu,
    UiAirfield,
    VictoryFanfare,
    MedalAward,
    UnlockReward,
    DefeatWarn,
}

/// Continuous flight, weather & camera snapshot transferred from Bevy main thread to DSP thread.
#[derive(Clone, Copy, Debug)]
pub struct AudioFlightState {
    pub master_gain: f32,
    pub ui_gain: f32,
    /// Continuous own-engine and slipstream sounds, independent of warnings and guns.
    engine_gain: f32,
    /// None pauses the transport. A silent gain still advances the song.
    music_gain: Option<f32>,
    pub muted: bool,
    pub time_scale: f32,
    pub engine_kind: EngineKind,
    pub engine_profile: WtEngineProfile,
    pub throttle: f32,
    pub wep: bool,
    pub ias_mps: f32,
    pub g_load: f32,
    pub engine_integrity: f32,
    pub engine_alive: bool,
    pub on_fire: bool,
    pub in_combat: bool,
    pub in_hangar: bool,
    pub aoa_stall_frac: f32,
    pub dive_frac: f32,
    pub overload_frac: f32,
    pub overheat_frac: f32,
    pub ground_roll_frac: f32,
    pub rain_intensity: f32,
    pub snow_intensity: f32,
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
            ui_gain: 0.0,
            engine_gain: 1.0,
            music_gain: None,
            muted: false,
            time_scale: 1.0,
            engine_kind: EngineKind::V12Inline,
            engine_profile: WtEngineProfile::MustangV12,
            throttle: 0.5,
            wep: false,
            ias_mps: 100.0,
            g_load: 1.0,
            engine_integrity: 1.0,
            engine_alive: true,
            on_fire: false,
            in_combat: false,
            in_hangar: false,
            aoa_stall_frac: 0.0,
            dive_frac: 0.0,
            overload_frac: 0.0,
            overheat_frac: 0.0,
            ground_roll_frac: 0.0,
            rain_intensity: 0.0,
            snow_intensity: 0.0,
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
    new_track: Option<bgm::Stream>,
    theme_cue: Option<bgm::ThemeCue>,
    events: VecDeque<SoundEvent>,
    wt_bank: Option<Arc<WtSoundBank>>,
}

/// Bevy resource allowing any game system (`combat.rs`, `vfx.rs`, `wt_weather.rs`)
/// to push spatial gunshots, WT hits/kills, weather thunder, mechanical & UI cues!
#[derive(Resource, Default)]
pub struct AudioEventQueue {
    pub pending: Vec<SoundEvent>,
    pub muted: bool,
}

impl AudioEventQueue {
    pub fn push_gunshot(
        &mut self,
        caliber_mm: f32,
        gun_bank: WtGunBank,
        pan: f32,
        gain: f32,
        is_player: bool,
    ) {
        if gain > 0.015 {
            self.pending.push(SoundEvent::Gunshot {
                caliber_mm,
                gun_bank,
                pan: pan.clamp(-1.0, 1.0),
                gain: gain.clamp(0.0, 1.0),
                is_player,
            });
        }
    }

    pub fn push_hit_confirm(&mut self, critical: bool, kill: bool) {
        self.pending.push(SoundEvent::HitConfirm { critical, kill });
    }

    pub fn push_player_hit(&mut self, heavy: bool, cockpit: bool) {
        self.pending.push(SoundEvent::PlayerHit { heavy, cockpit });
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

    pub fn push_out_of_ammo(&mut self) {
        self.pending.push(SoundEvent::OutOfAmmo);
    }

    pub fn push_flaps(&mut self) {
        self.pending.push(SoundEvent::FlapsMove);
    }

    pub fn push_gear(&mut self) {
        self.pending.push(SoundEvent::GearToggle);
    }

    pub fn push_bailout(&mut self) {
        self.pending.push(SoundEvent::BailoutEject);
    }

    pub fn push_water_splash(&mut self, pan: f32, gain: f32) {
        if gain > 0.02 {
            self.pending.push(SoundEvent::WaterSplash {
                pan: pan.clamp(-1.0, 1.0),
                gain: gain.clamp(0.0, 1.0),
            });
        }
    }

    pub fn push_thunder(&mut self, pan: f32, gain: f32) {
        if gain > 0.02 {
            self.pending.push(SoundEvent::Thunder {
                pan: pan.clamp(-1.0, 1.0),
                gain: gain.clamp(0.0, 1.0),
            });
        }
    }

    pub fn push_stall_warning(&mut self) {
        self.pending.push(SoundEvent::StallWarning);
    }

    pub fn push_wep_alarm(&mut self) {
        self.pending.push(SoundEvent::WepAlarm);
    }

    pub fn push_redout_breath(&mut self) {
        self.pending.push(SoundEvent::RedoutBreath);
    }

    pub fn push_engine_start(&mut self) {
        self.pending.push(SoundEvent::EngineStart);
    }

    pub fn push_engine_stop(&mut self) {
        self.pending.push(SoundEvent::EngineStop);
    }

    pub fn push_ui_click(&mut self) {
        self.pending.push(SoundEvent::UiClick);
    }

    pub fn push_ui_choose(&mut self) {
        self.pending.push(SoundEvent::UiChoose);
    }

    pub fn push_ui_menu(&mut self) {
        self.pending.push(SoundEvent::UiMenu);
    }

    pub fn push_ui_airfield(&mut self) {
        self.pending.push(SoundEvent::UiAirfield);
    }

    pub fn push_victory(&mut self) {
        self.pending.push(SoundEvent::VictoryFanfare);
    }

    pub fn push_medal(&mut self) {
        self.pending.push(SoundEvent::MedalAward);
    }

    pub fn push_unlock_reward(&mut self) {
        self.pending.push(SoundEvent::UnlockReward);
    }

    pub fn push_defeat_warn(&mut self) {
        self.pending.push(SoundEvent::DefeatWarn);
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

struct SampleVoice {
    clip: Option<Arc<StereoClip>>,
    pos: f32,
    rate: f32,
    gain_l: f32,
    gain_r: f32,
    lp_l: f32,
    lp_r: f32,
    muffle: f32,
    ui_audio: bool,
}

impl Default for SampleVoice {
    fn default() -> Self {
        Self {
            clip: None,
            pos: 0.0,
            rate: 1.0,
            gain_l: 0.0,
            gain_r: 0.0,
            lp_l: 0.0,
            lp_r: 0.0,
            muffle: 1.0,
            ui_audio: false,
        }
    }
}

/// Real-time 44.1 kHz WWII aviation DSP & War Thunder FMOD sample engine.
pub struct AudioSynth {
    rng: u64,
    music: bgm::Mixer,
    motion: motion::Bus,
    wt_bank: Option<Arc<WtSoundBank>>,
    // Playhead positions (in frames) for seamless WT continuous audio loops
    wt_eng_pos: [f32; 4],
    wt_ab_pos: f32,
    wt_blade_pos: f32,
    wt_dead_pos: f32,
    wt_enemy_pos: f32,
    wt_fire_pos: f32,
    wt_wind_pos: f32,
    wt_dive_pos: f32,
    wt_stall_pos: f32,
    wt_overload_pos: f32,
    wt_overheat_pos: f32,
    wt_roll_pos: f32,
    wt_rain_pos: f32,
    wt_snow_pos: f32,
    wt_battle_pos: f32,
    wt_hangar_pos: f32,
    wt_rattle_pos: f32,
    sample_voices: Vec<SampleVoice>,
    next_sample_slot: usize,
    // Killstreak & hit/radio cooldowns
    sortie_kills: u32,
    voice_cooldown_samples: usize,
    hit_cooldown_samples: usize,
    // Smoothed continuous parameters
    smooth_master: f32,
    smooth_ui_master: f32,
    smooth_engine_gain: f32,
    smooth_rpm: f32,
    smooth_load: f32,
    smooth_ias: f32,
    smooth_buffet: f32,
    smooth_stall: f32,
    smooth_dive: f32,
    smooth_overload: f32,
    smooth_overheat: f32,
    smooth_roll: f32,
    smooth_rain: f32,
    smooth_snow: f32,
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
    // Polyphonic one-shot gun / hit / explosion fallback voices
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
            music: default(),
            motion: default(),
            wt_bank: None,
            wt_eng_pos: [0.0; 4],
            wt_ab_pos: 0.0,
            wt_blade_pos: 0.0,
            wt_dead_pos: 0.0,
            wt_enemy_pos: 0.0,
            wt_fire_pos: 0.0,
            wt_wind_pos: 0.0,
            wt_dive_pos: 0.0,
            wt_stall_pos: 0.0,
            wt_overload_pos: 0.0,
            wt_overheat_pos: 0.0,
            wt_roll_pos: 0.0,
            wt_rain_pos: 0.0,
            wt_snow_pos: 0.0,
            wt_battle_pos: 0.0,
            wt_hangar_pos: 0.0,
            wt_rattle_pos: 0.0,
            sample_voices: (0..MAX_VOICES).map(|_| SampleVoice::default()).collect(),
            next_sample_slot: 0,
            sortie_kills: 0,
            voice_cooldown_samples: 0,
            hit_cooldown_samples: 0,
            smooth_master: 0.0,
            smooth_ui_master: 0.0,
            smooth_engine_gain: 1.0,
            smooth_rpm: 0.65,
            smooth_load: 0.55,
            smooth_ias: 100.0,
            smooth_buffet: 0.0,
            smooth_stall: 0.0,
            smooth_dive: 0.0,
            smooth_overload: 0.0,
            smooth_overheat: 0.0,
            smooth_roll: 0.0,
            smooth_rain: 0.0,
            smooth_snow: 0.0,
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

    pub fn set_wt_bank(&mut self, bank: Arc<WtSoundBank>) {
        self.wt_bank = Some(bank);
    }

    fn spawn_sample_voice(
        &mut self,
        clip: Arc<StereoClip>,
        pan: f32,
        gain: f32,
        rate: f32,
        muffle: f32,
        ui_audio: bool,
    ) {
        let slot = self
            .sample_voices
            .iter()
            .position(|v| v.clip.is_none())
            .unwrap_or_else(|| {
                let s = self.next_sample_slot;
                self.next_sample_slot = (self.next_sample_slot + 1) % self.sample_voices.len();
                s
            });
        let (gl, gr) = Self::pan_gains(pan, gain);
        self.sample_voices[slot] = SampleVoice {
            clip: Some(clip),
            pos: 0.0,
            rate,
            gain_l: gl,
            gain_r: gr,
            lp_l: 0.0,
            lp_r: 0.0,
            muffle: muffle.clamp(0.08, 1.0),
            ui_audio,
        };
    }

    /// Spawn one polyphonic combat / flight / UI SFX voice (authentic War Thunder FMOD
    /// samples when loaded, with clean procedural fallback when running without WT banks).
    pub fn trigger(&mut self, event: SoundEvent) {
        if let SoundEvent::UiMotion(cue) = event {
            self.motion.start(cue);
            return;
        }
        let jitter = 1.0 + self.noise() * 0.055;
        let pick_idx = (self.rng >> 32) as usize;

        if matches!(event, SoundEvent::EngineStart) {
            self.sortie_kills = 0;
        }

        if let Some(bank) = self.wt_bank.clone() {
            match event {
                SoundEvent::UiMotion(_) => return,
                SoundEvent::Gunshot {
                    gun_bank,
                    pan,
                    gain,
                    is_player,
                    ..
                } => {
                    let list = &bank.guns[gun_bank.index()];
                    let clip = if !list.is_empty() {
                        Some(list[pick_idx % list.len()].clone())
                    } else if !bank.guns[0].is_empty() {
                        Some(bank.guns[0][0].clone())
                    } else {
                        None
                    };
                    if let Some(c) = clip {
                        let muffle = if is_player { 1.0 } else { 0.32 };
                        let g = if is_player { gain * 0.92 } else { gain * 0.72 };
                        self.spawn_sample_voice(c, pan, g, jitter, muffle, false);
                        return;
                    }
                }
                SoundEvent::HitConfirm { critical, kill } => {
                    // Authentic War Thunder Hit / Critical / Target Destroyed + Chinese Radio!
                    // NEVER fall through into procedural sine-wave beeps when WT audio is loaded.
                    if kill {
                        self.sortie_kills = self.sortie_kills.saturating_add(1);
                        if let Some(ref kill_clip) = bank.enemy_destroyed {
                            self.spawn_sample_voice(kill_clip.clone(), 0.0, 1.0, 1.0, 1.0, true);
                        }
                        if !bank.hit_critical.is_empty() {
                            let c = bank.hit_critical[pick_idx % bank.hit_critical.len()].clone();
                            self.spawn_sample_voice(c, 0.0, 0.62, 0.96, 1.0, true);
                        }
                        if !bank.air_explosions.is_empty() {
                            let c = bank.air_explosions[pick_idx % bank.air_explosions.len()].clone();
                            self.spawn_sample_voice(c, 0.0, 0.56, 1.0, 1.0, false);
                        }
                        if !bank.metal_debris.is_empty() {
                            let c = bank.metal_debris[pick_idx % bank.metal_debris.len()].clone();
                            let d_pan = self.noise() * 0.25;
                            self.spawn_sample_voice(c, d_pan, 0.54, jitter, 1.0, true);
                        }
                        if self.sortie_kills == 2 && !bank.voice_double_kill_zh.is_empty() {
                            let v = bank.voice_double_kill_zh
                                [pick_idx % bank.voice_double_kill_zh.len()]
                            .clone();
                            self.spawn_sample_voice(v, 0.0, 0.92, 1.0, 1.0, true);
                            self.voice_cooldown_samples = (SAMPLE_RATE * 3.5) as usize;
                        } else if self.sortie_kills >= 3 && !bank.voice_triple_kill_zh.is_empty() {
                            let v = bank.voice_triple_kill_zh
                                [pick_idx % bank.voice_triple_kill_zh.len()]
                            .clone();
                            self.spawn_sample_voice(v, 0.0, 0.92, 1.0, 1.0, true);
                            self.voice_cooldown_samples = (SAMPLE_RATE * 3.5) as usize;
                        }
                        return;
                    } else if critical {
                        if !bank.hit_critical.is_empty() {
                            let c = bank.hit_critical[pick_idx % bank.hit_critical.len()].clone();
                            let h_pan = self.noise() * 0.14;
                            self.spawn_sample_voice(c, h_pan, 0.88, jitter, 1.0, true);
                        }
                        if !bank.metal_debris.is_empty() {
                            let c = bank.metal_debris[pick_idx % bank.metal_debris.len()].clone();
                            let d_pan = self.noise() * 0.22;
                            self.spawn_sample_voice(c, d_pan, 0.62, jitter, 1.0, true);
                        }
                        if let Some(ref chime) = bank.kill_assist_chime {
                            self.spawn_sample_voice(chime.clone(), 0.0, 0.36, 1.0, 1.0, true);
                        }
                        if self.voice_cooldown_samples == 0 && !bank.voice_crit_zh.is_empty() {
                            let v = bank.voice_crit_zh[pick_idx % bank.voice_crit_zh.len()].clone();
                            self.spawn_sample_voice(v, 0.0, 0.86, 1.0, 1.0, true);
                            self.voice_cooldown_samples = (SAMPLE_RATE * 4.2) as usize;
                        }
                        return;
                    } else {
                        if self.hit_cooldown_samples == 0 && !bank.hit_normal.is_empty() {
                            let c = bank.hit_normal[pick_idx % bank.hit_normal.len()].clone();
                            let h_pan = self.noise() * 0.18;
                            self.spawn_sample_voice(
                                c,
                                h_pan,
                                0.78,
                                jitter,
                                1.0,
                                true,
                            );
                            self.hit_cooldown_samples = (SAMPLE_RATE * 0.048) as usize;
                        }
                        return;
                    }
                }
                SoundEvent::PlayerHit { heavy, cockpit } => {
                    let pan = self.noise() * 0.45;
                    let mut played = false;
                    if !bank.hit_inside.is_empty() {
                        let c = bank.hit_inside[pick_idx % bank.hit_inside.len()].clone();
                        let g = if heavy { 0.98 } else { 0.74 };
                        self.spawn_sample_voice(c, pan, g, jitter, 1.0, false);
                        played = true;
                    }
                    if cockpit && !bank.hit_glass.is_empty() {
                        let g = bank.hit_glass[pick_idx % bank.hit_glass.len()].clone();
                        self.spawn_sample_voice(g, pan * 0.5, 0.92, jitter, 1.0, false);
                        played = true;
                    }
                    if played {
                        return;
                    }
                }
                SoundEvent::Explosion { pan, gain, scale } => {
                    let mut played = false;
                    if !bank.explosions.is_empty() {
                        let c = bank.explosions[pick_idx % bank.explosions.len()].clone();
                        let rate = (1.06 - scale * 0.08).clamp(0.78, 1.08);
                        self.spawn_sample_voice(c, pan, (gain * 1.08).min(1.18), rate, 1.0, false);
                        played = true;
                    }
                    if !bank.air_explosions.is_empty() {
                        let c = bank.air_explosions[pick_idx % bank.air_explosions.len()].clone();
                        self.spawn_sample_voice(c, pan, gain * 0.62, jitter, 1.0, false);
                        played = true;
                    }
                    if scale >= 1.25 && !bank.crash.is_empty() {
                        let cr = bank.crash[pick_idx % bank.crash.len()].clone();
                        self.spawn_sample_voice(cr, pan, gain * 0.58, 1.0, 1.0, false);
                    }
                    if played {
                        return;
                    }
                }
                SoundEvent::FlybyCrack { pan, gain } => {
                    if !bank.flyby_crack.is_empty() {
                        let c = bank.flyby_crack[pick_idx % bank.flyby_crack.len()].clone();
                        self.spawn_sample_voice(c, pan, gain * 0.80, jitter, 1.0, false);
                        return;
                    }
                }
                SoundEvent::OverheatClick => {
                    if let Some(ref c) = bank.gun_overheat {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.72, 1.0, 1.0, true);
                        return;
                    }
                }
                SoundEvent::OutOfAmmo => {
                    if let Some(ref c) = bank.out_of_ammo {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.68, 1.0, 1.0, true);
                        return;
                    }
                }
                SoundEvent::FlapsMove => {
                    if !bank.flaps_fx.is_empty() {
                        let c = bank.flaps_fx[pick_idx % bank.flaps_fx.len()].clone();
                        self.spawn_sample_voice(c, 0.0, 0.58, jitter, 1.0, false);
                        return;
                    }
                }
                SoundEvent::GearToggle => {
                    if !bank.gear_fx.is_empty() {
                        let c = bank.gear_fx[pick_idx % bank.gear_fx.len()].clone();
                        self.spawn_sample_voice(c, 0.0, 0.66, jitter, 1.0, false);
                        return;
                    }
                }
                SoundEvent::BailoutEject => {
                    if !bank.eject.is_empty() {
                        let c = bank.eject[pick_idx % bank.eject.len()].clone();
                        self.spawn_sample_voice(c, 0.0, 0.88, 1.0, 1.0, false);
                        return;
                    }
                }
                SoundEvent::WaterSplash { pan, gain } => {
                    if !bank.water_splash.is_empty() {
                        let c = bank.water_splash[pick_idx % bank.water_splash.len()].clone();
                        self.spawn_sample_voice(c, pan, gain * 0.78, jitter, 1.0, false);
                        return;
                    }
                }
                SoundEvent::Thunder { pan, gain } => {
                    if !bank.thunder.is_empty() {
                        let c = bank.thunder[pick_idx % bank.thunder.len()].clone();
                        let t_rate = 0.95 + self.noise() * 0.08;
                        self.spawn_sample_voice(c, pan, gain * 0.90, t_rate, 1.0, false);
                        return;
                    }
                }
                SoundEvent::StallWarning => {
                    if let Some(ref c) = bank.stall_warning {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.78, 1.0, 1.0, true);
                        return;
                    }
                }
                SoundEvent::WepAlarm => {
                    if let Some(ref c) = bank.wep_alarm {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.62, 1.0, 1.0, true);
                        return;
                    }
                }
                SoundEvent::RedoutBreath => {
                    if !bank.redout_breath.is_empty() {
                        let c = bank.redout_breath[pick_idx % bank.redout_breath.len()].clone();
                        self.spawn_sample_voice(c, 0.0, 0.74, 1.0, 1.0, true);
                        return;
                    }
                }
                SoundEvent::EngineStart => {
                    if let Some(ref c) = bank.engine_start {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.76, 1.0, 1.0, false);
                        return;
                    }
                }
                SoundEvent::EngineStop => {
                    if let Some(ref c) = bank.engine_stop {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.80, 1.0, 1.0, false);
                        return;
                    }
                }
                SoundEvent::UiClick => {
                    if let Some(ref c) = bank.ui_click {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.62, 1.0, 1.0, true);
                        return;
                    }
                }
                SoundEvent::UiChoose => {
                    if let Some(ref c) = bank.ui_choose {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.66, 1.0, 1.0, true);
                        return;
                    }
                }
                SoundEvent::UiMenu => {
                    if let Some(ref c) = bank.ui_menu {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.64, 1.0, 1.0, true);
                        return;
                    }
                }
                SoundEvent::UiAirfield => {
                    if let Some(ref c) = bank.ui_airfield {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.22, 1.0, 1.0, true);
                        return;
                    }
                }
                SoundEvent::VictoryFanfare => {
                    if let Some(ref c) = bank.ui_victory {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.76, 1.0, 1.0, true);
                        return;
                    }
                }
                SoundEvent::MedalAward => {
                    if let Some(ref c) = bank.ui_medal {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.74, 1.0, 1.0, true);
                        return;
                    }
                }
                SoundEvent::UnlockReward => {
                    if let Some(ref c) = bank.ui_unlock {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.72, 1.0, 1.0, true);
                        return;
                    }
                }
                SoundEvent::DefeatWarn => {
                    if let Some(ref c) = bank.ui_defeat_warn {
                        self.spawn_sample_voice(c.clone(), 0.0, 0.74, 1.0, 1.0, true);
                        return;
                    }
                }
            }
        }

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

        let voice = match event {
            SoundEvent::Gunshot {
                caliber_mm,
                pan,
                gain,
                is_player,
                ..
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
            SoundEvent::PlayerHit { heavy, .. } => {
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
            SoundEvent::OverheatClick
            | SoundEvent::OutOfAmmo
            | SoundEvent::FlapsMove
            | SoundEvent::GearToggle
            | SoundEvent::BailoutEject => SoundVoice {
                active: true,
                age: 0.0,
                duration: 0.14,
                phase: 0.0,
                gain_l: 0.42,
                gain_r: 0.42,
                kind: VoiceKind::OverheatClick,
            },
            SoundEvent::WaterSplash { pan, gain } | SoundEvent::Thunder { pan, gain } => {
                let (gl, gr) = Self::pan_gains(pan, gain * 0.55);
                SoundVoice {
                    active: true,
                    age: 0.0,
                    duration: 0.45,
                    phase: 0.0,
                    gain_l: gl,
                    gain_r: gr,
                    kind: VoiceKind::Explosion {
                        scale: 0.7,
                        lp_state: 0.0,
                        lp2_state: 0.0,
                    },
                }
            }
            // Subtle silent fallback for WT-only voiceovers / UI cues when WT banks aren't installed
            SoundEvent::StallWarning
            | SoundEvent::WepAlarm
            | SoundEvent::RedoutBreath
            | SoundEvent::EngineStart
            | SoundEvent::EngineStop
            | SoundEvent::UiMotion(_)
            | SoundEvent::UiClick
            | SoundEvent::UiChoose
            | SoundEvent::UiMenu
            | SoundEvent::UiAirfield
            | SoundEvent::VictoryFanfare
            | SoundEvent::MedalAward
            | SoundEvent::UnlockReward
            | SoundEvent::DefeatWarn => return,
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
        let target_ui = if state.muted {
            0.0
        } else {
            state.ui_gain.max(state.master_gain).clamp(0.0, 1.0)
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
        let target_stall = if state.in_combat {
            ((state.aoa_stall_frac - 0.72) / 0.35).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let target_dive = if state.in_combat {
            state.dive_frac.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let target_overload = if state.in_combat {
            state.overload_frac.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let target_overheat = if state.in_combat && state.engine_alive {
            state.overheat_frac.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let target_roll = if state.in_combat {
            state.ground_roll_frac.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let target_rain = state.rain_intensity.clamp(0.0, 1.0);
        let target_snow = state.snow_intensity.clamp(0.0, 1.0);
        let target_ts = state.time_scale.clamp(0.22, 1.0);

        let is_radial = state.engine_kind == EngineKind::Radial;
        let enemy_radial = state.enemy_kind == EngineKind::Radial;
        let wt_bank = self.wt_bank.clone();

        for f in 0..frames {
            self.voice_cooldown_samples = self.voice_cooldown_samples.saturating_sub(1);
            self.hit_cooldown_samples = self.hit_cooldown_samples.saturating_sub(1);

            // Smooth continuous parameters (eliminates clicks / zipper noise)
            self.smooth_master += (target_master - self.smooth_master) * 0.0025;
            self.smooth_ui_master += (target_ui - self.smooth_ui_master) * 0.0030;
            self.smooth_engine_gain += (state.engine_gain - self.smooth_engine_gain) * 0.0006;
            self.smooth_rpm += (target_rpm - self.smooth_rpm) * 0.0008;
            self.smooth_load += (target_load - self.smooth_load) * 0.0012;
            self.smooth_ias += (state.ias_mps.clamp(0.0, 260.0) - self.smooth_ias) * 0.0010;
            self.smooth_buffet += (target_buffet - self.smooth_buffet) * 0.0015;
            self.smooth_stall += (target_stall - self.smooth_stall) * 0.0014;
            self.smooth_dive += (target_dive - self.smooth_dive) * 0.0012;
            self.smooth_overload += (target_overload - self.smooth_overload) * 0.0014;
            self.smooth_overheat += (target_overheat - self.smooth_overheat) * 0.0012;
            self.smooth_roll += (target_roll - self.smooth_roll) * 0.0020;
            self.smooth_rain += (target_rain - self.smooth_rain) * 0.0008;
            self.smooth_snow += (target_snow - self.smooth_snow) * 0.0008;
            self.smooth_time_scale += (target_ts - self.smooth_time_scale) * 0.0015;
            self.smooth_enemy_gain += (state.enemy_gain.clamp(0.0, 1.0) - self.smooth_enemy_gain) * 0.0018;
            self.smooth_enemy_pan += (state.enemy_pan.clamp(-1.0, 1.0) - self.smooth_enemy_pan) * 0.0020;
            self.smooth_enemy_doppler +=
                (state.enemy_doppler.clamp(0.65, 1.55) - self.smooth_enemy_doppler) * 0.0015;

            let n1 = self.noise();
            let n2 = self.noise();
            let ts = self.smooth_time_scale;
            let mut mix_l = 0.0_f32;
            let mut mix_r = 0.0_f32;
            let ui = self.motion.frame(dt, n1, n2);
            let mut ui_l = ui;
            let mut ui_r = ui;

            // ----------------------------------------------------------------
            // 1. PLAYER WWII PISTON ENGINE, PROP CHOP, WIND, FIRE & HANGAR
            //    (Authentic War Thunder FMOD banks when loaded; procedural DSP fallback!)
            // ----------------------------------------------------------------
            if let Some(ref bank) = wt_bank {
                // Damaged engine misfire sputter
                let mut sputter = 1.0_f32;
                if state.engine_alive && state.engine_integrity < 0.45 {
                    let severity = ((0.45 - state.engine_integrity) / 0.45).clamp(0.0, 1.0);
                    self.misfire_phase = (self.misfire_phase + (6.5 + severity * 5.0) * dt).fract();
                    if self.misfire_phase < 0.16 * severity {
                        sputter = 0.25;
                    }
                }

                if state.engine_alive {
                    // Crossfade smoothly across the 4 authentic War Thunder RPM bands (01..04)!
                    let band_f = ((self.smooth_rpm - 0.18) / 0.96).clamp(0.0, 1.0) * 3.0;
                    let b0 = (band_f.floor() as usize).min(2);
                    let b1 = (b0 + 1).min(3);
                    let frac = (band_f - b0 as f32).clamp(0.0, 1.0);
                    let w0 = (frac * std::f32::consts::FRAC_PI_2).cos();
                    let w1 = (frac * std::f32::consts::FRAC_PI_2).sin();

                    let rate0 = (0.86 + frac * 0.28) * ts;
                    let rate1 = (0.76 + frac * 0.28) * ts;
                    let eng_gain = (0.48 + 0.56 * self.smooth_load) * sputter;

                    if let Some(c0) = bank.engine_band(state.engine_profile, b0) {
                        self.wt_eng_pos[b0] = (self.wt_eng_pos[b0] + rate0).rem_euclid(c0.frames as f32);
                        let (l, r) = c0.sample_loop(self.wt_eng_pos[b0]);
                        mix_l += l * w0 * eng_gain;
                        mix_r += r * w0 * eng_gain;
                    }
                    if let Some(c1) = bank.engine_band(state.engine_profile, b1) {
                        self.wt_eng_pos[b1] = (self.wt_eng_pos[b1] + rate1).rem_euclid(c1.frames as f32);
                        let (l, r) = c1.sample_loop(self.wt_eng_pos[b1]);
                        mix_l += l * w1 * eng_gain;
                        mix_r += r * w1 * eng_gain;
                    }
                    if state.engine_profile.is_jet() {
                        // Authentic War Thunder Jet Afterburner roar (`afterburner_su_27_exterior` / `afterburner_loop`)!
                        if state.wep && state.in_combat {
                            let ab_clip = match state.engine_profile {
                                WtEngineProfile::FlankerJet => bank
                                    .afterburner_su27
                                    .as_ref()
                                    .or(bank.afterburner_loop.as_ref()),
                                WtEngineProfile::TyphoonJet => bank
                                    .afterburner_typhoon
                                    .as_ref()
                                    .or(bank.afterburner_loop.as_ref()),
                                _ => bank
                                    .afterburner_loop
                                    .as_ref()
                                    .or(bank.afterburner_su27.as_ref()),
                            };
                            if let Some(ab) = ab_clip {
                                self.wt_ab_pos = (self.wt_ab_pos + ts).rem_euclid(ab.frames as f32);
                                let (al, ar) = ab.sample_loop(self.wt_ab_pos);
                                mix_l += al * 0.72 * sputter;
                                mix_r += ar * 0.72 * sputter;
                            }
                        }
                    } else if let Some(ref blades) = bank.prop_blades {
                        // Authentic War Thunder spinning propeller blade-chop layer (props only)!
                        let b_rate = (0.72 + self.smooth_rpm * 0.58) * ts;
                        self.wt_blade_pos = (self.wt_blade_pos + b_rate).rem_euclid(blades.frames as f32);
                        let (bl, br) = blades.sample_loop(self.wt_blade_pos);
                        let bg = 0.24 + 0.28 * self.smooth_rpm;
                        mix_l += bl * bg;
                        mix_r += br * bg;
                    }
                } else if let Some(ref dead) = bank.prop_dead {
                    // Authentic War Thunder knocked-out windmilling prop!
                    let d_rate = (0.45 + (self.smooth_ias / 180.0).clamp(0.0, 0.9)) * ts;
                    self.wt_dead_pos = (self.wt_dead_pos + d_rate).rem_euclid(dead.frames as f32);
                    let (dl, dr) = dead.sample_loop(self.wt_dead_pos);
                    let dg = (self.smooth_ias / 120.0).clamp(0.0, 0.55);
                    mix_l += dl * dg;
                    mix_r += dr * dg;
                }

                // Authentic War Thunder slipstream wind rush!
                if let Some(ref wind) = bank.wind_loop {
                    let ias_frac = (self.smooth_ias / 160.0).clamp(0.0, 1.6);
                    let w_gain = (ias_frac * ias_frac) * 0.28 * if state.in_combat { 1.0 } else { 0.16 };
                    let w_rate = (0.78 + ias_frac * 0.42) * ts;
                    self.wt_wind_pos = (self.wt_wind_pos + w_rate).rem_euclid(wind.frames as f32);
                    let (wl, wr) = wind.sample_loop(self.wt_wind_pos);
                    mix_l += wl * w_gain;
                    mix_r += wr * w_gain;
                }

                // Authentic War Thunder high-speed dive slipstream howl!
                if self.smooth_dive > 0.015 {
                    if let Some(ref dive) = bank.dive_wind {
                        let d_rate = (0.85 + self.smooth_dive * 0.45) * ts;
                        self.wt_dive_pos = (self.wt_dive_pos + d_rate).rem_euclid(dive.frames as f32);
                        let (dl, dr) = dive.sample_loop(self.wt_dive_pos);
                        let dg = self.smooth_dive * 0.46;
                        mix_l += dl * dg;
                        mix_r += dr * dg;
                    }
                }

                // Attenuate the engine and wind only, before adding stall,
                // overload, enemy, damage and weapon sounds.
                mix_l *= self.smooth_engine_gain;
                mix_r *= self.smooth_engine_gain;

                // Authentic War Thunder approaching-stall wing shudder!
                if self.smooth_stall > 0.015 {
                    if let Some(ref stall) = bank.stall_loop {
                        self.wt_stall_pos = (self.wt_stall_pos + ts).rem_euclid(stall.frames as f32);
                        let (sl, sr) = stall.sample_loop(self.wt_stall_pos);
                        let sg = self.smooth_stall * 0.50;
                        mix_l += sl * sg;
                        mix_r += sr * sg;
                    }
                }

                // Authentic War Thunder high-G overload cockpit strain!
                if self.smooth_overload > 0.02 {
                    if let Some(ref ov) = bank.overload_loop {
                        self.wt_overload_pos = (self.wt_overload_pos + ts).rem_euclid(ov.frames as f32);
                        let (ol, or) = ov.sample_loop(self.wt_overload_pos);
                        let og = self.smooth_overload * 0.44;
                        mix_l += ol * og;
                        mix_r += or * og;
                    }
                }

                // Authentic War Thunder engine/oil WEP overheat sizzle!
                if self.smooth_overheat > 0.02 {
                    if let Some(ref oh) = bank.overheat_loop {
                        self.wt_overheat_pos = (self.wt_overheat_pos + ts).rem_euclid(oh.frames as f32);
                        let (hl, hr) = oh.sample_loop(self.wt_overheat_pos);
                        let hg = self.smooth_overheat * 0.34;
                        mix_l += hl * hg;
                        mix_r += hr * hg;
                    }
                }

                // Authentic War Thunder airfield grass/runway rolling gear rumble!
                if self.smooth_roll > 0.02 {
                    if let Some(ref roll) = bank.ground_roll {
                        let r_rate = (0.72 + self.smooth_roll * 0.52) * ts;
                        self.wt_roll_pos = (self.wt_roll_pos + r_rate).rem_euclid(roll.frames as f32);
                        let (rl, rr) = roll.sample_loop(self.wt_roll_pos);
                        let rg = self.smooth_roll * 0.48;
                        mix_l += rl * rg;
                        mix_r += rr * rg;
                    }
                }

                // Authentic War Thunder cockpit rain & winter blizzard weather beds!
                if self.smooth_rain > 0.02 {
                    if let Some(ref rain) = bank.rain_loop {
                        self.wt_rain_pos = (self.wt_rain_pos + 1.0).rem_euclid(rain.frames as f32);
                        let (rl, rr) = rain.sample_loop(self.wt_rain_pos);
                        let rg = self.smooth_rain * 0.28;
                        mix_l += rl * rg;
                        mix_r += rr * rg;
                    }
                }
                if self.smooth_snow > 0.02 {
                    if let Some(ref snow) = bank.snow_loop {
                        self.wt_snow_pos = (self.wt_snow_pos + 1.0).rem_euclid(snow.frames as f32);
                        let (sl, sr) = snow.sample_loop(self.wt_snow_pos);
                        let sg = self.smooth_snow * 0.24;
                        mix_l += sl * sg;
                        mix_r += sr * sg;
                    }
                }

                // Authentic War Thunder distant WWII aerial battle ambience during active combat!
                if state.in_combat {
                    if let Some(ref bat) = bank.battle_amb {
                        self.wt_battle_pos = (self.wt_battle_pos + ts).rem_euclid(bat.frames as f32);
                        let (bl, br) = bat.sample_loop(self.wt_battle_pos);
                        mix_l += bl * 0.14;
                        mix_r += br * 0.14;
                    }
                }

                // Authentic War Thunder high-G cockpit airframe rattle & buffet!
                if self.smooth_buffet > 0.02 {
                    if let Some(ref rattle) = bank.airframe_rattle {
                        self.wt_rattle_pos = (self.wt_rattle_pos + ts).rem_euclid(rattle.frames as f32);
                        let (rl, rr) = rattle.sample_loop(self.wt_rattle_pos);
                        let rg = self.smooth_buffet * 0.42;
                        mix_l += rl * rg;
                        mix_r += rr * rg;
                    }
                }

                // Authentic War Thunder roaring fuel fire loop when aircraft is burning!
                if state.on_fire && state.in_combat {
                    if let Some(ref fire) = bank.engine_fire {
                        self.wt_fire_pos = (self.wt_fire_pos + ts).rem_euclid(fire.frames as f32);
                        let (fl, fr) = fire.sample_loop(self.wt_fire_pos);
                        mix_l += fl * 0.52;
                        mix_r += fr * 0.52;
                    }
                }

                // Authentic War Thunder Hangar airfield ambience!
                if state.in_hangar {
                    if let Some(ref amb) = bank.hangar_amb {
                        self.wt_hangar_pos = (self.wt_hangar_pos + 1.0).rem_euclid(amb.frames as f32);
                        let (al, ar) = amb.sample_loop(self.wt_hangar_pos);
                        mix_l += al * 0.38;
                        mix_r += ar * 0.38;
                    }
                }

                // Authentic War Thunder passing enemy 3D Doppler flyby (jet vs piston)!
                if self.smooth_enemy_gain > 0.005 {
                    let enemy_clip = if state.engine_profile.is_jet() {
                        bank.enemy_jet.as_ref().or(bank.enemy_piston.as_ref())
                    } else {
                        bank.enemy_piston.as_ref()
                    };
                    if let Some(ep) = enemy_clip {
                        let e_rate = self.smooth_enemy_doppler * ts;
                        self.wt_enemy_pos = (self.wt_enemy_pos + e_rate).rem_euclid(ep.frames as f32);
                        let (el, er) = ep.sample_loop(self.wt_enemy_pos);
                        let emono = (el + er) * 0.5;
                        let (eg_l, eg_r) = Self::pan_gains(self.smooth_enemy_pan, self.smooth_enemy_gain * 0.68);
                        mix_l += emono * eg_l;
                        mix_r += emono * eg_r;
                    }
                }
            } else {
                // Procedural fallback synthesizer (used in unit tests or when no local WT install exists).
                let base_fire_hz = if is_radial {
                    44.0 + self.smooth_rpm * 94.0
                } else {
                    58.0 + self.smooth_rpm * 118.0
                } * ts;
                self.eng_phase = (self.eng_phase + base_fire_hz * dt).fract();
                let th = self.eng_phase * TAU;

                let exhaust_pulse = ((self.eng_phase - 0.5) * 2.4).tanh();
                let cyl_raw = if is_radial {
                    (th * 0.5).sin() * 0.42
                        + th.sin() * 0.48
                        + (th * 2.0).sin() * 0.30
                        + (th * 3.0).sin() * 0.16
                        + exhaust_pulse * 0.28
                        + n1 * (0.14 * self.smooth_load)
                } else {
                    (th * 0.5).sin() * 0.28
                        + th.sin() * 0.46
                        + (th * 2.0).sin() * 0.38
                        + (th * 3.0).sin() * 0.24
                        + exhaust_pulse * 0.34
                        + n1 * (0.12 * self.smooth_load)
                };

                let mut sputter = 1.0_f32;
                if state.engine_alive && state.engine_integrity < 0.45 {
                    let severity = ((0.45 - state.engine_integrity) / 0.45).clamp(0.0, 1.0);
                    self.misfire_phase = (self.misfire_phase + (6.5 + severity * 5.0) * dt).fract();
                    if self.misfire_phase < 0.16 * severity {
                        sputter = 0.22;
                    }
                }

                let cutoff_hz = ((if is_radial { 195.0 } else { 235.0 }) + self.smooth_load * 440.0) * ts;
                let alpha_eng = (TAU * cutoff_hz * dt / (1.0 + TAU * cutoff_hz * dt)).clamp(0.008, 0.45);
                self.eng_lp1 += alpha_eng * (cyl_raw * sputter - self.eng_lp1);
                self.eng_lp2 += alpha_eng * (self.eng_lp1 - self.eng_lp2);
                let engine_body = self.eng_lp2 * (0.20 + 0.24 * self.smooth_load);

                let prop_hz = base_fire_hz * if is_radial { 0.44 } else { 0.34 };
                self.prop_phase = (self.prop_phase + prop_hz * dt).fract();
                let prop_mod = 0.55 + 0.45 * (self.prop_phase * TAU).sin();
                let prop_alpha = (TAU * (180.0 + self.smooth_rpm * 140.0) * dt).min(0.20);
                self.prop_lp += prop_alpha * (n2 - self.prop_lp);
                let prop_chop = self.prop_lp * prop_mod * (0.18 + 0.18 * self.smooth_rpm);

                let whine_hz = (980.0 + self.smooth_rpm * 960.0) * ts;
                self.whine_phase = (self.whine_phase + whine_hz * dt).fract();
                let whine_amt = ((self.smooth_load - 0.62) / 0.48).clamp(0.0, 1.0)
                    * if is_radial { 0.016 } else { 0.032 }
                    * if state.engine_alive { 1.0 } else { 0.0 };
                let supercharger = (self.whine_phase * TAU).sin() * whine_amt;

                let ias_frac = (self.smooth_ias / 165.0).clamp(0.0, 1.55);
                let wind_gain = (ias_frac * ias_frac) * 0.11 * if state.in_combat { 1.0 } else { 0.22 };
                let hz = 420.0 + ias_frac * 650.0;
                let wind_l = slipstream(n1, hz, &mut self.wind_lp_l, &mut self.wind_hp_l) * wind_gain;
                let wind_r = slipstream(n2, hz, &mut self.wind_lp_r, &mut self.wind_hp_r) * wind_gain;

                self.buffet_phase = (self.buffet_phase + (32.0 + self.smooth_buffet * 24.0) * dt).fract();
                let buffet = (self.buffet_phase * TAU).sin() * (0.6 + 0.4 * self.prop_lp) * self.smooth_buffet * 0.16;

                let eng_mix = (engine_body + prop_chop + supercharger) * 0.92;
                mix_l += (eng_mix + wind_l) * self.smooth_engine_gain + buffet * 0.92;
                mix_r += (eng_mix + wind_r) * self.smooth_engine_gain + buffet * 0.92;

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
            }

            // ----------------------------------------------------------------
            // 2. POLYPHONIC REAL WAR THUNDER ONE-SHOT SAMPLE VOICES
            // ----------------------------------------------------------------
            for sv in &mut self.sample_voices {
                let Some(ref clip) = sv.clip else {
                    continue;
                };
                if let Some((sl, sr)) = clip.sample_oneshot(sv.pos) {
                    sv.pos += if sv.ui_audio { sv.rate } else { sv.rate * ts };
                    let (ol, or) = if sv.muffle < 0.98 {
                        sv.lp_l += sv.muffle * (sl - sv.lp_l);
                        sv.lp_r += sv.muffle * (sr - sv.lp_r);
                        (sv.lp_l, sv.lp_r)
                    } else {
                        (sl, sr)
                    };
                    let mono_l = ol * 0.8 + or * 0.2;
                    let mono_r = or * 0.8 + ol * 0.2;
                    if sv.ui_audio {
                        ui_l += mono_l * sv.gain_l;
                        ui_r += mono_r * sv.gain_r;
                    } else {
                        mix_l += mono_l * sv.gain_l;
                        mix_r += mono_r * sv.gain_r;
                    }
                } else {
                    sv.clip = None;
                }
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
                        mechanical_click(t, frac, v.phase, vn)
                    }
                };

                mix_l += sample * v.gain_l;
                mix_r += sample * v.gain_r;
            }

            // Music follows real time, independent of the flight and replay buses.
            let [music_l, music_r] = self.music.frame(state.music_gain, state.muted);
            let out_l = ((mix_l * self.smooth_master + ui_l * self.smooth_ui_master + music_l) * 0.88).tanh();
            let out_r = ((mix_r * self.smooth_master + ui_r * self.smooth_ui_master + music_r) * 0.88).tanh();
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
                            synth.music.update(&mut guard);
                            if let Some(bank) = guard.wt_bank.take() {
                                synth.set_wt_bank(bank);
                            }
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
            new_track: None,
            theme_cue: None,
            events: VecDeque::with_capacity(MAX_QUEUED_EVENTS),
            wt_bank: None,
        }));
        // Never blast speakers during automated `--p0-probe` headless checks!
        let driver = if crate::p0_probe::enabled() {
            None
        } else {
            // Decode authentic War Thunder FMOD sound banks on a background thread (zero boot stall!).
            if let Some(wt_dir) = crate::wt_assets::detect_wt_game_dir() {
                let mb = Arc::clone(&mailbox);
                let _ = std::thread::Builder::new()
                    .name("wt-audio-loader".to_string())
                    .spawn(move || {
                        if let Some(bank) = crate::wt_audio::load_wt_sound_bank(&wt_dir) {
                            info!(
                                "Loaded War Thunder FMOD sound bank ({} authentic clips: engines, guns, hits, enemy_destroyed, Chinese radio, weather, UI).",
                                bank.loaded_clips
                            );
                            if let Ok(mut guard) = mb.lock() {
                                guard.wt_bank = Some(bank);
                            }
                        }
                    });
            }
            winmm_backend::AudioDriver::start(Arc::clone(&mailbox))
        };

        if driver.is_some() {
            app.add_plugins(bgm::BgmPlugin);
        }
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

#[derive(Default)]
struct AudioEdgeTracker {
    last_phase: Option<RunPhase>,
    last_menu_open: bool,
    last_plane_name: String,
    last_engine_alive: bool,
    stall_cd: f32,
    redout_cd: f32,
    wep_cd: f32,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_flight_audio(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    menu: Option<Res<GameMenu>>,
    run: Option<Res<RoguelikeRun>>,
    replay: Option<Res<DeathReplayState>>,
    weather: Option<Res<crate::wt_weather::WtWeatherState>>,
    music: Option<Res<bgm::Player>>,
    cut: Option<Res<crate::roguelike_ui::BattleCut>>,
    handle: Res<AudioEngineHandle>,
    mut queue: ResMut<AudioEventQueue>,
    mut tracker: Local<AudioEdgeTracker>,
    cam_q: Query<&Transform, With<ChaseCamera>>,
    player_q: Query<(&Transform, &Aircraft, Option<&DamageModel>), With<PlayerControlled>>,
    enemy_q: Query<(&Transform, &Aircraft, Option<&DamageModel>), With<AiControlled>>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.25);
    tracker.stall_cd = (tracker.stall_cd - dt).max(0.0);
    tracker.redout_cd = (tracker.redout_cd - dt).max(0.0);
    tracker.wep_cd = (tracker.wep_cd - dt).max(0.0);

    if keys.just_pressed(KeyCode::KeyM) {
        queue.muted = !queue.muted;
        if !queue.muted {
            queue.push_ui_click();
        }
    }

    let menu_open = menu.as_deref().is_some_and(|m| m.open);
    if menu_open != tracker.last_menu_open {
        tracker.last_menu_open = menu_open;
        queue.push_ui_menu();
    }

    // Trigger authentic War Thunder phase / victory / reward / hangar UI sound cues on transitions!
    let under_cover = cut.is_some_and(|c| c.pullback.is_some() || c.launching);
    if let Some(r) = run.as_deref().filter(|r| r.active && !under_cover) {
        match tracker.last_phase {
            None => {
                tracker.last_phase = Some(r.phase);
            }
            Some(prev) if prev != r.phase => {
                tracker.last_phase = Some(r.phase);
                match r.phase {
                    RunPhase::InCombat if prev == RunPhase::BossIntro => {}
                    RunPhase::BossIntro | RunPhase::InCombat => {
                        queue.push_engine_start();
                        queue.push_ui_airfield();
                    }
                    RunPhase::PostCombatReward => {
                        queue.push_victory();
                        queue.push_medal();
                    }
                    RunPhase::RunVictory => {
                        queue.push_victory();
                        queue.push_medal();
                    }
                    RunPhase::RepairHangar | RunPhase::BlackMarket => {
                        queue.push_unlock_reward();
                    }
                    RunPhase::Briefing
                    | RunPhase::RouteMap
                    | RunPhase::OpeningEvent
                    | RunPhase::RandomEvent
                    | RunPhase::Hangar => {
                        queue.push_ui_choose();
                    }
                    RunPhase::DeathReplay | RunPhase::RunDefeat => {
                        queue.push_defeat_warn();
                    }
                }
            }
            _ => {}
        }
    }

    let (in_combat, master_gain, time_scale) = match run.as_deref() {
        Some(r) if r.active => match r.phase {
            RunPhase::BossIntro | RunPhase::InCombat => (true, if menu_open { 0.0 } else { 0.85 }, 1.0),
            RunPhase::DeathReplay => {
                let slow = replay.as_deref().is_some_and(|dr| dr.is_slow_mo);
                (true, if menu_open { 0.0 } else { 0.78 }, if slow { 0.36 } else { 1.0 })
            }
            RunPhase::Briefing | RunPhase::Hangar => (false, if menu_open { 0.0 } else { 0.24 }, 1.0),
            _ => (false, if menu_open { 0.0 } else { 0.14 }, 1.0),
        },
        _ => (true, if menu_open { 0.0 } else { 0.85 }, 1.0),
    };

    let in_hangar = run
        .as_deref()
        .is_some_and(|r| r.active && matches!(r.phase, RunPhase::Hangar | RunPhase::Briefing | RunPhase::RouteMap));

    let (rain_intensity, snow_intensity) = weather
        .as_deref()
        .map(|w| (w.profile.rain_intensity, w.profile.snow_intensity))
        .unwrap_or((0.0, 0.0));

    let mut state = AudioFlightState {
        master_gain,
        ui_gain: 0.85,
        engine_gain: music.as_deref().map_or(1., bgm::Player::engine_gain),
        music_gain: music.as_deref().and_then(bgm::Player::gain),
        muted: queue.muted,
        time_scale,
        in_combat,
        in_hangar,
        rain_intensity,
        snow_intensity,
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
        if tracker.last_plane_name.is_empty() {
            tracker.last_plane_name = p_ac.spec.name.clone();
        } else if tracker.last_plane_name != p_ac.spec.name {
            tracker.last_plane_name = p_ac.spec.name.clone();
            queue.push_ui_choose();
        }
        state.engine_kind = EngineKind::for_plane(&p_ac.spec.name);
        state.engine_profile = WtEngineProfile::for_plane(&p_ac.spec.name);
        state.throttle = if in_combat { p_ac.throttle } else { 0.30 };
        state.wep = in_combat && p_ac.wep;
        state.ias_mps = if in_combat { p_ac.ias } else { 42.0 };
        state.g_load = p_ac.g_load;

        let stall_aoa = p_ac.spec.stall_aoa.abs().max(0.18);
        state.aoa_stall_frac = if in_combat && !p_ac.on_ground && p_ac.ias > 24.0 {
            (p_ac.alpha.abs() / stall_aoa).clamp(0.0, 1.4)
        } else {
            0.0
        };
        state.dive_frac = if in_combat && !p_ac.on_ground {
            ((p_ac.ias - 125.0) / 85.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        state.overload_frac = if in_combat {
            ((p_ac.g_load.abs() - 4.2) / 4.8)
                .clamp(0.0, 1.0)
                .max(p_ac.blackout)
                .max(p_ac.redout)
        } else {
            0.0
        };
        state.overheat_frac = if in_combat {
            ((p_ac.wep_heat - 0.72) / 0.28).clamp(0.0, 1.0)
        } else {
            0.0
        };
        state.ground_roll_frac = if in_combat && p_ac.on_ground {
            (p_ac.airspeed / 45.0).clamp(0.0, 1.0)
        } else {
            0.0
        };

        if let Some(dmg) = p_dmg {
            state.engine_integrity = dmg.integrity(AircraftPart::Engine);
            state.engine_alive = !dmg.is_destroyed(AircraftPart::Engine) && !dmg.is_out_of_action();
            state.on_fire = dmg.on_fire;
        }
        if tracker.last_engine_alive && !state.engine_alive && in_combat {
            queue.push_engine_stop();
        }
        tracker.last_engine_alive = state.engine_alive;

        // Authentic War Thunder flaps / gear actuators & flight warning alerts!
        if keys.just_pressed(KeyCode::KeyF) {
            queue.push_flaps();
        }
        if keys.just_pressed(KeyCode::KeyG) {
            queue.push_gear();
        }
        if in_combat {
            if state.aoa_stall_frac > 0.88 && tracker.stall_cd <= 0.0 {
                queue.push_stall_warning();
                tracker.stall_cd = 3.6;
            }
            if (p_ac.blackout > 0.35 || p_ac.redout > 0.30) && tracker.redout_cd <= 0.0 {
                queue.push_redout_breath();
                tracker.redout_cd = 2.6;
            }
            if p_ac.wep && p_ac.wep_heat > 0.86 && tracker.wep_cd <= 0.0 {
                queue.push_wep_alarm();
                tracker.wep_cd = 2.4;
            }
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
        // Page motion already acknowledges the input. Don't layer an
        // unrelated menu/selection sound over it in the same frame.
        let page_sound = queue.pending.iter().any(|ev| matches!(ev, SoundEvent::UiMotion(
            Cue::Flip | Cue::Paper | Cue::Leaf | Cue::Tear | Cue::Launch | Cue::Withdraw
        )));
        for ev in queue.pending.drain(..) {
            if page_sound && matches!(ev, SoundEvent::UiMenu | SoundEvent::UiChoose) {
                continue;
            }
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
    fn motion_cues_are_quiet_finite_and_use_the_ui_bus() {
        use Cue::*;
        let mut audio = AudioSynth::new();
        let mut state = AudioFlightState { master_gain: 0., ui_gain: 0.85, ..default() };
        let mut samples = vec![0i16; 2 * 24_000];
        for cue in [Brush, Lift, Paper, Leaf, Dialog, Flip, Land, Tear, Fly, Stow, Launch, Withdraw, Reveal] {
            audio.trigger(SoundEvent::UiMotion(cue));
            audio.render_i16(&state, &mut samples);
            let peak = samples.iter().map(|x| x.unsigned_abs()).max().unwrap();
            assert!((200..6000).contains(&peak), "{cue:?} peak {peak}");
            assert!(samples[44_100..].iter().all(|&s| s == 0));
        }
        state.muted = true;
        audio.render_i16(&state, &mut samples);
        audio.trigger(SoundEvent::UiMotion(Land));
        audio.render_i16(&state, &mut samples);
        assert!(samples.iter().all(|&s| s == 0));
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
                gun_bank: WtGunBank::for_gun("test", cal),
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

    #[test]
    fn wt_hit_and_kill_use_sample_voices_without_cheap_sine_beep() {
        let clip = Arc::new(StereoClip {
            samples: vec![0.4; 2048],
            frames: 1024,
        });
        let bank = Arc::new(WtSoundBank {
            engines: Default::default(),
            afterburner_loop: None,
            afterburner_su27: None,
            afterburner_typhoon: None,
            enemy_jet: None,
            prop_blades: None,
            prop_dead: None,
            enemy_piston: None,
            engine_fire: None,
            wind_loop: None,
            dive_wind: None,
            stall_loop: None,
            overload_loop: None,
            overheat_loop: None,
            ground_roll: None,
            rain_loop: None,
            snow_loop: None,
            battle_amb: None,
            hangar_amb: None,
            airframe_rattle: None,
            guns: std::array::from_fn(|_| Vec::new()),
            hit_normal: vec![clip.clone()],
            hit_critical: vec![clip.clone()],
            metal_debris: vec![clip.clone()],
            enemy_destroyed: Some(clip.clone()),
            kill_assist_chime: Some(clip.clone()),
            voice_crit_zh: vec![clip.clone()],
            voice_double_kill_zh: vec![clip.clone()],
            voice_triple_kill_zh: vec![clip.clone()],
            hit_inside: vec![clip.clone()],
            hit_glass: vec![clip.clone()],
            explosions: vec![clip.clone()],
            air_explosions: vec![clip.clone()],
            crash: vec![clip.clone()],
            water_splash: vec![clip.clone()],
            thunder: vec![clip.clone()],
            flyby_crack: vec![clip.clone()],
            flaps_fx: vec![clip.clone()],
            gear_fx: vec![clip.clone()],
            eject: vec![clip.clone()],
            engine_start: Some(clip.clone()),
            engine_stop: Some(clip.clone()),
            gun_overheat: Some(clip.clone()),
            out_of_ammo: Some(clip.clone()),
            stall_warning: Some(clip.clone()),
            redout_breath: vec![clip.clone()],
            wep_alarm: Some(clip.clone()),
            ui_click: Some(clip.clone()),
            ui_choose: Some(clip.clone()),
            ui_menu: Some(clip.clone()),
            ui_airfield: Some(clip.clone()),
            ui_victory: Some(clip.clone()),
            ui_medal: Some(clip.clone()),
            ui_unlock: Some(clip.clone()),
            ui_defeat_warn: Some(clip),
            loaded_clips: 40,
        });

        let mut synth = AudioSynth::new();
        synth.set_wt_bank(bank);
        synth.trigger(SoundEvent::HitConfirm {
            critical: false,
            kill: false,
        });
        synth.trigger(SoundEvent::HitConfirm {
            critical: true,
            kill: true,
        });

        // Must spawn WT sample voices and ZERO procedural sine-beep HitConfirm voices!
        assert!(
            synth.sample_voices.iter().any(|v| v.clip.is_some()),
            "WT hit/kill must trigger authentic WT sample voices"
        );
        assert!(
            synth.voices.iter().all(|v| !v.active),
            "WT hit/kill must NEVER fall through into cheap procedural sine-wave HitConfirm!"
        );
    }
}
