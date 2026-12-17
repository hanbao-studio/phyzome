mod common;

use phyzome::{
    control::{Cursor, Param},
    model::Project,
};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn run(dir: &Path, args: &[&str], ok: bool) -> Value {
    let output = common::phyzome(dir).args(args).output().unwrap();
    assert_eq!(
        output.status.success(),
        ok,
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(if ok { &output.stdout } else { &output.stderr }).unwrap()
}

fn take() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let score = json!({"version":1,"title":"One return","bpm":90,"beats":8,"seed":9,"layers":[
        {"id":"bed","voice":"poly","gain":0.2,"pan":0,"tone":0.4,"space":0,"mute":false,
            "automation":[],"notes":[{"beat":0,"len":8,"key":50,"vel":72},{"beat":0,"len":8,"key":57,"vel":66}]},
        {"id":"pulse","voice":"thump","gain":0.15,"pan":0,"tone":0.4,"space":0,"mute":false,"automation":[],"notes":[]},
        {"id":"line","voice":"velvet","gain":0.2,"pan":0,"tone":0.4,"space":0,"mute":false,"automation":[],"notes":[]}
    ]});
    fs::write(d.path().join("p"), score.to_string()).unwrap();
    d
}

fn ops(d: &Path, query: Value) -> Value {
    let result = run(d, &["recipes", &query.to_string()], true);
    assert_eq!(result["recipes"].as_array().unwrap().len(), 1);
    result["recipes"][0]["ops"].clone()
}

fn apply(d: &Path, batch: &Value) -> Value {
    let input = batch.to_string();
    let plan = run(d, &["diff", "p", &input], true);
    assert_eq!(plan["changed"], true);
    run(
        d,
        &[
            "edit",
            "p",
            &input,
            "--if-match",
            plan["revision"].as_str().unwrap(),
        ],
        true,
    )
}

#[test]
fn discovery_filters_and_every_default_batch_reach_real_diff() {
    let dir = take();
    let d = dir.path();
    let original = fs::read(d.join("p")).unwrap();
    let catalog = run(d, &["musician"], true);
    assert_eq!(catalog["recipes"]["read_only"], true);
    assert!(catalog["discovery"]["diagnose"].is_object());
    for q in catalog["recipes"]["examples"].as_array().unwrap() {
        assert!(ops(d, q.clone()).is_array());
    }
    let all = run(d, &["recipes"], true);
    assert_eq!(all, run(d, &["recipes", "{}"], true));
    let records = all["recipes"].as_array().unwrap();
    assert_eq!(records.len(), 7);
    for r in records {
        assert_eq!(
            run(d, &["diff", "p", &r["ops"].to_string()], true)["changed"],
            true
        );
    }
    let filter = json!({"kind":"fx","role":"space","character":"dark","tags":["delay","still"],"match_values":{"delay_ms":375.0}});
    let echo = ops(d, filter.clone());
    assert_eq!(echo, ops(d, json!({"id":"dim_echo"})));
    for (key, miss) in [
        ("kind", json!("motif")),
        ("role", json!("answer")),
        ("character", json!("warm")),
        ("tags", json!(["delay", "arp"])),
        ("match_values", json!({"delay_ms":376})),
    ] {
        let mut q = filter.clone();
        q[key] = miss;
        assert_eq!(
            run(d, &["recipes", &q.to_string()], true)["recipes"],
            json!([])
        );
    }
    assert_eq!(fs::read(d.join("p")).unwrap(), original);
    assert_eq!(fs::read_dir(d).unwrap().count(), 1);
}

#[test]
fn native_tone_eases_dwells_and_only_partly_returns() {
    let dir = take();
    let d = dir.path();
    let batch = ops(
        d,
        json!({"id":"tone_answer","layer":"bed","start":1,"end":7,
        "values":{"from":0.4,"to":0.8,"arrive":0.25,"leave":0.75,"remaining":0.25}}),
    );
    let gesture = &batch[0]["gesture"];
    assert_eq!(
        gesture["points"],
        json!([
            {"beat":1.,"value":0,"curve":"smooth"},{"beat":2.5,"value":1,"curve":"hold"},
            {"beat":5.5,"value":1,"curve":"smooth"},{"beat":7.,"value":0.25}
        ])
    );
    let before = run(d, &["inspect", "p"], true);
    apply(d, &batch);
    let after = run(d, &["inspect", "p"], true);
    assert_eq!(after["layers"][0]["notes"], before["layers"][0]["notes"]);
    assert_eq!(after["layers"][2], before["layers"][2]);
    let p: Project = serde_json::from_value(after).unwrap();
    let mut cursor = Cursor::new(&p.layers[0], 32000.);
    // Real native smoothing is causal (192 frames); allow for that on the rise.
    for i in 0..=256000 {
        cursor.advance();
        let expected = match i {
            0 | 32000 => 0.4,
            44000 => 0.4625, // smoothstep(1/4) = 5/32, not a linear ramp
            96000 | 176000 => 0.8,
            240000 | 256000 => 0.5,
            _ => continue,
        };
        assert!((cursor.get(Param::Tone).unwrap() - expected).abs() < 0.002);
    }
}

#[test]
fn one_missing_attack_or_a_literal_return_on_a_protected_bed() {
    let dir = take();
    let d = dir.path();
    let mut setup = ops(d, json!({"id":"soft_anchor","values":{"key":38,"vel":55}}));
    setup.as_array_mut().unwrap().extend([
        json!({"op":"lock","lock":{"id":"foundation","layer":"bed","kind":"layer"}}),
        json!({"op":"lock","lock":{"id":"anchor","layer":"pulse","kind":"layer"}}),
        json!({"op":"lock","lock":{"id":"pause","layer":"line","kind":"notes","start":7,"end":8}}),
    ]);
    apply(d, &setup);
    let base = fs::read(d.join("p")).unwrap();
    let before = run(d, &["inspect", "p"], true);
    assert_eq!(before["layers"][1]["notes"][1]["vel"], 55);
    let mut batch = ops(d, json!({"id":"phrase_arp","values":{"third":66}}));
    let receipt = apply(d, &batch);
    let after = run(d, &["inspect", "p"], true);
    assert_eq!(after["layers"][0], before["layers"][0]);
    assert_eq!(after["layers"][1], before["layers"][1]);
    let notes = after["layers"][2]["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 5);
    for (note, (beat, key)) in
        notes
            .iter()
            .zip([(0.5, 62), (1.5, 69), (2.5, 66), (4.5, 62), (6.5, 66)])
    {
        assert_eq!(note["beat"], beat);
        assert_eq!(note["key"], key);
    }
    assert_eq!(
        after["memory"]["motifs"][0]["notes"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    let report = run(d, &["diagnose", "p"], true);
    assert!(
        report["returns"]["matches"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["motif"] == "phrase_arp"
                && m["start_beat"] == 4.
                && m["omitted_index"] == 1)
    );
    run(
        d,
        &[
            "undo",
            "p",
            "--if-match",
            receipt["revision"].as_str().unwrap(),
        ],
        true,
    );
    assert_eq!(fs::read(d.join("p")).unwrap(), base);
    batch[2]["omit"] = json!([]);
    apply(d, &batch);
    let literal = run(d, &["inspect", "p"], true);
    assert_eq!(literal["layers"][2]["notes"][4]["beat"], 5.5);
    assert_eq!(literal["layers"][2]["notes"][4]["key"], 69);
    apply(d, &ops(d, json!({"id":"tone_answer"})));
    let shaped = run(d, &["inspect", "p"], true);
    assert_eq!(shaped["layers"][2]["notes"], literal["layers"][2]["notes"]);
    assert!(shaped["memory"].get("preferences").is_none());
}

#[test]
fn static_recipes_and_actual_target_constraints() {
    let dir = take();
    let d = dir.path();
    apply(
        d,
        &ops(
            d,
            json!({"id":"felt_poly","layer":"line","values":{"attack_ms":95}}),
        ),
    );
    apply(
        d,
        &ops(d, json!({"id":"dim_echo","values":{"delay_send":0.12}})),
    );
    let score = run(d, &["inspect", "p"], true);
    let line = &score["layers"][2];
    assert_eq!(line["voice"], "poly");
    assert_eq!(line["synth"]["attack_ms"], 95.);
    assert!(line.get("gestures").is_none());
    assert_eq!(line["notes"], json!([]));
    let send = line["lanes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["param"] == "delay_send")
        .unwrap();
    assert_eq!(send["points"][0]["value"], 0.12);
    apply(
        d,
        &json!({"op":"lock","lock":{"id":"keep","kind":"layer","layer":"bed"}}),
    );
    let old = fs::read(d.join("p")).unwrap();
    for q in [
        json!({"id":"echo_answer"}),
        json!({"id":"tone_answer","layer":"pulse"}),
        json!({"id":"felt_poly"}),
        json!({"id":"phrase_arp","start":1}),
    ] {
        let input = ops(d, q).to_string();
        run(d, &["diff", "p", &input], false);
        run(d, &["edit", "p", &input], false);
    }
    assert_eq!(fs::read(d.join("p")).unwrap(), old);
}

#[test]
fn late_phrase_uses_exact_ticks_without_rounding_off_grid_requests() {
    let dir = take();
    let d = dir.path();
    let mut score = run(d, &["inspect", "p"], true);
    score["bpm"] = json!(300);
    score["beats"] = json!(501);
    fs::write(d.join("p"), score.to_string()).unwrap();
    let query = json!({"id":"phrase_arp","start":500,"end":500.03333333333336});
    let batch = ops(d, query.clone());
    assert_eq!(batch[0]["pattern"]["step"], 1. / 480.);
    assert_eq!(batch[0]["pattern"]["end"], 240008. / 480.);
    assert_eq!(batch[2]["start"], batch[0]["pattern"]["end"]);
    apply(d, &batch);
    let after = run(d, &["inspect", "p"], true);
    let notes = after["layers"][2]["notes"].as_array().unwrap();
    let ticks: Vec<_> = notes
        .iter()
        .map(|n| (n["beat"].as_f64().unwrap() * 480.).round() as u32)
        .collect();
    assert_eq!(ticks, [240001, 240003, 240005, 240009, 240013]);
    for (key, value) in [
        ("start", 500.00001),
        ("end", 500.03334),
        ("end", 240017. / 480.),
    ] {
        let mut bad = query.clone();
        bad[key] = json!(value);
        run(d, &["recipes", &bad.to_string()], false);
    }
}

#[test]
fn strict_queries_and_native_limits_fail_closed() {
    let dir = take();
    let d = dir.path();
    for bad in [
        "[]",
        r#"{"id":null}"#,
        r#"{"id":"missing"}"#,
        r#"{"layer":"line"}"#,
        r#"{"id":"felt_poly","layer":"../bad"}"#,
        r#"{"id":"felt_poly","start":1}"#,
        r#"{"id":"tone_answer","id":"soft_anchor"}"#,
        r#"{"id":"tone_answer","unlock":true}"#,
        r#"{"id":"tone_answer","values":{"from":0.3,"from":0.9}}"#,
        r#"{"id":"tone_answer","values":{"to":"0.5"}}"#,
        r#"{"id":"tone_answer","values":{"to":0.4}}"#,
        r#"{"id":"tone_answer","values":{"leave":0.2}}"#,
        r#"{"id":"tone_answer","end":4}"#,
        r#"{"id":"echo_answer","values":{"remaining":1.1}}"#,
        r#"{"id":"echo_answer","values":{"speed":1}}"#,
        r#"{"id":"dim_echo","values":{"delay_feedback":0.86}}"#,
        r#"{"id":"felt_poly","values":{"attack_ms":0}}"#,
        r#"{"id":"soft_anchor","values":{"accent":60}}"#,
        r#"{"id":"soft_anchor","values":{"step":0.0004}}"#,
        r#"{"id":"phrase_arp","values":{"first":69}}"#,
        r#"{"id":"phrase_arp","values":{"third":128}}"#,
        r#"{"id":"phrase_arp","end":7.01}"#,
    ] {
        assert!(run(d, &["recipes", bad], false)["error"].is_string());
    }
    run(d, &["recipes", &format!("{}{{}}", " ".repeat(4096))], false);
}
