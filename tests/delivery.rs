//! `fit`, `cues` and `deliver` through the real CLI.
mod common;

use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

const BPM: f64 = 113.7;
const RATE: f64 = 48_000.;

/// The test ensemble's seven layers, three notes each in four beats, at a tempo
/// whose beat is not a whole number of frames.
fn score(dir: &Path) {
    let mut p = common::project("ensemble");
    p.beats = 4.;
    p.bpm = BPM;
    for layer in &mut p.layers {
        layer.notes.truncate(3);
        for (i, note) in layer.notes.iter_mut().enumerate() {
            note.beat = i as f64 * 1.25 + 0.0371;
            note.len = 0.5;
        }
        layer.automation.clear();
    }
    fs::write(dir.join("p"), serde_json::to_vec(&p).unwrap()).unwrap();
}

fn fpb() -> f64 {
    60. * RATE / BPM
}

fn print_frames() -> usize {
    (4. * fpb()).round() as usize + 192_000
}

/// Run; `Ok((stdout JSON, stderr))` on success, `Err(stderr JSON)` on failure.
fn run(dir: &Path, env: &[(&str, &str)], args: &[&str]) -> Result<(Value, Vec<u8>), Value> {
    let mut cmd = common::phyzome(dir);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.args(args).output().unwrap();
    if out.status.success() {
        Ok((serde_json::from_slice(&out.stdout).unwrap(), out.stderr))
    } else {
        assert!(out.stdout.is_empty());
        Err(serde_json::from_slice(&out.stderr).unwrap())
    }
}

fn ok(dir: &Path, args: &[&str]) -> Value {
    let (v, stderr) = run(dir, &[], args).unwrap_or_else(|e| panic!("{args:?}: {e}"));
    assert!(
        stderr.is_empty(),
        "{args:?}: {}",
        String::from_utf8_lossy(&stderr)
    );
    v
}

fn deliver(dir: &Path, out: &str, req: Value) -> Value {
    ok(dir, &["deliver", "p", out, &req.to_string()])
}

/// The sample data of a 48 kHz stereo 24-bit PCM WAV, header checked here.
fn data(path: &Path) -> Vec<u8> {
    let bytes = fs::read(path).unwrap();
    let u16_at = |i: usize| u16::from_le_bytes(bytes[i..i + 2].try_into().unwrap());
    let u32_at = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
    assert_eq!(
        (&bytes[..4], &bytes[8..16]),
        (&b"RIFF"[..], &b"WAVEfmt "[..])
    );
    assert_eq!((u16_at(20), u16_at(22), u32_at(24)), (1, 2, 48_000));
    assert_eq!((u16_at(32), u16_at(34)), (6, 24));
    assert_eq!(&bytes[36..40], b"data");
    assert_eq!(u32_at(40) as usize, bytes.len() - 44);
    bytes[44..].to_vec()
}

fn words(data: &[u8]) -> Vec<i32> {
    data.chunks(3)
        .map(|b| i32::from_le_bytes([b[0], b[1], b[2], 0]) << 8 >> 8)
        .collect()
}

fn render(dir: &Path, env: &[(&str, &str)], out: &str) -> Vec<u8> {
    run(dir, env, &["render", "p", out]).unwrap();
    data(&dir.join(out).join("mix.wav"))
}

#[test]
fn fit_json_proposes_tempos_on_stdout_only() {
    let temp = tempfile::tempdir().unwrap();
    let req = json!({"seconds": 30, "markers": [{"id": "a", "at": 4.2}, {"id": "b", "at": 9.5},
        {"id": "c", "at": 21}], "tolerance_ms": 15, "subdivision": 2});
    let r = ok(temp.path(), &["fit", &req.to_string()]);
    assert_eq!(
        (r["ok"].as_bool(), r["command"].as_str()),
        (Some(true), Some("fit"))
    );
    assert_eq!(r["frames"], 1_440_000);
    let top = &r["candidates"][0];
    for m in top["markers"].as_array().unwrap() {
        assert_eq!(m["within"], m["error_ms"].as_f64().unwrap().abs() <= 15.);
    }
    let err = run(
        temp.path(),
        &[],
        &["fit", r#"{"seconds":30,"target_lufs":-16}"#],
    )
    .unwrap_err();
    assert!(err["error"].as_str().unwrap().contains("need a score"));
    // Nothing was written.
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[test]
fn cues_list_every_note_start_on_the_renderers_frames() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    score(dir);
    let p: Value = serde_json::from_slice(&fs::read(dir.join("p")).unwrap()).unwrap();
    let c = ok(dir, &["cues", "p"]);
    assert_eq!(c["beats_per_bar"], 4);
    assert_eq!(c["print"]["frames"], print_frames());
    assert_eq!(c["beats"].as_array().unwrap().len(), 4);
    assert_eq!(c["bars"].as_array().unwrap().len(), 1);
    for (layer, cued) in p["layers"]
        .as_array()
        .unwrap()
        .iter()
        .zip(c["layers"].as_array().unwrap())
    {
        assert_eq!(layer["id"], cued["id"]);
        for n in cued["notes"].as_array().unwrap() {
            let note = &layer["notes"][n["index"].as_u64().unwrap() as usize];
            let frame = (note["beat"].as_f64().unwrap() * fpb()).round() as u64;
            assert_eq!(n["frame"], frame);
            assert_eq!(n["seconds"], frame as f64 / RATE);
            assert_eq!(n["key"], note["key"]);
        }
    }
    let three = ok(dir, &["cues", "p", r#"{"beats_per_bar":3}"#]);
    assert_eq!(three["bars"].as_array().unwrap().len(), 2);
    for bad in [
        r#"{}"#,
        r#"{"beats_per_bar":0}"#,
        r#"{"beats_per_bar":4,"x":1}"#,
        "3",
    ] {
        assert!(run(dir, &[], &["cues", "p", bad]).is_err(), "{bad}");
    }
}

#[test]
fn deliveries_are_exact_and_equal_the_print() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    score(dir);
    let mix = render(dir, &[], "export");
    let total = print_frames();
    assert_eq!(mix.len(), total * 6);
    // The whole print, no target: byte-identical to mix.wav.
    let seconds = total as f64 / RATE;
    let r = deliver(dir, "whole.wav", json!({"seconds": seconds}));
    assert_eq!(r["frames"], total);
    assert_eq!(r["ending"]["kind"], "print");
    assert_eq!(r["gain_db"], 0.);
    assert_eq!(r["synthesized"], json!([]));
    assert_eq!(data(&dir.join("whole.wav")), mix);
    // Shorter with a zero fade: exactly that prefix.
    let r = deliver(
        dir,
        "cut.wav",
        json!({"seconds": 3.3333, "fade_seconds": 0}),
    );
    assert_eq!(r["frames"], 159_998); // round(3.3333 × 48000)
    assert_eq!(r["ending"]["kind"], "cut");
    assert_eq!(data(&dir.join("cut.wav")), mix[..159_998 * 6]);
    // With a fade: the prefix up to the fade, then a ramp to exactly zero.
    let r = deliver(
        dir,
        "fade.wav",
        json!({"seconds": 3.3333, "fade_seconds": 0.5}),
    );
    assert_eq!(
        (
            r["ending"]["kind"].as_str(),
            r["ending"]["fade_frames"].as_u64()
        ),
        (Some("fade"), Some(24_000))
    );
    assert_eq!(r["ending"]["ends_at_zero"], true);
    let faded = data(&dir.join("fade.wav"));
    assert_eq!(
        faded[..(159_998 - 24_000) * 6],
        mix[..(159_998 - 24_000) * 6]
    );
    let (got, print) = (words(&faded), words(&mix));
    for n in 159_998 - 24_000..159_998 {
        let g = (159_998 - 1 - n) as f64 / 24_000.;
        for ch in 0..2 {
            let want = (f64::from(print[2 * n + ch]) * g).round() as i32;
            assert_eq!(got[2 * n + ch], want, "frame {n}");
        }
    }
    // Longer: the print, then digital silence.
    let r = deliver(dir, "long.wav", json!({"seconds": 7.5}));
    assert_eq!(r["ending"]["padded_frames"], 360_000 - total);
    let long = data(&dir.join("long.wav"));
    assert_eq!(long[..mix.len()], mix[..]);
    assert!(long[mix.len()..].iter().all(|b| *b == 0));
    assert_eq!(long.len(), 360_000 * 6);
    // diagnose meters the same file with the same meter.
    let d = ok(dir, &["diagnose", "p", "whole.wav"]);
    let whole = deliver(dir, "whole2.wav", json!({"seconds": seconds}));
    assert_eq!(d["loudness"]["integrated_lufs"], whole["integrated_lufs"]);
}

#[test]
fn a_target_loudness_is_met_or_refused_with_the_numbers() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    score(dir);
    let r = deliver(dir, "quiet.wav", json!({"seconds": 5, "target_lufs": -24}));
    let got = r["integrated_lufs"].as_f64().unwrap();
    assert!((got - -24.).abs() <= 0.05, "{got}");
    assert_eq!(r["requantized"], true);
    assert_eq!(r["dither"], false);
    // One constant gain: about the difference, give or take the second
    // adjustment when blocks of the tail cross the -70 LUFS gate.
    let before = r["before_gain"]["integrated_lufs"].as_f64().unwrap();
    assert!((r["gain_db"].as_f64().unwrap() - (-24. - before)).abs() < 0.5);
    assert!(r["sample_peak_dbfs"].as_f64().unwrap() <= -1.);
    // Too loud for the ceiling: refused, with the loudest target that fits.
    let err = run(
        dir,
        &[],
        &[
            "deliver",
            "p",
            "loud.wav",
            r#"{"seconds":5,"target_lufs":-1}"#,
        ],
    )
    .unwrap_err();
    let text = err["error"].as_str().unwrap();
    assert!(text.contains("above the ceiling of -1.00 dBFS"), "{text}");
    assert!(text.contains("the loudest target that fits is"), "{text}");
    assert!(!text.contains("fit:"), "{text}");
    assert!(!dir.join("loud.wav").exists());
    let max: f64 = text
        .rsplit("fits is ")
        .next()
        .unwrap()
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let r = deliver(dir, "max.wav", json!({"seconds": 5, "target_lufs": max}));
    assert!(r["sample_peak_dbfs"].as_f64().unwrap() <= -1.);
    // fit FILE JSON reports the same delivery as a failed check, exit 0.
    let f = ok(dir, &["fit", "p", r#"{"seconds":5,"target_lufs":-1}"#]);
    assert_eq!(f["pass"], false);
    let loud = f["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["check"] == "loudness")
        .unwrap();
    assert_eq!(loud["pass"], false);
    assert!(!loud["reason"].as_str().unwrap().contains("nothing written"));
    // The JSON figure is the measured one; the message rounds it down.
    let measured = loud["max_target_lufs"].as_f64().unwrap();
    assert_eq!((measured * 100.).floor() / 100., max);
    // Both are reachable.
    deliver(
        dir,
        "measured.wav",
        json!({"seconds": 5, "target_lufs": measured}),
    );
    let f = ok(dir, &["fit", "p", r#"{"seconds":5,"target_lufs":-24}"#]);
    let loud = f["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["check"] == "loudness")
        .unwrap();
    assert_eq!(loud["integrated_lufs"], got);
}

#[test]
fn fit_file_checks_length_markers_and_names_the_note() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    score(dir);
    // Beat 2 is a grid line; the notes start at 0.0371, 1.2871 and 2.5371.
    let beat = |b: f64| (b * fpb()).round() / RATE;
    let req = json!({"seconds": 6, "tolerance_ms": 2, "markers": [
        {"id": "grid", "at": beat(2.)},
        {"id": "hit", "at": beat(1.2871), "land": "note"},
        {"id": "empty", "at": beat(2.), "land": "note"}]});
    let f = ok(dir, &["fit", "p", &req.to_string()]);
    let checks: BTreeMap<String, &Value> = f["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["id"]
                    .as_str()
                    .unwrap_or(c["check"].as_str().unwrap())
                    .to_string(),
                c,
            )
        })
        .collect();
    assert_eq!(checks["length"]["pass"], true);
    assert_eq!(checks["grid"]["pass"], true);
    assert_eq!(checks["grid"]["error_ms"], 0.);
    assert_eq!(checks["hit"]["pass"], true);
    assert_eq!(checks["hit"]["note"]["index"], 1);
    assert_eq!(checks["hit"]["note"]["error_ms"], 0.);
    // On the grid, but nothing starts there.
    assert_eq!(checks["empty"]["pass"], false);
    assert!(checks["empty"]["error_ms"].as_f64().unwrap().abs() > 2.);
    assert_eq!(f["pass"], false);
    // Longer than the print: the length check fails, the command does not.
    let f = ok(dir, &["fit", "p", r#"{"seconds":7}"#]);
    assert_eq!(f["checks"][0]["pass"], false);
    assert_eq!(f["checks"][0]["ending"]["kind"], "padded");
    // A bad request is an error.
    assert!(run(dir, &[], &["fit", "p", r#"{"seconds":0}"#]).is_err());
    assert!(run(dir, &[], &["fit", "nothing", r#"{"seconds":1}"#]).is_err());
}

#[test]
fn a_one_layer_change_resynthesizes_only_that_layer_before_redelivery() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    score(dir);
    let req = json!({"seconds": 5, "target_lufs": -22, "fade_seconds": 0.75});
    let first = deliver(dir, "one.wav", req.clone());
    assert_eq!(first["reused"], json!([]));
    ok(
        dir,
        &[
            "edit",
            "p",
            r#"{"op":"set","layer":"bass","param":"tone","value":0.71}"#,
        ],
    );
    let log = [("PHYZOME_CACHE_LOG", "1")];
    let (second, stderr) = run(dir, &log, &["deliver", "p", "two.wav", &req.to_string()]).unwrap();
    assert_eq!(second["synthesized"], json!(["bass"]));
    let line: Value = serde_json::from_slice(&stderr).unwrap();
    assert_eq!(line["phyzome_cache"]["synthesized"], json!(["bass"]));
    // The same bytes as a delivery made without the cache.
    let (off, _) = run(
        dir,
        &[("PHYZOME_CACHE", "off")],
        &["deliver", "p", "off.wav", &req.to_string()],
    )
    .unwrap();
    assert_eq!(off["synthesized"].as_array().unwrap().len(), 7);
    assert_eq!(
        fs::read(dir.join("two.wav")).unwrap(),
        fs::read(dir.join("off.wav")).unwrap()
    );
    assert_ne!(
        fs::read(dir.join("one.wav")).unwrap(),
        fs::read(dir.join("two.wav")).unwrap()
    );
}

#[test]
fn refusals_write_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    score(dir);
    ok(
        dir,
        &[
            "edit",
            "p",
            r#"{"op":"set","layer":"bass","param":"gain","value":0.3}"#,
        ],
    );
    run(dir, &[], &["render", "p", "export"]).unwrap();
    fs::write(dir.join("taken.wav"), b"keep").unwrap();
    let snapshot = || {
        let mut files = BTreeMap::new();
        for entry in walk(dir) {
            if !entry.starts_with(dir.join(".phyzome-cache")) {
                files.insert(entry.clone(), fs::read(&entry).unwrap());
            }
        }
        files
    };
    let before = snapshot();
    let good = r#"{"seconds":2}"#;
    for (out, req, why) in [
        ("taken.wav", good, "already exists"),
        ("out.txt", good, "new .wav file"),
        ("export/x.wav", good, "inside an export"),
        ("missing/x.wav", good, "output parent"),
        ("a.wav", r#"{"seconds":0}"#, "above 0"),
        ("a.wav", r#"{"seconds":-1}"#, "above 0"),
        ("a.wav", r#"{"seconds":1e999}"#, "invalid deliver request"),
        ("a.wav", r#"{"seconds":NaN}"#, "invalid deliver request"),
        ("a.wav", r#"{"seconds":301}"#, "at most 300"),
        ("a.wav", r#"{"seconds":1e-9}"#, "shorter than one frame"),
        (
            "a.wav",
            r#"{"seconds":2,"target_lufs":-1}"#,
            "above the ceiling",
        ),
        (
            "a.wav",
            r#"{"seconds":2,"ceiling_dbfs":-40}"#,
            "above the ceiling",
        ),
        ("a.wav", r#"{"seconds":2,"bpm_min":90}"#, "for fit JSON"),
        ("a.wav", r#"{"seconds":2,"gain":3}"#, "unknown field"),
    ] {
        let err = run(dir, &[], &["deliver", "p", out, req]).unwrap_err();
        let text = err["error"].as_str().unwrap();
        assert!(text.contains(why), "{out} {req}: {text}");
        assert_eq!(snapshot(), before, "{out} {req} wrote something");
    }
    // The journal of the edit above still undoes it.
    let (undone, _) = run(dir, &[], &["undo", "p"]).unwrap();
    assert_eq!(undone["changed"], true);
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path);
        }
    }
    out
}

#[test]
fn the_commands_are_discoverable() {
    let temp = tempfile::tempdir().unwrap();
    let help = ok(temp.path(), &["--help"]);
    let usage = help["usage"].as_str().unwrap();
    for form in [
        "fit JSON",
        "fit FILE JSON",
        "cues FILE [JSON]",
        "deliver FILE OUT.wav JSON",
    ] {
        assert!(usage.contains(form), "{form}");
    }
    let m = ok(temp.path(), &["musician"]);
    assert_eq!(m["deliver"]["usage"], "deliver FILE OUT.wav JSON");
    assert!(m["timing"]["fit"].is_object() && m["timing"]["cues"].is_object());
    // The catalog's examples are valid requests.
    ok(
        temp.path(),
        &["fit", &m["timing"]["fit"]["example"].to_string()],
    );
    score(temp.path());
    let mut example = m["deliver"]["example"].clone();
    example["seconds"] = json!(3);
    example["target_lufs"] = json!(-20);
    deliver(temp.path(), "example.wav", example);
}

fn loudness_check(f: &Value) -> &Value {
    f["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["check"] == "loudness")
        .unwrap()
}

/// The score at about 0.0025 times its gains: about -66 LUFS, so some 400 ms
/// blocks sit under the -70 LUFS gate until a gain lifts them.
fn quiet(dir: &Path) {
    score(dir);
    let mut p: Value = serde_json::from_slice(&fs::read(dir.join("p")).unwrap()).unwrap();
    for layer in p["layers"].as_array_mut().unwrap() {
        layer["gain"] = json!(layer["gain"].as_f64().unwrap() * 0.0025);
    }
    fs::write(dir.join("p"), p.to_string()).unwrap();
}

#[test]
fn quiet_scores_near_the_gate_reach_their_target_or_get_a_true_maximum() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    quiet(dir);
    let f = ok(dir, &["fit", "p", r#"{"seconds":5}"#]);
    let before = loudness_check(&f)["before_gain"]["integrated_lufs"]
        .as_f64()
        .unwrap();
    assert!(before < -60., "{before}");
    let max = loudness_check(&f)["max_target_lufs"].as_f64().unwrap();
    // Every request is answered by fit FILE JSON with exit 0, and every target
    // at or below the reported maximum is delivered.
    for target in [-40., -20., -14., max, (max * 100.).floor() / 100., max + 1.] {
        let req = json!({"seconds": 5, "target_lufs": target}).to_string();
        let f = ok(dir, &["fit", "p", &req]);
        let loud = loudness_check(&f);
        let out = format!("t{}.wav", (target * 1000.) as i64);
        if target <= max {
            assert_eq!(loud["pass"], true, "{target}: {loud}");
            let r = deliver(dir, &out, json!({"seconds": 5, "target_lufs": target}));
            let got = r["integrated_lufs"].as_f64().unwrap();
            assert!((got - target).abs() <= 0.05, "{target}: {got}");
            assert_eq!(r["integrated_lufs"], loud["integrated_lufs"]);
        } else {
            assert_eq!(loud["pass"], false, "{target}");
            assert_eq!(loud["lufs_at_ceiling"], max);
            let err = run(dir, &[], &["deliver", "p", &out, &req]).unwrap_err();
            let text = err["error"].as_str().unwrap();
            assert!(text.contains("nothing written"), "{text}");
            assert!(!dir.join(&out).exists());
        }
    }
}

#[test]
fn short_deliveries_take_the_default_fade_over_the_whole_file() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    score(dir);
    for (seconds, fade) in [
        (0.4, 19_200),
        (0.999, 47_952),
        (1., 48_000),
        (1.001, 48_000),
    ] {
        let r = deliver(dir, &format!("s{seconds}.wav"), json!({"seconds": seconds}));
        assert_eq!(r["ending"]["kind"], "fade", "{seconds}");
        assert_eq!(r["ending"]["fade_frames"], fade, "{seconds}");
        assert_eq!(r["ending"]["ends_at_zero"], true);
        assert_eq!(r["requantized"], true);
    }
    // An explicit fade longer than the file is refused, as documented.
    let err = run(
        dir,
        &[],
        &[
            "deliver",
            "p",
            "x.wav",
            r#"{"seconds":0.4,"fade_seconds":0.5}"#,
        ],
    )
    .unwrap_err();
    assert!(
        err["error"]
            .as_str()
            .unwrap()
            .contains("fade_seconds must be in 0..=0.4")
    );
    // No fade and no gain: the words are the print's, not requantized.
    let r = deliver(dir, "cut.wav", json!({"seconds": 0.4, "fade_seconds": 0}));
    assert_eq!(r["requantized"], false);
}

#[test]
fn fit_file_fails_a_marker_after_the_score() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    score(dir); // four beats, about 2.1 s
    let beat = |b: f64| (b * fpb()).round() / RATE;
    let req = json!({"seconds": 6, "markers": [{"id": "tail", "at": beat(5.)}, {"id": "in", "at": beat(2.)}]});
    let f = ok(dir, &["fit", "p", &req.to_string()]);
    let tail = &f["checks"][1];
    assert_eq!(tail["id"], "tail");
    assert_eq!(tail["error_frames"], 0);
    assert_eq!(tail["pass"], false);
    assert!(tail["reason"].as_str().unwrap().contains("final barline"));
    assert_eq!(f["checks"][2]["pass"], true);
    assert!(f["checks"][2]["reason"].is_null());
}
