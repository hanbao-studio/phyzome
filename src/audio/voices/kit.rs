//! Single-impact drums. A small bank of pitched modes and a separately
//! gated, filtered noise component; no delayed copies of the excitation.
use super::{DT, Layer, Noise, Note, Phase, RATE, Stereo, bandwidth, decay, smooth};
use crate::model::Drum;
use std::f32::consts::TAU;

// frequency ratio, level, decay rate in units of the patch length
type Mode = (f32, f32, f32);
const SKIN: [Mode; 5] = [
    (1., 0.99, 3.2),
    (2., 0.14, 8.),
    (3.06, 0.09, 11.),
    (5.2, 0.26, 23.),
    (14.8, 0.23, 43.),
];
const WOOD: [Mode; 5] = [
    (1., 0.72, 4.9),
    (1.68, 0.43, 6.8),
    (3.87, 0.27, 9.),
    (7.27, 0.47, 14.),
    (13.1, 0.38, 23.),
];
const METAL: [Mode; 5] = [
    (1.92, 0.34, 5.1),
    (2.75, 0.42, 4.),
    (4.39, 0.31, 5.9),
    (5.83, 0.37, 9.),
    (8.31, 0.24, 14.),
];

pub(super) fn patch(layer: &Layer) -> Drum {
    layer
        .drum
        .or_else(|| Drum::for_voice(&layer.voice))
        .unwrap()
}

pub(super) fn sound(
    audio: &mut [Stereo],
    cc: &[f32],
    layer: &Layer,
    note: &Note,
    gate: usize,
    seed: u64,
    drum: Drum,
) {
    let vel = note.vel as f32 / 127.;
    let pitch = 440. * ((note.key as f32 - 69. + drum.tune_semitones as f32) / 12.).exp2();
    let damp = drum.damping as f32;
    let strike = drum.strike as f32;
    let body = drum.body as f32;
    let length = (drum.decay_ms * RATE as f64 * 0.001).round() as usize;
    let (modes, gain, rise, high_pass) = match layer.voice.as_str() {
        "thump" => (SKIN, 0.96, 0.0014, 550.),
        "rim" => (WOOD, 0.76, 0.00095, 1050.),
        "tick" => (METAL, 0.55, 0.00078, 1850.),
        _ => unreachable!("validated kit voice"),
    };
    let hp = 1. - (-TAU * DT * high_pass).exp();
    let mut phases = [(); 5].map(|_| Phase::default());
    let mut noise = Noise(seed);
    let (mut low, mut wire, mut soft) = (0., 0., 0.);
    let release = (length / 3).min(RATE / 25);
    let stop = length.min(gate + release);
    for (i, frame) in audio.iter_mut().take(stop).enumerate() {
        let t = i as f32 * DT;
        let age = i as f32 / length as f32;
        let color = 0.51 * layer.tone as f32 + 0.36 * cc[i] + 0.13 * vel;
        let envelope = smooth(t / rise) * smooth((stop - i) as f32 / release as f32);
        let bend = match layer.voice.as_str() {
            "thump" => {
                pitch * (1. + 1.45 * decay(t, 52.))
                    + strike * (350. + 750. * color) * decay(t, 480.)
            }
            "rim" => pitch * (1. + 0.13 * strike * decay(t, 115.)),
            _ => pitch,
        };
        let mut hit = 0.;
        for (j, &(ratio, level, rate)) in modes.iter().enumerate() {
            let hz = ratio * if j < 3 { bend } else { pitch };
            let strength = if j < 3 { body } else { strike };
            let top = j as f32 / 4.;
            let shade = 1. + top * (1.21 * color - 1.06 * damp - 0.28);
            let ring = decay(age, rate * (0.70 + damp * (0.60 + top)));
            let wave = phases[j].step(hz.min(19_000.)).sin() * bandwidth(hz);
            hit += wave * level * strength * shade.max(0.05) * ring;
        }
        if drum.noise > 0. {
            let n = noise.next();
            low += hp * (n - low);
            let cutoff = 1500. + (1. - damp) * 5500. + color * 2300.;
            let lp = 1. - (-TAU * DT * cutoff).exp();
            wire += lp * (n - low - wire);
            soft += lp * (wire - soft);
            hit += 2.1 * drum.noise as f32 * soft * decay(age, 4. + 6. * damp);
        }
        let y = hit * envelope * gain * vel * (0.78 + 0.22 * vel);
        frame[0] += y;
        frame[1] += y;
    }
}
