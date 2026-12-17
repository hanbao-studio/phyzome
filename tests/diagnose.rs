mod common;

use serde_json::{Value, json};
use std::{fs, os::unix::fs::symlink, path::Path};

fn run(dir: &Path, args: &[&str], ok: bool) -> Value {
    let out = common::phyzome(dir).args(args).output().unwrap();
    assert_eq!(
        out.status.success(),
        ok,
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

fn score(beats: u32, notes: Value) -> Value {
    json!({"version":1,"title":"Untitled","bpm":60,"beats":beats,"seed":7,
        "layers":[{"id":"bed","voice":"poly","gain":0.25,"pan":0,"tone":0.5,"space":0,
        "mute":false,"automation":[],"notes":notes}]})
}

fn save(dir: &Path, p: &Value) {
    fs::write(dir.join("p"), p.to_string()).unwrap();
}

/// A score that holds every case the window readings distinguish, built
/// here so no score file is needed. At 60 BPM a four-second window is four
/// beats. Windows 0 and 1: a kick on every beat and eighth-note hats (12
/// starts each). Window 2: the hats stop, the kick goes on (a pulse lost).
/// Window 3: the kick stops too, and a seven-note chord starts (7 starts,
/// after a window of only 4). Windows 4 to 6: the chord held, nothing
/// starts. Window 7: silence.
fn pulse_and_sustain() -> Value {
    let note =
        |beat: f64, len: f64, key: u8, vel: u8| json!({"beat":beat,"len":len,"key":key,"vel":vel});
    let layer = |id: &str, voice: &str, notes: Vec<Value>| {
        json!({"id":id,"voice":voice,"gain":0.3,"pan":0,"tone":0.5,"space":0,
               "mute":false,"automation":[],"notes":notes})
    };
    let kick = (0..12).map(|b| note(b as f64, 0.25, 36, 100)).collect();
    let hat = (0..16)
        .map(|i| note(i as f64 * 0.5, 0.125, 42, 70))
        .collect();
    let chord = [48, 52, 55, 59, 62, 65, 69]
        .into_iter()
        .map(|k| note(14., 14., k, 60))
        .collect();
    json!({"version":1,"title":"Untitled","bpm":60,"beats":32,"seed":7,
           "layers":[layer("kick","kick",kick), layer("hat","hat",hat), layer("pad","pad",chord)]})
}

#[test]
fn score_windows_distinguish_sustain_from_pulse_loss_without_audio() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    save(dir, &pulse_and_sustain());
    let result = run(dir, &["diagnose", "p"], true);
    for (i, starts, held, drop, state) in [
        (0_usize, 12, 0, false, "attacks"),
        // As many starts as before: no drop.
        (1, 12, 0, false, "attacks"),
        // The hats stop: half the starts or fewer, and a layer that kept a
        // pulse lost every attack.
        (2, 4, 0, true, "attacks"),
        // The kick stops, but after a thin window: no drop.
        (3, 7, 0, false, "attacks"),
        // Held notes and no starts: sustain, not a rest and not a drop.
        (4, 0, 7, false, "sustain"),
        (6, 0, 7, false, "sustain"),
        (7, 0, 0, false, "score_rest"),
    ] {
        let row = &result["windows"][i];
        assert_eq!(row["start_s"], (i * 4) as f64, "window {i}");
        assert_eq!(row["starts"], starts, "window {i}");
        assert_eq!(row["held"], held, "window {i}");
        assert_eq!(row["pulse_drop"], drop, "window {i}");
        assert_eq!(row["state"], state, "window {i}");
        if drop {
            assert_eq!(row["layers_losing_attacks"], json!(["hat"]), "window {i}");
        }
        assert!(row["audio"].is_null());
        assert!(row["rms_delta_db"].is_null());
    }
}

#[test]
fn computed_window_edges_do_not_leak_gates_or_sections() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let mut p = score(10, json!([{"beat":1.6,"len":3.2,"key":60,"vel":70}]));
    p["bpm"] = json!(72);
    let edge = 1.6_f64 + 3.2;
    p["memory"] = json!({"sections":[{"id":"first","start":0,"end":edge}]});
    save(d, &p);
    let report = run(d, &["diagnose", "p"], true);
    assert_eq!(report["windows"][0]["harmony"]["exit_classes"], json!([0]));
    let row = &report["windows"][1];
    assert_eq!(row["state"], "score_rest");
    assert_eq!(row["gate_coverage"], 0.);
    assert_eq!(row["sections"], json!([]));
    assert_eq!(row["harmony"]["carried_count"], 0);
    assert_eq!(row["harmony"]["entry_classes"], json!([]));
    assert_eq!(row["harmony"]["class_changes"], 0);

    p["layers"][0]["notes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"beat":edge,"len":4.8,"key":48,"vel":70}));
    save(d, &p);
    let report = run(d, &["diagnose", "p"], true);
    let row = &report["windows"][1];
    assert_eq!(row["starts"], 1);
    assert_eq!(row["held"], 1);
    assert_eq!(row["gate_coverage"], 1.);
    assert!(row["longest_rest_beats"].is_null());
    assert_eq!(row["harmony"]["entry_classes"], json!([0]));
    assert_eq!(row["harmony"]["entry_lowest_key"], 48);
    assert_eq!(row["harmony"]["pedal_candidate"]["key"], 48);
    assert_eq!(row["harmony"]["class_changes"], 0);
    assert_eq!(report["windows"][2]["state"], "score_rest");
}

#[test]
fn simultaneous_changes_are_grouped_but_a_real_sub_tick_gap_remains() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let mut p = score(
        4,
        json!([
            {"beat":0,"len":0.1,"key":60,"vel":70},
            {"beat":0.1,"len":0.2,"key":60,"vel":70},
            {"beat":0.3,"len":0.6,"key":62,"vel":70},
            {"beat":0.9,"len":3.1,"key":74,"vel":70}
        ]),
    );
    save(d, &p);
    let report = run(d, &["diagnose", "p"], true);
    let row = &report["windows"][0];
    assert_eq!(row["harmony"]["class_changes"], 1);
    assert!(row["longest_rest_beats"].is_null());
    assert_eq!(row["gate_coverage"], 1.);
    p["layers"][0]["notes"][3] = json!({"beat":0.9001,"len":3.0999,"key":74,"vel":70});
    save(d, &p);
    let report = run(d, &["diagnose", "p"], true);
    let row = &report["windows"][0];
    assert_eq!(row["harmony"]["class_changes"], 3);
    assert_eq!(row["longest_rest_beats"][1], 0.9001);
    assert!(row["gate_coverage"].as_f64().unwrap() < 1.);
}

#[test]
fn actual_gates_retrigger_and_carried_pedal_are_not_the_same() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let mut p = score(
        12,
        json!([
            {"beat":0,"len":8,"key":48,"vel":70},
            {"beat":0,"len":4,"key":55,"vel":66},
            {"beat":4,"len":4,"key":67,"vel":66},
            {"beat":8.5,"len":1,"key":61,"vel":66},
            {"beat":9,"len":0.5,"key":60,"vel":66}
        ]),
    );
    p["layers"].as_array_mut().unwrap().push(
        json!({"id":"kick","voice":"kick","gain":1,"pan":0,"tone":0.5,"space":0,
        "mute":false,"automation":[],"notes":[{"beat":0,"len":1,"key":49,"vel":80}]}),
    );
    save(d, &p);
    let result = run(d, &["diagnose", "p"], true);
    let rows = result["windows"].as_array().unwrap();
    assert_eq!(rows[0]["harmony"]["possible_semitone_clashes"], json!([]));
    let h = &rows[1]["harmony"];
    assert_eq!(h["common_at_boundary"], json!([0, 7]));
    assert_eq!(h["carried_count"], 1);
    assert_eq!(h["pedal_candidate"]["key"], 48);
    assert_eq!(h["reading"], "unchanged_pitch_classes");
    assert_eq!(h["thirds_above_lowest"], "neither_open");
    assert_eq!(
        rows[2]["harmony"]["possible_semitone_clashes"][0]["start_beat"],
        9.
    );
    assert_eq!(rows[2]["longest_rest_beats"], json!([9.5, 12.]));
    assert_eq!(rows[2]["gate_coverage"], 0.25);
}

#[test]
fn named_return_includes_a_missing_attack_transposition_and_velocity_change() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    save(
        d,
        &score(
            8,
            json!([
                {"beat":1.5,"len":0.5,"key":65,"vel":75},
                {"beat":0.5,"len":0.5,"key":60,"vel":80},
                {"beat":2.5,"len":0.5,"key":67,"vel":72}
            ]),
        ),
    );
    let edits = json!([
        {"op":"capture","id":"question","layer":"bed","start":0,"end":4},
        {"op":"section","section":{"id":"turn","start":4,"end":8}},
        {"op":"replay","id":"question","layer":"bed","start":4,"transpose":-5,"velocity_delta":4,"omit":[0]}
    ]);
    run(d, &["edit", "p", &edits.to_string()], true);
    let result = run(d, &["diagnose", "p"], true);
    assert_eq!(result["windows"][1]["sections"], json!(["turn"]));
    let matches = result["returns"]["matches"].as_array().unwrap();
    assert!(
        matches
            .iter()
            .any(|m| m["kind"] == "exact" && m["start_beat"] == 0.)
    );
    let answer = matches.iter().find(|m| m["start_beat"] == 4.).unwrap();
    assert_eq!(answer["kind"], "variant");
    assert_eq!(answer["omitted_index"], 0);
    assert_eq!(answer["transpose"], -5);
    assert_eq!(answer["velocity_delta"], 4);
    run(
        d,
        &[
            "edit",
            "p",
            r#"{"op":"insert","layer":"bed","note":{"beat":3.9,"len":0.25,"key":30,"vel":70}}"#,
        ],
        true,
    );
    assert_eq!(
        run(d, &["diagnose", "p"], true)["returns"]["matches"],
        json!([])
    );
}

// Independent canonical PCM24 fixture: four-second blocks, including tail.
fn wav(blocks: &[[i32; 2]]) -> Vec<u8> {
    let size = blocks.len() as u32 * 4 * 48000 * 6;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((size + 36).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    bytes.extend(48000u32.to_le_bytes());
    bytes.extend(288000u32.to_le_bytes());
    bytes.extend(b"\x06\0\x18\0data");
    bytes.extend(size.to_le_bytes());
    for [l, r] in blocks {
        let frame = [&l.to_le_bytes()[..3], &r.to_le_bytes()[..3]].concat();
        bytes.extend(frame.repeat(4 * 48000));
    }
    bytes
}

#[test]
fn measured_drop_exact_pcm_polarity_silence_and_tail_exclusion() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let mut p = score(12, json!([{"beat":0,"len":12,"key":50,"vel":70}]));
    let hits: Vec<_> = (0..8)
        .map(|i| json!({"beat":i as f64/2.,"len":0.25,"key":36,"vel":70}))
        .collect();
    p["layers"].as_array_mut().unwrap().push(
        json!({"id":"beat","voice":"thump","gain":0.5,"pan":0,"tone":0.5,"space":0,
        "mute":false,"automation":[],"notes":hits}),
    );
    save(d, &p);
    let q = 1 << 21;
    fs::write(
        d.join("mix"),
        wav(&[[q, q], [q / 2, -q / 2], [0, 0], [q * 3, q * 3]]),
    )
    .unwrap();
    let result = run(d, &["diagnose", "p", "mix"], true);
    let rows = result["windows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert!((rows[0]["audio"]["rms_dbfs"].as_f64().unwrap() + 12.0412).abs() < 0.0001);
    assert_eq!(rows[0]["audio"]["fold_power_ratio"], 1.);
    assert_eq!(rows[1]["audio"]["correlation"], -1.);
    assert_eq!(rows[1]["audio"]["fold_power_ratio"], 0.);
    assert!(rows[1]["audio"]["low_side_fraction"].as_f64().unwrap() > 0.99);
    assert!((rows[1]["rms_delta_db"].as_f64().unwrap() + 6.0206).abs() < 0.0001);
    assert!(
        rows[1]["review"]
            .as_array()
            .unwrap()
            .contains(&json!("pulse_energy_dip"))
    );
    assert_eq!(rows[1]["layers_losing_attacks"], json!(["beat"]));
    assert!(rows[2]["audio"]["correlation"].is_null());
    assert!(rows[2]["audio"]["rms_dbfs"].is_null());
    assert!(
        rows[2]["review"]
            .as_array()
            .unwrap()
            .contains(&json!("silent_with_gates"))
    );
    assert!(
        result["audio_alignment"]
            .as_str()
            .unwrap()
            .contains("assumed")
    );
}

#[test]
fn thick_sustained_chord_is_not_a_lost_pulse_and_brightness_is_measured() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let notes: Vec<_> = (0..8)
        .map(|i| json!({"beat":0,"len":8,"key":36+i*5,"vel":72}))
        .collect();
    save(d, &score(8, json!(notes)));
    let mut bytes = wav(&[[1 << 21, 0], [1 << 20, 0], [0, 0]]);
    // Second block: alternating polarity on the left, silent right.
    for frame in bytes[44 + 4 * 48000 * 6..44 + 8 * 48000 * 6]
        .as_chunks_mut::<12>()
        .0
    {
        frame[..3].copy_from_slice(&(-(1_i32 << 20)).to_le_bytes()[..3]);
    }
    fs::write(d.join("mix"), bytes).unwrap();
    let result = run(d, &["diagnose", "p", "mix"], true);
    let first = &result["windows"][0]["audio"];
    let second = &result["windows"][1];
    assert_eq!(second["state"], "sustain");
    assert_eq!(second["pulse_drop"], false);
    assert!(second["audio"]["correlation"].is_null());
    assert_eq!(second["audio"]["balance"], -1.);
    assert_eq!(second["audio"]["fold_power_ratio"], 0.5);
    assert!(
        second["audio"]["high_to_full_db"].as_f64().unwrap()
            > first["high_to_full_db"].as_f64().unwrap() + 20.
    );
}

#[test]
fn rejects_duration_format_and_link_mismatches() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    save(d, &score(4, json!([])));
    let bad = || run(d, &["diagnose", "p", "mix"], false);
    for bytes in [vec![0; 6], wav(&[[0, 0]]), wav(&[[0, 0]; 3])] {
        fs::write(d.join("mix"), bytes).unwrap();
        bad();
    }
    let mut bytes = wav(&[[0, 0]; 2]);
    for i in [0, 4, 8, 12, 16, 20, 22, 24, 28, 32, 34, 36, 40] {
        bytes[i] ^= 1;
        fs::write(d.join("mix"), &bytes).unwrap();
        bad();
        bytes[i] ^= 1;
    }
    fs::write(d.join("valid"), bytes).unwrap();
    symlink(d.join("valid"), d.join("link")).unwrap();
    run(d, &["diagnose", "p", "link"], false);
}

#[test]
fn suggestion_and_locks_agree_on_a_decimal_reattack() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let mut p = score(
        2,
        json!([
            {"beat":0.1,"len":0.2,"key":60,"vel":70},
            {"beat":0.1,"len":0.2,"key":64,"vel":70},
            {"beat":0.3,"len":1,"key":60,"vel":70},
            {"beat":0.29999999999999993,"len":1,"key":77,"vel":70}
        ]),
    );
    p["memory"] =
        json!({"locks":[{"id":"call","kind":"harmony","layer":"bed","start":0,"end":0.3}]});
    save(d, &p);
    let input = r#"{"layer":"bed","from":0.1,"at":0.3,"range":[60,77]}"#;
    let option = run(d, &["suggest", "p", input], true);
    assert_eq!(option["fixed_keys"], json!([60]));
    assert_eq!(option["proposed"], json!([60, 65]));
    p["memory"]["locks"][0]["end"] = json!(0.3001);
    save(d, &p);
    let locked = run(d, &["suggest", "p", input], true);
    assert_eq!(locked["decision"], "no_change");
    assert!(locked["reason"].as_str().unwrap().contains("lock call"));
}

#[test]
fn suggestion_rejects_real_unisons_even_when_midi_ticks_touch() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let mut p = score(
        12,
        json!([
            {"beat":0,"len":4,"key":60,"vel":90},
            {"beat":0,"len":4,"key":64,"vel":90},
            {"beat":4,"len":2,"key":60,"vel":90},
            {"beat":4,"len":1.0009,"key":77,"vel":90},
            {"beat":5,"len":1,"key":65,"vel":90}
        ]),
    );
    save(d, &p);
    let input = r#"{"layer":"bed","from":2,"at":4,"range":[60,77]}"#;
    let rejected = run(d, &["suggest", "p", input], true);
    assert_eq!(rejected["decision"], "no_change");
    assert_eq!(rejected["ops"], json!([]));
    assert!(rejected["reason"].as_str().unwrap().contains("unison"));
    p["layers"][0]["notes"][3]["len"] = json!(1.);
    save(d, &p);
    let allowed = run(d, &["suggest", "p", input], true);
    assert_eq!(allowed["proposed"], json!([60, 65]));
}

#[test]
fn suggestion_is_guarded_read_only_and_preserves_common_and_held_keys() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    save(
        d,
        &score(
            8,
            json!([
                {"beat":0,"len":8,"key":48,"vel":70},
                {"beat":0,"len":4,"key":60,"vel":66},
                {"beat":0,"len":4,"key":64,"vel":72},
                {"beat":4,"len":4,"key":60,"vel":60},
                {"beat":4,"len":4,"key":77,"vel":65}
            ]),
        ),
    );
    let file = || fs::read(d.join("p")).unwrap();
    let old = file();
    let input = r#"{"layer":"bed","from":0,"at":4,"range":[48,84]}"#;
    let result = run(d, &["suggest", "p", input], true);
    assert_eq!(result["decision"], "option");
    assert_eq!(result["fixed_keys"], json!([48, 60]));
    assert_eq!(result["proposed"], json!([48, 60, 65]));
    assert_eq!(result["motion_before"], 13);
    assert_eq!(result["motion_after"], 1);
    assert_eq!(
        result["ops"],
        json!([{"op":"modify","layer":"bed","index":4,"note":{"beat":4.,"len":4.,"key":65,"vel":65}}])
    );
    let diff = run(d, &["diff", "p", &result["ops"].to_string()], true);
    assert_eq!(diff["revision"], result["revision"]);
    assert_eq!(file(), old);
    assert!(!d.join(".p.phyzome-undo").exists());
    for no in [
        input.replace("48", "50"),
        input.replace("\"at\":4", "\"at\":1"),
    ] {
        assert_eq!(
            run(d, &["suggest", "p", &no], true)["decision"],
            "no_change"
        );
    }
    run(
        d,
        &[
            "edit",
            "p",
            r#"{"op":"lock","lock":{"kind":"harmony","layer":"bed","id":"keep","start":6,"end":7}}"#,
        ],
        true,
    );
    let locked = run(d, &["suggest", "p", input], true);
    assert_eq!(locked["ops"], json!([]));
    assert!(locked["reason"].as_str().unwrap().contains("lock keep"));
    for bad in [
        r#"["bed",0,4,[48,84]]"#,
        r#"{"layer":"bed","from":0,"at":4,"at":5,"range":[48,84]}"#,
        r#"{"layer":"bed","from":0,"at":4,"range":[0,127]}"#,
        r#"{"layer":"bed","from":4,"at":2,"range":[48,84]}"#,
        r#"{"layer":"bed","from":0,"at":4,"range":[48,84],"unlock":true}"#,
    ] {
        run(d, &["suggest", "p", bad], false);
    }
}

/// A window of exact silence after sound reads null for every level, the
/// five bands included: not the band filters' decaying ringing (which read
/// about -1700 dBFS before this was fixed).
#[test]
fn a_silent_window_after_sound_reads_null_in_every_band() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    run(
        dir,
        &[
            "new",
            "q.json",
            r#"{"title":"Q","bpm":120,"bars":6,"layers":[{"id":"pad","voice":"poly"}]}"#,
        ],
        true,
    );
    run(
        dir,
        &[
            "edit",
            "q.json",
            r#"[{"op":"insert","layer":"pad","note":{"beat":0,"len":2,"key":60,"vel":80}},{"op":"lane","layer":"pad","lane":{"param":"gain","points":[{"beat":0,"value":1,"curve":"hold"},{"beat":6,"value":0}]}}]"#,
        ],
        true,
    );
    run(dir, &["render", "q.json", "out"], true);
    let d = run(dir, &["diagnose", "q.json", "out/mix.wav"], true);
    let windows = d["windows"].as_array().unwrap();
    let first = &windows[0]["audio"];
    assert!(first["rms_dbfs"].is_number());
    assert!(
        first["bands_dbfs"]
            .as_object()
            .unwrap()
            .values()
            .all(Value::is_number)
    );
    for w in &windows[1..] {
        let audio = &w["audio"];
        for key in ["rms_dbfs", "peak_dbfs", "correlation", "balance"] {
            assert!(audio[key].is_null(), "{key}: {audio}");
        }
        assert!(
            audio["bands_dbfs"]
                .as_object()
                .unwrap()
                .values()
                .all(Value::is_null),
            "{audio}"
        );
    }
    assert!(
        d["bands"]["score_dbfs"]
            .as_object()
            .unwrap()
            .values()
            .all(Value::is_number)
    );
}
