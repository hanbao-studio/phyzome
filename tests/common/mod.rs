//! Spawn the binary without touching the user's stem cache.
use std::{path::Path, process::Command};

/// Every spawned binary gets a private cache below the test's own temporary
/// directory and none of the caller's cache settings.
#[allow(dead_code)]
pub fn phyzome(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_phyzome"));
    cmd.current_dir(dir)
        .env("PHYZOME_CACHE_DIR", dir.join(".phyzome-cache"));
    for var in [
        "PHYZOME_CACHE",
        "PHYZOME_CACHE_LOG",
        "PHYZOME_CACHE_MAX_BYTES",
    ] {
        cmd.env_remove(var);
    }
    cmd
}

/// A test score in `tests/scores/` (its README says what each is for).
#[allow(dead_code)]
pub fn score_path(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/scores")
        .join(format!("{name}.json"))
}

/// A test score as a project value, exactly as its file holds it.
#[allow(dead_code)]
pub fn project(name: &str) -> phyzome::model::Project {
    serde_json::from_slice(&std::fs::read(score_path(name)).unwrap()).unwrap()
}

/// Copy a test score into `dir` as `file`, as a new project file.
#[allow(dead_code)]
pub fn copy_score(dir: &Path, name: &str, file: &str) {
    std::fs::copy(score_path(name), dir.join(file)).unwrap();
}
