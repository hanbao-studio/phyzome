//! Engine revision for the stem cache. A cached stem may only be reused by a
//! build that would synthesize the same samples, so hash everything that can
//! change them: every source file (not just `src/audio`, which reaches into
//! `src/control` and `src/model.rs`), the locked dependencies, the compiler and
//! the code generation settings (float constant folding and inlining differ by
//! compiler and optimization level). Being too broad only costs a re-synthesis.
use std::{env, fs, path::Path, process::Command};

fn collect(dir: &Path, files: &mut Vec<String>) {
    for entry in fs::read_dir(dir).expect("read source directory") {
        let path = entry.expect("read source entry").path();
        if path.is_dir() {
            collect(&path, files);
        } else {
            files.push(path.to_str().expect("UTF-8 source path").to_owned());
        }
    }
}

/// Release builds remap the build directory out of panic messages. That only
/// changes path strings, never samples, and leaving the directory out of the
/// revision lets the same commit build the same binary from any directory.
/// Without such flags the value is unchanged.
fn without_path_remapping(flags: &str) -> String {
    let mut kept = vec![];
    let mut args = flags.split('\x1f');
    while let Some(arg) = args.next() {
        if arg == "--remap-path-prefix" {
            args.next();
        } else if !arg.starts_with("--remap-path-prefix=") {
            kept.push(arg);
        }
    }
    kept.join("\x1f")
}

fn main() {
    // A directory makes Cargo rerun this script when any file below it changes.
    for path in ["src", "build.rs", "Cargo.toml", "Cargo.lock"] {
        println!("cargo:rerun-if-changed={path}");
    }
    let mut files = vec![
        "build.rs".to_owned(),
        "Cargo.toml".to_owned(),
        "Cargo.lock".to_owned(),
    ];
    collect(Path::new("src"), &mut files);
    files.sort();
    let mut hash = blake3::Hasher::new();
    hash.update(b"phyzome engine revision 1\0");
    for file in &files {
        let data = fs::read(file).expect("read source file");
        for part in [file.as_bytes(), &data] {
            hash.update(&(part.len() as u64).to_le_bytes());
            hash.update(part);
        }
    }
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let version = Command::new(rustc)
        .arg("-vV")
        .output()
        .expect("run rustc -vV");
    assert!(version.status.success(), "rustc -vV failed");
    hash.update(&version.stdout);
    for var in [
        "TARGET",
        "HOST",
        "PROFILE",
        "OPT_LEVEL",
        "DEBUG",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_CFG_TARGET_FEATURE",
        "CARGO_CFG_PANIC",
        "CARGO_CFG_DEBUG_ASSERTIONS",
        "CARGO_CFG_OVERFLOW_CHECKS",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
        let mut value = env::var(var).unwrap_or_default();
        if var == "CARGO_ENCODED_RUSTFLAGS" {
            value = without_path_remapping(&value);
        }
        for part in [var, &value] {
            hash.update(&(part.len() as u64).to_le_bytes());
            hash.update(part.as_bytes());
        }
    }
    println!(
        "cargo:rustc-env=PHYZOME_ENGINE={}",
        hash.finalize().to_hex()
    );
}
