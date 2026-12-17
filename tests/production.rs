mod common;

use phyzome::{
    audio,
    model::{Note, Project},
};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn score(voice: &str) -> Project {
    let mut p = common::project("ensemble");
    p.layers.truncate(1);
    p.beats = 1.;
    p.bpm = 120.;
    let layer = &mut p.layers[0];
    layer.id = "probe".into();
    layer.voice = voice.into();
    layer.gain = 0.5;
    layer.pan = 0.;
    layer.space = 0.;
    layer.automation.clear();
    layer.notes = vec![Note {
        beat: 0.,
        len: 1.,
        key: 60,
        vel: 127,
    }];
    p
}

fn pcm(path: &Path) -> Vec<i32> {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..4], b"RIFF");
    let (samples, remainder) = bytes[44..].as_chunks::<3>();
    assert!(remainder.is_empty());
    samples
        .iter()
        .map(|b| i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8)
        .collect()
}

fn print_mix(project: &Project) -> Vec<i32> {
    let temp = tempfile::tempdir().unwrap();
    audio::render(project, temp.path()).unwrap();
    pcm(&temp.path().join("mix.wav"))
}

#[test]
fn bypass_nulls_with_poly_space_and_gain_can_open_from_zero() {
    let mut p = score("poly");
    p.layers[0].space = 0.7;
    let reference = print_mix(&p);
    assert!(reference.iter().any(|x| x.abs() > 10000));
    p.layers[0].lanes = serde_json::from_value(json!([
        {"param":"delay_send","points":[{"beat":0,"value":0}]},
        {"param":"delay_feedback","points":[{"beat":0,"value":0.85}]},
        {"param":"room_send","points":[{"beat":0,"value":0}]},
        {"param":"chorus_send","points":[{"beat":0,"value":0}]},
        {"param":"eq_db","points":[{"beat":0,"value":0}]},
        {"param":"eq_hz","points":[{"beat":0,"value":40},{"beat":1,"value":16000}]},
        {"param":"comp_mix","points":[{"beat":0,"value":0}]},
        {"param":"makeup_db","points":[{"beat":0,"value":12}]},
        {"param":"color","points":[{"beat":0,"value":0}]}
    ]))
    .unwrap();
    assert!(print_mix(&p) == reference);
    p.layers[0].lanes.clear();
    p.layers[0].gain = 0.;
    p.layers[0].gestures = serde_json::from_value(json!([{
        "id":"open","points":[{"beat":0,"value":0,"curve":"hold"},{"beat":0.25,"value":1}],
        "links":[{"param":"gain","from":0,"to":0.5}]
    }]))
    .unwrap();
    let moving = print_mix(&p);
    assert!(moving[..12000].iter().all(|&x| x == 0));
    assert!(moving[12400..] == reference[12400..]);
}

#[test]
fn sparse_echo_warns_even_between_taps_and_trim_preserves_the_pcm24_sum() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let mut p = score("kick");
    let layer = &mut p.layers[0];
    layer.gain = 2.;
    layer.pan = -1.;
    layer.notes[0].key = 36;
    layer.notes[0].len = 0.12;
    layer.lanes = serde_json::from_value(json!([
        {"param":"delay_send","points":[{"beat":0,"value":1}]},
        {"param":"delay_ms","points":[{"beat":0,"value":1500}]},
        {"param":"delay_feedback","points":[{"beat":0,"value":0.85}]}
    ]))
    .unwrap();
    let mut other = layer.clone();
    other.id = "other".into();
    other.lanes.clear();
    p.layers.push(other);
    fs::write(dir.join("song"), serde_json::to_vec(&p).unwrap()).unwrap();
    let out = common::phyzome(dir)
        .env("PHYZOME_METERS", "1")
        .args(["render", "song", "audio"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ok: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(ok["ok"], true);
    let meters: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(meters["common_trim_db"].as_f64().unwrap() < -1.);
    assert_eq!(meters["tail_risk"], true);
    let probe = &meters["stems"]["probe"];
    assert!(probe["last_2s_peak"].as_f64().unwrap() > 0.01);
    assert!(probe["fade_window_peak"].as_f64().unwrap() < 1e-8);
    assert_eq!(meters["stems"]["other"]["last_2s_peak"], 0.);
    let mix = pcm(&dir.join("audio/mix.wav"));
    let a = pcm(&dir.join("audio/stems/probe.wav"));
    let b = pcm(&dir.join("audio/stems/other.wav"));
    assert_eq!(mix.len(), 216000 * 2);
    assert_eq!((a.len(), b.len()), (mix.len(), mix.len()));
    for (i, &sample) in mix.iter().enumerate() {
        assert_eq!(sample, a[i] + b[i]);
        assert!(sample.abs() < 7_885_292);
    }
    assert!(print_mix(&p) == mix);
    // The next echo starts just beyond the file. Padding all stems exposes it.
    p.beats += 1.;
    let longer = print_mix(&p);
    assert!(longer[..mix.len()] == mix);
    assert!(longer[mix.len()..].iter().any(|x| x.abs() > 10000));
}
