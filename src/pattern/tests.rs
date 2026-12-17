use super::*;
use crate::control::Performance;

fn fixture() -> Project {
    let mut p = crate::testing::ensemble();
    // Room for the long patterns below.
    p.beats = 96.;
    p.layers.truncate(2);
    for (layer, id) in p.layers.iter_mut().zip(["pad", "line"]) {
        layer.id = id.into();
        layer.voice = "poly".into();
        layer.synth = crate::model::Synth::for_voice("poly");
        layer.notes.clear();
    }
    p.validate().unwrap();
    p
}

fn note(beat: f64, len: f64, key: u8) -> Note {
    Note {
        beat,
        len,
        key,
        vel: 80,
    }
}

fn write(p: &mut Project, fields: Value) -> Result<(), String> {
    let mut spec = json!({"layer":"line","start":0,"end":6,"step":1});
    for (name, value) in fields.as_object().unwrap() {
        spec[name] = value.clone();
    }
    apply(p, serde_json::from_value(spec).map_err(|e| e.to_string())?)?;
    p.validate()
}

fn print(fields: Value) -> Vec<Note> {
    let mut p = fixture();
    write(&mut p, fields).unwrap();
    p.layers.pop().unwrap().notes
}

fn keys(notes: &[Note]) -> Vec<u8> {
    notes.iter().map(|n| n.key).collect()
}

#[test]
fn endpoints_custom_and_register_are_literal() {
    for (order, expected) in [
        (json!("played"), [67, 60, 64, 67, 60, 64]),
        (json!("up"), [60, 64, 67, 60, 64, 67]),
        (json!("down"), [67, 64, 60, 67, 64, 60]),
        (json!("up_down"), [60, 64, 67, 64, 60, 64]),
        (json!("down_up"), [67, 64, 60, 64, 67, 64]),
        (json!([2, 1, 2, 0]), [64, 60, 64, 67, 64, 60]),
    ] {
        assert_eq!(
            keys(&print(json!({"chord":[67,60,64],"order":order}))),
            expected
        );
    }
    // The doubled octave at 72 is one key, not a second attack.
    assert_eq!(
        keys(&print(
            json!({"chord":[60,72,67],"octaves":2,"range":[65,79]})
        )),
        [72, 67, 79, 72, 67, 79]
    );
    assert_eq!(
        keys(&print(
            json!({"chord":[0,124,127],"octave":-1,"order":"up_down"})
        )),
        [112, 115, 112, 115, 112, 115]
    );
    assert_eq!(
        keys(&print(json!({"chord":[127],"octaves":4,"order":"down_up"}))),
        [127; 6]
    );
}

#[test]
fn held_sweep_preserves_played_ties_and_follows_actual_pitch_through_changes() {
    let mut p = fixture();
    p.layers[0].notes = vec![
        note(2., 2., 40),
        note(2., 2., 52),
        note(0., 3., 67),
        note(0., 4., 64),
        note(0., 2., 60),
        note(3., 1., 68),
        note(5., 1., 64),
        note(5., 1., 66),
    ];
    let pad = p.layers[0].clone();
    let mut played = p.clone();
    write(&mut played, json!({"held":"pad","end":2})).unwrap();
    assert_eq!(keys(&played.layers[1].notes), [67, 64]);
    write(&mut p, json!({"held":"pad","order":"up"})).unwrap();
    // At 2 the anchor is 64, not its old index; at 3 choose 68 near lost 67.
    // Beat 4 is a rest; the next chord comes back near 68, not at its bottom.
    assert_eq!(keys(&p.layers[1].notes), [60, 64, 67, 68, 66]);
    assert_eq!(p.layers[1].notes.last().unwrap().beat, 5.);
    assert_eq!(p.layers[0], pad);
}

#[test]
fn missing_custom_index_late_in_a_phrase_is_not_wrapped_or_partly_written() {
    let mut p = fixture();
    p.layers[0].notes = vec![note(0., 6., 65), note(0., 3., 72)];
    let original = p.clone();
    let err = write(&mut p, json!({"held":"pad","order":[1,0]})).unwrap_err();
    assert!(err.contains("beat 3"), "{err}");
    assert_eq!(p, original);
}

#[test]
fn tied_pedal_is_not_chopped_by_other_changes_and_sub_tick_gaps_do_not_bridge() {
    let mut p = fixture();
    p.layers[0].notes = vec![
        note(0., 0.377, 60),
        note(0.377, 1.623, 60),
        note(0.23, 0.6, 72),
        note(1.2, 0.03, 76),
        note(2.0001, 1.4998, 60),
        note(3.5001, 1., 60),
        note(5., 0.0015, 60),
    ];
    p.validate().unwrap();
    write(&mut p, json!({"held":"pad","gate":1})).unwrap();
    let out = &p.layers[1].notes;
    // No invented hit at 2 or a zero-tick note at 5. Clip *inward*, even
    // where ordinary MIDI quantization would lose the gap around beat 3.5.
    assert_eq!(out.len(), 4);
    assert_eq!(out[0], note(0., 1., 60));
    assert_eq!(out[1], note(1., 1., 60));
    assert_eq!(out[2], note(3., beats(1679) - 3., 60));
    assert_eq!(out[3], note(4., 0.5, 60));
}

#[test]
fn euclidean_mask_rotation_rests_and_ghosts_share_one_clock() {
    let base = json!({"chord":[60,67,64],"euclid":[3,8],"end":8,"rhythm":"Xxxxxxxx"});
    let line = print(base.clone());
    assert_eq!(
        line.iter()
            .map(|n| (n.beat, n.key, n.vel))
            .collect::<Vec<_>>(),
        [(0., 60, 104), (3., 67, 80), (6., 64, 80)]
    );
    let mut rotated = base;
    rotated["rotate"] = json!(1);
    assert_eq!(
        print(rotated).iter().map(|n| n.beat).collect::<Vec<_>>(),
        [2., 5., 7.]
    );
    let line = print(json!({"chord":[60,67,64],"rhythm":"X.x","omit":1}));
    assert_eq!(keys(&line), [60, 64]); // . waits, omitted x consumes 67
    assert!(line.iter().all(|n| n.vel == 104));
    assert!(print(json!({"key":60,"euclid":[0,8]})).is_empty());
}

#[test]
fn prefix_replay_matches_one_print_for_pitch_velocity_and_omission() {
    let mut spec = json!({"chord":[67,60,64],"order":"down_up","step":0.125,
        "rhythm":"Xx.xxxx","omit":0.3,"vary":6,"seed":42});
    let all = print(spec.clone());
    assert_eq!(print(spec.clone()), all);
    for n in &all {
        if ((n.beat * 8.) as usize).is_multiple_of(7) {
            assert_eq!(n.vel, 104);
        } else {
            assert!((74..=86).contains(&n.vel));
        }
    }
    spec["seed"] = json!(43);
    assert_ne!(print(spec.clone()), all);
    spec["seed"] = json!(42);
    spec["start"] = json!(2.0625);
    spec["phase"] = json!("continue");
    assert_eq!(
        print(spec.clone()),
        all.into_iter()
            .filter(|n| n.beat >= 2.0625)
            .collect::<Vec<_>>()
    );
    spec["phase"] = json!("reset");
    let reset = print(spec);
    assert_eq!(
        (reset[0].beat, reset[0].key, reset[0].vel),
        (2.0625, 67, 104)
    );
}

#[test]
fn gate_rounds_half_ticks_up_but_not_a_shorter_gate() {
    for (gate, expected) in [(0.35, 32), (0.35 - 1e-10, 31), (0.35 + 1e-10, 32)] {
        let notes = print(json!({"key":60,"step":0.1875,"gate":gate,"end":0.375}));
        assert_eq!(notes.len(), 2);
        for n in notes {
            assert_eq!(tick(n.beat + n.len) - tick(n.beat), expected);
        }
    }
}

#[test]
fn triplets_do_not_drift_and_full_gate_respects_existing_mono_patch() {
    let mut p = fixture();
    let patch = Some(Performance {
        legato: true,
        ..Performance::default()
    });
    p.layers[1].performance = patch;
    write(
        &mut p,
        json!({"chord":[60,62],"step":1./3.,"gate":1,"end":80.25}),
    )
    .unwrap();
    let out = &p.layers[1].notes;
    assert_eq!(out.len(), 241);
    for (i, pair) in out.windows(2).enumerate() {
        assert_eq!(tick(pair[0].beat), i as u32 * 160);
        assert_eq!(pair[0].beat + pair[0].len, pair[1].beat);
    }
    assert_eq!(out[240], note(80., 0.25, 60));
    assert_eq!(p.layers[1].performance, patch);
}

#[test]
fn append_only_across_both_edges_and_refuse_attack_theft() {
    let mut p = fixture();
    let old = vec![note(3.5, 1., 65), note(0., 2., 64), note(2., 0.2, 66)];
    p.layers[1].notes.clone_from(&old);
    let spec = json!({"key":60,"start":1,"end":4,"gate":1});
    let mut mono = p.clone();
    mono.layers[1].performance = Some(Performance {
        legato: true,
        ..Performance::default()
    });
    assert!(write(&mut mono, spec.clone()).is_err());
    assert_eq!(mono.layers[1].notes, old);
    mono.layers[1].notes = vec![note(4., 1., 65)];
    assert!(write(&mut mono, spec.clone()).is_err());
    for key in [64, 65, 66] {
        assert!(write(&mut p, json!({"key":key,"start":1,"end":4,"gate":1})).is_err());
        assert_eq!(p.layers[1].notes, old);
    }
    write(&mut p, spec).unwrap();
    assert_eq!(p.layers[1].notes[..3], old);
    assert_eq!(p.layers[1].notes.len(), 6);
}

#[test]
fn reject_bad_controls_without_mutating_the_input() {
    let original = fixture();
    for fields in [
        json!({}),
        json!({"key":128}),
        json!({"key":60,"chord":[60]}),
        json!({"held":"line"}),
        json!({"held":"absent"}),
        json!({"key":60,"layer":"absent"}),
        json!({"chord":[]}),
        json!({"chord":[60,60]}),
        json!({"chord":[255]}),
        json!({"chord":[60,64],"order":[0,2]}),
        json!({"key":60,"order":[]}),
        json!({"key":60,"order":"random"}),
        json!({"key":60,"octave":4}),
        json!({"key":60,"octaves":2}),
        json!({"chord":[60],"octaves":0}),
        json!({"key":60,"range":[61,72]}),
        json!({"key":60,"range":[70,60]}),
        json!({"key":60,"range":[0,128]}),
        json!({"key":60,"vel":0}),
        json!({"key":60,"vary":13}),
        json!({"key":60,"vel":126,"vary":2}),
        json!({"key":60,"rhythm":"X","accent":80}),
        json!({"key":60,"omit":1.1}),
        json!({"key":60,"euclid":[1,0]}),
        json!({"key":60,"euclid":[3,2]}),
        json!({"key":60,"euclid":[3,129]}),
        json!({"key":60,"rotate":128}),
        json!({"key":60,"rhythm":"x "}),
        json!({"key":60,"rhythm":"x".repeat(129)}),
        json!({"key":60,"phase":"sync"}),
        json!({"key":60,"gate":1.01}),
        json!({"key":60,"gate":0.0001}),
        json!({"key":60,"step":0.0001}),
        json!({"key":60,"step":0}),
        json!({"key":60,"start":0.0001}),
        json!({"key":60,"end":1e99}),
        json!({"key":60,"start":6}),
        json!({"key":60,"start":30,"end":31,"step":1./480.,"phase":"continue"}),
    ] {
        let mut p = original.clone();
        assert!(write(&mut p, fields.clone()).is_err(), "{fields}");
        assert_eq!(p, original);
    }
}
