use crate::{
    audio, midi,
    model::{MAX_LAYERS, valid_id},
    store::{self, MANIFEST, Output},
};
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};

// Generate all paths from the actual directory, never from a marker file.
// Require an exact match, including hidden files and every byte of every WAV.
fn names(dir: &Path, max: usize) -> Result<Vec<String>, String> {
    if !dir.symlink_metadata().map_err(|e| e.to_string())?.is_dir() {
        return Err(format!("expected real export directory: {}", dir.display()));
    }
    let mut names = vec![];
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        if names.len() >= max {
            return Err("unexpected files in export".into());
        }
        names.push(
            entry
                .map_err(|e| e.to_string())?
                .file_name()
                .into_string()
                .map_err(|_| "invalid filename")?,
        );
    }
    names.sort();
    Ok(names)
}

fn fingerprints(dir: &Path, staged: bool) -> Result<BTreeMap<String, String>, String> {
    let names = names(&dir.join("stems"), MAX_LAYERS)?;
    if names.is_empty() {
        return Err("no stems".into());
    }
    let mut paths = vec!["mix.wav".to_string(), "song.mid".into()];
    for name in names {
        if !name.strip_suffix(".wav").is_some_and(valid_id) {
            return Err("unexpected file in stems".into());
        }
        paths.push(format!("stems/{name}"));
    }
    let mut files = BTreeMap::new();
    for path in paths {
        let limit = if path == "song.mid" {
            2 << 20
        } else {
            36 << 20
        };
        let file = store::regular(&dir.join(&path), limit)?;
        if staged {
            file.sync_all().map_err(|e| e.to_string())?;
        }
        let mut hasher = blake3::Hasher::new();
        // Large reads keep BLAKE3 on its wide SIMD path.
        let mut file = std::io::BufReader::with_capacity(1 << 20, file.take(limit as u64 + 1));
        let n = std::io::copy(&mut file, &mut hasher).map_err(|e| e.to_string())?;
        if n == 0 || n > limit as u64 {
            return Err(format!("bad export size: {path}"));
        }
        files.insert(path, hasher.finalize().to_hex().to_string());
    }
    Ok(files)
}

fn marker(files: &BTreeMap<String, String>) -> Vec<u8> {
    serde_json::json!({"phyzome_export_v1": files})
        .to_string()
        .into_bytes()
}

fn verify(dir: &Path) -> Result<BTreeMap<String, String>, String> {
    if names(dir, 4)? != [MANIFEST, "mix.wav", "song.mid", "stems"] {
        return Err("refusing to replace anything but an intact PHYZOME export".into());
    }
    let expected = store::read(&dir.join(MANIFEST), 4096)?;
    let files = fingerprints(dir, false)?;
    if marker(&files) != expected {
        return Err("export was modified; choose a new directory".into());
    }
    Ok(files)
}

fn write_new(path: &Path, data: &[u8]) -> Result<(), String> {
    File::create_new(path)
        .and_then(|mut f| {
            f.write_all(data)?;
            f.sync_all()
        })
        .map_err(|e| e.to_string())
}

/// Render to `path`. Returns the meter report, where each layer's audio came
/// from (`synthesized`, `reused`, `silent`) and whether an earlier export was
/// replaced; `cli` builds the response from them. The response is assembled
/// there on purpose: building it here changed how the compiler laid out the
/// synthesis code and slowed every render by about a tenth (measured).
pub fn render(
    input: &Path,
    path: &Path,
) -> Result<(serde_json::Value, serde_json::Value, bool), String> {
    let out = Output::lock(path)?;
    let source = input.canonicalize().map_err(|e| e.to_string())?;
    if source.starts_with(&out.path) {
        return Err("render destination overlaps project".into());
    }
    let project = store::load(input)?;
    if std::env::current_dir()
        .map_err(|e| e.to_string())?
        .starts_with(&out.path)
    {
        return Err("refusing to replace working directory or ancestor".into());
    }
    let mut cache = audio::Stems::open(&[&source, &out.path])?;
    let replace = store::exists(&out.path)?;
    if replace {
        verify(&out.path)?;
    }
    let stage = tempfile::Builder::new()
        .prefix(".phyzome-stage-")
        .tempdir_in(&out.parent)
        .map_err(|e| e.to_string())?;
    let dir = stage.path();
    let report = audio::render_metered(&project, dir, &mut cache)?;
    let sources = cache.sources();
    let cache_log = cache.finish();
    write_new(&dir.join("song.mid"), &midi::encode(&project)?)?;
    let files = fingerprints(dir, true)?;
    if names(dir, 3)? != ["mix.wav", "song.mid", "stems"]
        || files.len() != project.layers.len() + 2
        || project
            .layers
            .iter()
            .any(|l| !files.contains_key(&format!("stems/{}.wav", l.id)))
    {
        return Err("incomplete render".into());
    }
    write_new(&dir.join(MANIFEST), &marker(&files))?;
    for path in [dir.join("stems"), dir.to_owned()] {
        File::open(path)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
    }
    if replace {
        // Recheck after synthesis. Linux swaps complete trees without a gap.
        let old = verify(&out.path)?;
        renameat_with(CWD, dir, CWD, &out.path, RenameFlags::EXCHANGE)
            .map_err(|e| e.to_string())?;
        let backup = stage.keep();
        out.sync()?;
        // Do not recursively remove an old destination. Keep unexpected data.
        if verify(&backup)? != old {
            return Err(format!(
                "published; changed previous output retained at {}",
                backup.display()
            ));
        }
        for name in old.keys().map(String::as_str).chain([MANIFEST]) {
            fs::remove_file(backup.join(name)).map_err(|e| e.to_string())?;
        }
        fs::remove_dir(backup.join("stems"))
            .and_then(|_| fs::remove_dir(&backup))
            .map_err(|e| e.to_string())?;
    } else {
        renameat_with(CWD, dir, CWD, &out.path, RenameFlags::NOREPLACE)
            .map_err(|e| e.to_string())?;
        let _ = stage.keep();
    }
    out.sync()?;
    // Never interleave a meter reading with the CLI's JSON error response.
    if std::env::var_os("PHYZOME_METERS").is_some_and(|value| value == "1") {
        let mut line = serde_json::json!(report);
        line["version"] = serde_json::json!(env!("CARGO_PKG_VERSION"));
        let _ = writeln!(std::io::stderr().lock(), "{line}");
    }
    if let Some(line) = cache_log {
        let _ = writeln!(std::io::stderr().lock(), "{line}");
    }
    let mut meters = serde_json::json!(report);
    // Not in the PHYZOME_METERS line above: for `render`'s `stems[]`.
    meters["stem_peak_dbfs"] = project
        .layers
        .iter()
        .map(|l| {
            (
                l.id.clone(),
                serde_json::json!(report.stem_peak_dbfs(&l.id)),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into();
    let (loudest, mix_peak) = report.before_trim();
    meters["loudest_before_trim"] = loudest
        .into_iter()
        .map(|(layer, dbfs)| serde_json::json!({"layer": layer, "peak_dbfs": dbfs}))
        .collect::<Vec<_>>()
        .into();
    meters["mix_peak_before_trim_dbfs"] = serde_json::json!(mix_peak);
    Ok((meters, sources, replace))
}
