use bevy::prelude::*;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::f32::consts::TAU;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub enum SoundEffect {
    Spawn,
    Select,
    Move,
    CaptureMelt,
    Check,
}

#[derive(Resource)]
pub struct SoundEngine {
    tx: Sender<SoundEffect>,
}

impl Default for SoundEngine {
    fn default() -> Self {
        Self::new()
    }
}

struct ActiveVoice {
    kind: SoundEffect,
    t: f32,
    duration: f32,
    phase1: f32,
    phase2: f32,
    noise_seed: u32,
}

impl SoundEngine {
    pub fn new() -> Self {
        let (tx, rx) = channel::<SoundEffect>();
        // Запускаем аудиопоток в отдельном OS-треде, чтобы cpal::Stream не требовал Send + Sync
        thread::spawn(move || {
            let _stream = start_synth_stream(rx);
            loop {
                thread::sleep(Duration::from_secs(60));
            }
        });
        Self { tx }
    }

    pub fn play(&self, effect: SoundEffect) {
        let _ = self.tx.send(effect);
    }
}

fn start_synth_stream(rx: Receiver<SoundEffect>) -> Option<cpal::Stream> {
    let host = cpal::default_host();
    let device = host.default_output_device()?;
    let supported = device.default_output_config().ok()?;
    let sample_rate = supported.sample_rate().0 as f32;
    let channels = supported.channels() as usize;
    let config: cpal::StreamConfig = supported.into();

    let mut voices: Vec<ActiveVoice> = Vec::new();
    let mut rng_state: u32 = 0x1234_5678;

    let stream = device.build_output_stream(
        &config,
        move |output: &mut [f32], _: &cpal::OutputCallbackInfo| {
            while let Ok(effect) = rx.try_recv() {
                rng_state = rng_state.wrapping_mul(1664525).wrapping_add(1013904223);
                let duration = match effect {
                    SoundEffect::Select => 0.14,
                    SoundEffect::Move => 0.32,
                    SoundEffect::Spawn => 0.75,
                    SoundEffect::CaptureMelt => 0.95,
                    SoundEffect::Check => 0.65,
                };
                voices.push(ActiveVoice {
                    kind: effect,
                    t: 0.0,
                    duration,
                    phase1: 0.0,
                    phase2: 0.0,
                    noise_seed: rng_state,
                });
            }

            let dt = 1.0 / sample_rate;
            for frame in output.chunks_mut(channels) {
                let mut mix = 0.0_f32;

                for v in &mut voices {
                    let progress = (v.t / v.duration).clamp(0.0, 1.0);
                    let sample = synthesize_voice_sample(v, progress, dt);
                    mix += sample;
                    v.t += dt;
                }

                voices.retain(|v| v.t < v.duration);

                let limited = (mix * 0.45).tanh();
                for ch in frame.iter_mut() {
                    *ch = limited;
                }
            }
        },
        |_| {},
        None,
    );

    match stream {
        Ok(s) => {
            let _ = s.play();
            Some(s)
        }
        Err(_) => None,
    }
}

fn synthesize_voice_sample(v: &mut ActiveVoice, progress: f32, dt: f32) -> f32 {
    v.noise_seed = v.noise_seed.wrapping_mul(1664525).wrapping_add(1013904223);
    let white_noise = ((v.noise_seed >> 9) as f32 / (u32::MAX >> 9) as f32) * 2.0 - 1.0;

    match v.kind {
        SoundEffect::Select => {
            let env = (1.0 - progress).powi(3);
            let freq = 680.0 + progress * 420.0;
            v.phase1 = (v.phase1 + freq * dt * TAU) % TAU;
            v.phase2 = (v.phase2 + freq * 2.41 * dt * TAU) % TAU;
            (v.phase1.sin() * 0.7 + v.phase2.sin() * 0.3) * env * 0.55
        }
        SoundEffect::Move => {
            let slide_env = (1.0 - (progress * 1.6).min(1.0)).powi(2);
            let tap_t = ((progress - 0.35).max(0.0) / 0.65).min(1.0);
            let tap_env = if progress > 0.35 {
                (1.0 - tap_t).powi(4)
            } else {
                0.0
            };

            let freq1 = 220.0 + progress * 190.0;
            let freq2 = 540.0 - tap_t * 160.0;
            v.phase1 = (v.phase1 + freq1 * dt * TAU) % TAU;
            v.phase2 = (v.phase2 + freq2 * dt * TAU) % TAU;

            let slide = (v.phase1.sin() * 0.6 + white_noise * 0.15) * slide_env * 0.35;
            let tap = (v.phase2.sin() + (v.phase2 * 2.75).sin() * 0.45) * tap_env * 0.65;
            slide + tap
        }
        SoundEffect::Spawn => {
            let env = (progress * 5.0).min(1.0) * (1.0 - progress).powi(2);
            let mod_freq = 14.0 + progress * 22.0;
            v.phase2 = (v.phase2 + mod_freq * dt * TAU) % TAU;
            let carrier_freq = 310.0 + progress * 340.0 + v.phase2.sin() * 55.0;
            v.phase1 = (v.phase1 + carrier_freq * dt * TAU) % TAU;
            v.phase1.sin() * env * 0.45
        }
        SoundEffect::CaptureMelt => {
            let env = (progress * 12.0).min(1.0) * (1.0 - progress).powf(1.6);
            let bubble_mod = 28.0 * (1.0 - progress * 0.75);
            v.phase2 = (v.phase2 + bubble_mod * dt * TAU) % TAU;

            let base_freq =
            440.0 * (1.0 - progress * 0.72) + 65.0 + v.phase2.sin() * 90.0 * (1.0 - progress);
            v.phase1 = (v.phase1 + base_freq * dt * TAU) % TAU;

            let suction = if progress > 0.65 {
                let st = (progress - 0.65) / 0.35;
                (st * 1800.0 * v.t * TAU).sin() * (1.0 - st) * 0.22
            } else {
                0.0
            };

            let liquid_body = v.phase1.sin() * 0.65
            + (v.phase1 * 1.98).sin() * 0.25
            + white_noise * 0.14 * (1.0 - progress);
            (liquid_body + suction) * env * 0.85
        }
        SoundEffect::Check => {
            let env = (progress * 20.0).min(1.0) * (1.0 - progress).powi(2);
            v.phase1 = (v.phase1 + 293.66 * dt * TAU) % TAU;
            v.phase2 = (v.phase2 + 297.50 * dt * TAU) % TAU;
            let overtone = (v.phase1 * 2.75).sin() * 0.35;
            (v.phase1.sin() * 0.5 + v.phase2.sin() * 0.5 + overtone) * env * 0.7
        }
    }
}
