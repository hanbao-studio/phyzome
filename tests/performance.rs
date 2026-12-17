//! End-to-end measurements on the actual PCM words, including scheduling,
//! summing, DC filter, gain and the stem writer. No normalization between arms.
use phyzome::audio;
use phyzome::control::{Curve, Lane, Param, Performance, Point};
use phyzome::model::{Layer, Note, Project, Synth};
use std::f64::consts::TAU;

const BEAT: usize = 24_000;

fn note(beat: f64, len: f64, key: u8) -> Note {
    Note {
        beat,
        len,
        key,
        vel: 100,
    }
}

fn fixture(voice: &str, notes: Vec<Note>) -> Layer {
    let mut synth = Synth::for_voice(voice).unwrap();
    synth.lfo_depth = 0.;
    synth.attack_ms = 75.;
    synth.release_ms = 125.;
    synth.detune_cents = 0.;
    Layer {
        id: "solo".into(),
        voice: voice.into(),
        gain: 0.3,
        pan: 0.,
        width: 1.,
        bass_mono_hz: 0.,
        tone: 0.4,
        space: 0.,
        mute: false,
        synth: Some(synth),
        drum: None,
        performance: Some(Performance {
            stable: true,
            legato: true,
            drift: 0.,
            scoop: 0.,
            ..Performance::default()
        }),
        lanes: vec![],
        gestures: vec![],
        notes,
        automation: vec![],
    }
}

fn pcm(layer: &Layer, seed: u64) -> Vec<i32> {
    let project = Project {
        version: 1,
        title: "Join".into(),
        bpm: 120.,
        beats: 2.,
        seed,
        memory: None,
        layers: vec![layer.clone()],
    };
    let out = tempfile::tempdir().unwrap();
    audio::render(&project, out.path()).unwrap();
    let stem = std::fs::read(out.path().join("stems/solo.wav")).unwrap();
    let (chunks, remainder) = stem[44..].as_chunks::<6>();
    assert!(remainder.is_empty());
    let frames: Vec<_> = chunks
        .iter()
        .map(|b| i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8)
        .collect();
    assert!(frames.iter().any(|x| x.abs() > 10_000));
    frames
}

#[test]
fn touching_keys_carry_the_whole_voice_but_retrigger_is_another_attack() {
    let mut layer = fixture("velvet", vec![note(0., 2., 69)]);
    let p = layer.performance.as_mut().unwrap();
    p.sustain = 0.57;
    p.filter_octaves = -2.;
    p.filter_decay_ms = 800.;
    let held = pcm(&layer, 123);
    layer.notes = vec![note(0., 1., 69), note(1., 1., 69)];
    assert!(held == pcm(&layer, 123));
    layer.performance.as_mut().unwrap().legato = false;
    let struck = pcm(&layer, 123);
    assert!(held[..BEAT] == struck[..BEAT]);
    assert!(
        held[BEAT..]
            .iter()
            .zip(&struck[BEAT..])
            .any(|(a, b)| (a - b).abs() > 10_000)
    );
}

#[test]
fn latest_key_returns_to_held_key_even_for_unsorted_notes_and_ties() {
    let mut layer = fixture(
        "poly",
        vec![note(0.5, 0.5, 72), note(0., 2., 60), note(0.5, 0.25, 67)],
    );
    let nested = pcm(&layer, 1);
    layer.notes = vec![
        note(0., 0.5, 60),
        note(0.5, 0.25, 67),
        note(0.75, 0.25, 72),
        note(1., 1., 60),
    ];
    assert!(nested == pcm(&layer, 1));
    layer.notes = vec![note(0., 2., 60)];
    assert!(nested[BEAT / 2..BEAT] != pcm(&layer, 1)[BEAT / 2..BEAT]);
}

// Hann-weighted projection spanning 20 ms, well inside a 200 ms slide.
fn strength(samples: &[i32], center: usize, hz: f64) -> f64 {
    let (mut re, mut im) = (0., 0.);
    for (i, &x) in samples[center - 480..center + 480].iter().enumerate() {
        let w = 0.5 - 0.5 * (TAU * i as f64 / 960.).cos();
        let (sin, cos) = (TAU * hz * i as f64 / 48_000.).sin_cos();
        re += cos * w * f64::from(x);
        im += sin * w * f64::from(x);
    }
    re.hypot(im)
}

#[test]
fn zero_glide_joins_immediately_and_timed_glide_crosses_the_pitch_midpoint() {
    let mut layer = fixture("round", vec![note(0., 1., 69), note(1., 1., 81)]);
    layer.lanes.push(Lane {
        param: Param::CutoffHz,
        points: vec![Point {
            beat: 0.,
            value: 1100.,
            curve: Curve::Linear,
            c1: None,
            c2: None,
        }],
    });
    let instant = pcm(&layer, 32);
    layer.performance.as_mut().unwrap().glide_ms = 200.;
    let glide = pcm(&layer, 32);
    assert!(instant[..BEAT] == glide[..BEAT]);
    let mid = BEAT + 4800;
    let tritone = 440. * 2_f64.sqrt();
    assert!(strength(&instant, BEAT + 720, 880.) > 4. * strength(&instant, BEAT + 720, 440.));
    assert!(strength(&instant, mid, 880.) > 4. * strength(&instant, mid, tritone));
    for hz in [440., 880.] {
        assert!(strength(&glide, mid, tritone) > 4. * strength(&glide, mid, hz));
    }
    assert!(strength(&glide, BEAT + 11000, 880.) > 4. * strength(&glide, BEAT + 11000, tritone));
    // A connected voice shouldn't disappear through a long second attack.
    assert!(strength(&instant, BEAT + 720, 880.) > 0.5 * strength(&instant, mid, 880.));
    let edge = (instant[BEAT] - instant[BEAT - 1]).abs();
    let nearby = instant[BEAT + 144..BEAT + 960]
        .windows(2)
        .map(|x| (x[1] - x[0]).abs())
        .max()
        .unwrap();
    assert!(edge < 2 * nearby, "edge={edge}, nearby={nearby}");
}

#[test]
fn stable_identity_survives_a_one_sample_shift_but_not_a_seed_edit() {
    let mut layer = fixture("velvet", vec![note(0., 1., 76)]);
    let origin = pcm(&layer, 7);
    layer.notes[0].beat = 1. / BEAT as f64;
    let shifted = pcm(&layer, 7);
    assert!(origin[..origin.len() - 1] == shifted[1..]);
    assert!(shifted != pcm(&layer, 8));
    layer.performance.as_mut().unwrap().stable = false;
    assert!(shifted != pcm(&layer, 7));
}
