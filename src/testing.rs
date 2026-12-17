//! The test scores in `tests/scores/`, for unit tests. Each is written by the
//! binary itself from a recipe in `tests/scores.rs`; `tests/scores/README.md`
//! says what each one exercises.
use crate::model::Project;

/// A test score by name, read as `inspect` reads a project file.
pub(crate) fn score(name: &str) -> Project {
    let text = match name {
        "ensemble" => include_str!("../tests/scores/ensemble.json"),
        "analog" => include_str!("../tests/scores/analog.json"),
        "motion" => include_str!("../tests/scores/motion.json"),
        "hot" => include_str!("../tests/scores/hot.json"),
        "memory" => include_str!("../tests/scores/memory.json"),
        _ => panic!("no test score {name}"),
    };
    crate::store::parse(text.as_bytes()).unwrap()
}

/// The seven original voices (kick, bass, snare, hat, pad, pluck, lead), in
/// that order, four bars at 120 BPM.
pub(crate) fn ensemble() -> Project {
    score("ensemble")
}
