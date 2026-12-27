//! Real-time UI automation for the game's slipstream and mechanical click.
//! Independent of aircraft speed, slow motion, music and external sound banks.
use super::{AudioEventQueue, SoundEvent, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Brush,
    Lift,
    Paper,
    Leaf,
    Dialog,
    Flip,
    Land,
    Tear,
    Fly,
    Stow,
    Launch,
    Withdraw,
    Reveal,
}

impl AudioEventQueue {
    pub(crate) fn motion(&mut self, cue: Cue) {
        self.pending.push(SoundEvent::UiMotion(cue));
    }
}

// A single voice per layer. Reversing a brush replaces it, and ten buttons
// settling at once still make just one impact.
#[derive(Default)]
pub(super) struct Bus {
    layers: [Option<Envelope>; 3],
}

struct Envelope {
    cue: Cue,
    age: f32,
    length: f32,
    peak: f32,
    gain: f32,
    start_hz: f32,
    end_hz: f32,
    low: f32,
    high: f32,
}

impl Bus {
    pub(super) fn start(&mut self, cue: Cue) {
        use Cue::*;
        // Layer, length in seconds, attack fraction, gain, wind filter sweep.
        let (lane, length, peak, gain, start_hz, end_hz) = match cue {
            Brush => (0, 0.142, 0.16, 0.042, 2200., 760.),
            Lift => (0, 0.083, 0.12, 0.027, 1000., 2200.),
            Dialog => (2, 0.13, 0.04, 0.063, 1700., 480.),
            Paper => (1, 0.218, 0.32, 0.085, 680., 1620.),
            Leaf => (1, 0.171, 0.24, 0.068, 2300., 930.),
            Flip => (1, 0.48, 0.51, 0.166, 225., 940.),
            Land => (2, 0.165, 0.022, 0.183, 740., 170.),
            Tear => (1, 0.49, 0.22, 0.105, 1200., 4150.),
            Fly => (1, 0.397, 0.53, 0.114, 550., 2050.),
            Stow => (2, 0.124, 0.035, 0.096, 1480., 390.),
            Launch => (1, 0.425, 0.64, 0.20, 270., 1350.),
            Withdraw => (1, 0.398, 0.24, 0.19, 1430., 235.),
            Reveal => (1, 0.26, 0.18, 0.103, 420., 820.),
        };
        self.layers[lane] = Some(Envelope {
            cue,
            age: 0.,
            length,
            peak,
            gain,
            start_hz,
            end_hz,
            low: 0.,
            high: 0.,
        });
    }

    pub(super) fn frame(&mut self, dt: f32, air: f32, detail: f32) -> f32 {
        let mut out = 0.;
        for slot in &mut self.layers {
            let Some(e) = slot else { continue };
            e.age += dt;
            if e.age >= e.length {
                *slot = None;
                continue;
            }
            let t = e.age / e.length;
            let level = (t / e.peak).min((1. - t) / (1. - e.peak));
            let hz = e.start_hz + (e.end_hz - e.start_hz) * t;
            let mut sample = super::slipstream(air, hz, &mut e.low, &mut e.high);
            match e.cue {
                Cue::Land | Cue::Stow | Cue::Dialog => {
                    let rate = match e.cue {
                        Cue::Land => 0.24,
                        Cue::Stow => 0.69,
                        _ => 0.86,
                    };
                    let a = e.age * rate;
                    sample += super::mechanical_click(a, t, a * 640., detail);
                }
                Cue::Tear => sample *= 0.69 + 0.31 * (TAU * (36. + 15. * t) * e.age).sin(),
                _ => {}
            }
            out += e.gain * level * sample;
        }
        out
    }
}
