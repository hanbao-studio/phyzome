//! `phyzome licences` carries PHYZOME's licences and the notices of every
//! package built into the binary, so they travel with it. The notices are
//! THIRD-PARTY-LICENSES, which scripts/licences.py writes from Cargo.lock and
//! the package sources (its `check` proves the file equals a fresh
//! generation); here the binary's text is pinned to the files, and the
//! file's package list to Cargo.lock, so neither can go stale unnoticed.
mod common;

use std::collections::BTreeSet;

const MIT: &str = include_str!("../LICENSE-MIT");
const APACHE: &str = include_str!("../LICENSE-APACHE");
const NOTICES: &str = include_str!("../THIRD-PARTY-LICENSES");
const LOCK: &str = include_str!("../Cargo.lock");

fn printed(word: &str) -> String {
    let temp = tempfile::tempdir().unwrap();
    let out = common::phyzome(temp.path()).arg(word).output().unwrap();
    assert!(
        out.status.success(),
        "{word}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty(), "{word}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn licences_prints_both_licences_and_every_notice_exactly() {
    let text = printed("licences");
    assert_eq!(printed("licenses"), text, "both spellings print the same");
    assert!(text.starts_with("# PHYZOME licences\n"));
    for (name, body) in [
        ("LICENSE-MIT", MIT),
        ("LICENSE-APACHE", APACHE),
        ("THIRD-PARTY-LICENSES", NOTICES),
    ] {
        let block = format!("## {name}\n\n```text\n{body}```\n");
        assert!(text.contains(&block), "{name} is not printed exactly");
        assert!(!body.contains("```"), "{name} would break its fence");
    }
    // The copyright holder line sits in LICENSE-MIT alone.
    assert!(MIT.contains("Copyright (c) The PHYZOME Authors"));
}

#[test]
fn the_notices_list_exactly_the_packages_of_the_lockfile() {
    let mut locked = BTreeSet::new();
    for block in LOCK.split("[[package]]").skip(1) {
        let field = |key: &str| {
            block
                .lines()
                .find_map(|l| l.strip_prefix(&format!("{key} = \"")))
                .and_then(|v| v.strip_suffix('"'))
                .unwrap()
                .to_string()
        };
        if field("name") != "phyzome" {
            locked.insert(format!("{} {}", field("name"), field("version")));
        }
    }
    let section = NOTICES
        .split("\nPackages\n--------\n")
        .nth(1)
        .and_then(|s| s.split("\nLicence and notice texts\n").next())
        .expect("the notices' package list");
    let listed: BTreeSet<String> = section
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with(' '))
        .map(str::to_string)
        .collect();
    assert_eq!(
        listed, locked,
        "THIRD-PARTY-LICENSES is stale: run python3 scripts/licences.py write"
    );
    assert!(NOTICES.contains("It does not cover the Rust standard library"));
}
