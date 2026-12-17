//! Guards on code layout that measurably affects render speed.
//!
//! When the compiler inlined `voices::perform` into its caller, every
//! render became about a tenth slower with no change to any audio code.
//! `#[inline(never)]` on `perform` keeps it out of line without changing a
//! sample. This test only checks that the attribute is still there; timing a
//! reprint and an audition before and after is the real guard, and is worth
//! doing after any change to the crate's size or structure.

#[test]
fn voices_perform_stays_out_of_line() {
    let source = include_str!("../src/audio/voices.rs");
    let at = source
        .find("pub(super) fn perform(")
        .expect("voices::perform exists");
    let before = &source[..at];
    let attribute = before
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with("//"))
        .unwrap_or("");
    assert_eq!(
        attribute.trim(),
        "#[inline(never)]",
        "voices::perform lost #[inline(never)]: see tests/layout.rs"
    );
}
