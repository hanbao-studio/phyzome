//! `skill install`, `skill uninstall` and `skill targets` in a temporary home:
//! the marker rule in every folder, homes that do not exist, forced
//! replacement, dry runs, links, idempotence and the one-copy-per-agent rule
//! of `detected`.
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Home {
    _temp: tempfile::TempDir,
    home: PathBuf,
}

impl Home {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        Home { _temp: temp, home }
    }

    fn run(&self, args: &[&str]) -> (i32, Value) {
        let out = Command::new(env!("CARGO_BIN_EXE_phyzome"))
            .current_dir(&self.home)
            .env("HOME", &self.home)
            .args(args)
            .output()
            .unwrap();
        let code = out.status.code().unwrap();
        let bytes = if code == 0 { out.stdout } else { out.stderr };
        (code, serde_json::from_slice(&bytes).unwrap())
    }

    fn ok(&self, args: &[&str]) -> Value {
        let (code, v) = self.run(args);
        assert_eq!(code, 0, "{args:?}: {v}");
        v
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.home.join(rel)
    }

    fn files(&self) -> Vec<String> {
        fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
            for e in fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                let rel = p.strip_prefix(root).unwrap().display().to_string();
                if p.is_dir() && !p.is_symlink() {
                    out.push(format!("{rel}/"));
                    walk(root, &p, out);
                } else {
                    out.push(rel);
                }
            }
        }
        let mut out = vec![];
        walk(&self.home, &self.home, &mut out);
        out.sort();
        out
    }
}

fn printed() -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_phyzome"))
        .arg("skill")
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap()
}

const CLAUDE: &str = ".claude/skills/phyzome/SKILL.md";
const CODEX: &str = ".agents/skills/phyzome/SKILL.md";
const OPENCODE: &str = ".config/opencode/skills/phyzome/SKILL.md";

#[test]
fn installs_into_a_named_agent_and_the_file_is_the_printed_skill_plus_the_marker() {
    let h = Home::new();
    fs::create_dir(h.path(".claude")).unwrap();
    let r = h.ok(&["skill", "install", "claude"]);
    assert_eq!(r["results"][0]["action"], "written");
    let text = fs::read_to_string(h.path(CLAUDE)).unwrap();
    let skill = printed();
    assert!(text.starts_with(&skill));
    let marker = &text[skill.len()..];
    assert!(marker.starts_with("<!-- phyzome-skill:") && marker.ends_with("-->\n"));
    assert_eq!(marker.lines().count(), 1);
    assert_eq!(r["marker"].as_str().unwrap(), marker.trim_end());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(h.path(CLAUDE)).unwrap().permissions().mode() & 0o777,
            0o644
        );
    }
    // Idempotent: nothing is rewritten.
    let before = fs::metadata(h.path(CLAUDE)).unwrap().modified().unwrap();
    let again = h.ok(&["skill", "install", "claude"]);
    assert_eq!(again["results"][0]["action"], "unchanged");
    assert_eq!(again["results"][0]["changed"], false);
    assert_eq!(
        fs::metadata(h.path(CLAUDE)).unwrap().modified().unwrap(),
        before
    );
    // Nothing but the skill folder was written; no temporary file is left.
    assert_eq!(
        h.files(),
        [
            ".claude/",
            ".claude/skills/",
            ".claude/skills/phyzome/",
            ".claude/skills/phyzome/SKILL.md"
        ]
    );
    // targets reports it.
    let t = h.ok(&["skill", "targets"]);
    let row = &t["targets"].as_array().unwrap()[0];
    assert_eq!(row["agent"], "claude");
    assert_eq!(row["state"], "installed");
}

#[test]
fn a_missing_agent_home_is_refused_unless_asked_to_create_it() {
    let h = Home::new();
    for agent in ["claude", "codex", "opencode"] {
        let (code, e) = h.run(&["skill", "install", agent]);
        assert_eq!(code, 1, "{agent}");
        assert!(
            e["error"].as_str().unwrap().contains("--create-home"),
            "{e}"
        );
    }
    assert!(h.files().is_empty(), "{:?}", h.files());
    // Dry run with --create-home: reports, writes nothing.
    let r = h.ok(&["skill", "install", "codex", "--create-home", "--dry-run"]);
    assert_eq!(r["results"][0]["changed"], false);
    assert!(h.files().is_empty());
    let r = h.ok(&["skill", "install", "codex", "--create-home"]);
    assert_eq!(r["results"][0]["action"], "written");
    assert!(h.path(CODEX).is_file() && h.path(".codex").is_dir());
}

#[test]
fn a_file_without_the_marker_is_never_touched_without_force() {
    let h = Home::new();
    fs::create_dir_all(h.path(".config/opencode/skills/phyzome")).unwrap();
    let own = "---\nname: phyzome\ndescription: my own notes\n---\nMine.\n";
    fs::write(h.path(OPENCODE), own).unwrap();
    let (code, e) = h.run(&["skill", "install", "opencode"]);
    assert_eq!(code, 1);
    let msg = e["error"].as_str().unwrap();
    assert!(
        msg.contains("not written by PHYZOME") && msg.contains("--force"),
        "{msg}"
    );
    assert_eq!(fs::read_to_string(h.path(OPENCODE)).unwrap(), own);
    let (code, _) = h.run(&["skill", "uninstall", "opencode"]);
    assert_eq!(code, 1);
    assert_eq!(fs::read_to_string(h.path(OPENCODE)).unwrap(), own);
    // Forced: says what it replaced.
    let r = h.ok(&["skill", "install", "opencode", "--force"]);
    let res = &r["results"][0];
    assert_eq!(res["action"], "replaced");
    assert_eq!(res["previous"]["marked"], false);
    assert_eq!(res["previous"]["bytes"], own.len());
    assert_eq!(res["previous"]["name"], "phyzome");
    assert!(
        fs::read_to_string(h.path(OPENCODE))
            .unwrap()
            .starts_with(&printed())
    );
    // Now marked: uninstall removes it and the empty folder, not the home.
    let r = h.ok(&["skill", "uninstall", "opencode"]);
    assert_eq!(r["results"][0]["action"], "removed");
    assert!(!h.path(".config/opencode/skills/phyzome").exists());
    // Folders left empty go too, up to the agent's own directory.
    assert!(!h.path(".config/opencode/skills").exists());
    assert!(h.path(".config/opencode").is_dir());
}

#[test]
fn a_marked_copy_from_another_version_is_updated() {
    let h = Home::new();
    fs::create_dir_all(h.path(".claude/skills/phyzome")).unwrap();
    // The marker an earlier installer wrote counts as PHYZOME's.
    fs::write(
        h.path(CLAUDE),
        "---\nname: phyzome\ndescription: old\n---\nold\n<!-- phyzome-installer: written by the PHYZOME installer and replaced on every install. Delete this line to keep your own edits. -->\n",
    )
    .unwrap();
    let r = h.ok(&["skill", "install", "claude"]);
    assert_eq!(r["results"][0]["action"], "updated");
    assert!(
        fs::read_to_string(h.path(CLAUDE))
            .unwrap()
            .starts_with(&printed())
    );
}

#[test]
fn links_are_never_written_through() {
    let h = Home::new();
    fs::create_dir_all(h.path(".claude/skills")).unwrap();
    fs::create_dir_all(h.path("elsewhere")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(h.path("elsewhere"), h.path(".claude/skills/phyzome")).unwrap();
        let (code, e) = h.run(&["skill", "install", "claude", "--force"]);
        assert_eq!(code, 1);
        assert!(e["error"].as_str().unwrap().contains("symbolic link"));
        assert!(fs::read_dir(h.path("elsewhere")).unwrap().next().is_none());
        fs::remove_file(h.path(".claude/skills/phyzome")).unwrap();
        // A linked SKILL.md: refused, and with --force the link itself is
        // replaced while its target is left alone.
        fs::create_dir_all(h.path(".claude/skills/phyzome")).unwrap();
        fs::write(h.path("elsewhere/mine.md"), "mine").unwrap();
        std::os::unix::fs::symlink(h.path("elsewhere/mine.md"), h.path(CLAUDE)).unwrap();
        let (code, _) = h.run(&["skill", "install", "claude"]);
        assert_eq!(code, 1);
        let r = h.ok(&["skill", "install", "claude", "--force"]);
        assert_eq!(r["results"][0]["action"], "replaced");
        assert!(!h.path(CLAUDE).is_symlink());
        assert_eq!(
            fs::read_to_string(h.path("elsewhere/mine.md")).unwrap(),
            "mine"
        );
    }
}

#[test]
fn detected_installs_one_copy_per_agent_found() {
    // No agent: nothing written, nothing refused.
    let h = Home::new();
    let r = h.ok(&["skill", "install", "detected"]);
    assert!(
        r["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["action"] == "skipped")
    );
    assert!(h.files().is_empty());

    // OpenCode alone: its own folder.
    let h = Home::new();
    fs::create_dir_all(h.path(".config/opencode")).unwrap();
    h.ok(&["skill", "install", "detected"]);
    assert!(h.path(OPENCODE).is_file());
    assert!(!h.path(".claude").exists() && !h.path(".agents").exists());

    // Claude Code and Codex appear later: their folders, and OpenCode's own
    // marked copy goes, since OpenCode reads both of those.
    fs::create_dir_all(h.path(".claude")).unwrap();
    fs::create_dir_all(h.path(".codex")).unwrap();
    let r = h.ok(&["skill", "install", "detected"]);
    let actions: Vec<&str> = r["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, ["written", "written", "removed"]);
    assert!(h.path(CLAUDE).is_file() && h.path(CODEX).is_file() && !h.path(OPENCODE).exists());
    // Again: a no-op.
    let r = h.ok(&["skill", "install", "detected"]);
    let actions: Vec<&str> = r["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, ["unchanged", "unchanged", "skipped"]);

    // An unmarked file is reported, not refused, and left alone.
    let h = Home::new();
    fs::create_dir_all(h.path(".claude/skills/phyzome")).unwrap();
    fs::write(h.path(CLAUDE), "mine").unwrap();
    let r = h.ok(&["skill", "install", "detected"]);
    assert_eq!(r["results"][0]["action"], "left_alone");
    assert_eq!(fs::read_to_string(h.path(CLAUDE)).unwrap(), "mine");
    // detected never forces and never creates a home.
    let (code, _) = h.run(&["skill", "install", "detected", "--force"]);
    assert_eq!(code, 1);
    let (code, _) = h.run(&["skill", "install", "detected", "--create-home"]);
    assert_eq!(code, 1);
}

#[test]
fn a_directory_target_and_bad_arguments() {
    let h = Home::new();
    let (code, _) = h.run(&["skill", "install", "--dir", "skills"]);
    assert_eq!(code, 1, "a missing --dir folder needs --create-home");
    let r = h.ok(&["skill", "install", "--dir", "skills", "--create-home"]);
    assert_eq!(r["results"][0]["action"], "written");
    assert!(h.path("skills/phyzome/SKILL.md").is_file());
    let r = h.ok(&["skill", "uninstall", "--dir", "skills", "--dry-run"]);
    assert_eq!(r["results"][0]["action"], "removed");
    assert!(
        h.path("skills/phyzome/SKILL.md").is_file(),
        "a dry run removes nothing"
    );
    for bad in [
        &["skill", "install"][..],
        &["skill", "install", "vim"],
        &["skill", "install", "claude", "codex"],
        &["skill", "install", "claude", "--dir", "x"],
        &["skill", "install", "claude", "--bogus"],
        &["skill", "uninstall", "claude", "--force"],
        &["skill", "install", "--dir"],
    ] {
        let (code, e) = h.run(bad);
        assert_eq!(code, 1, "{bad:?}");
        assert!(e["error"].is_string());
    }
}

#[test]
fn detected_reports_a_path_through_a_file_and_carries_on() {
    let h = Home::new();
    fs::create_dir_all(h.path(".claude")).unwrap();
    fs::write(h.path(".claude/skills"), "not a folder").unwrap();
    fs::create_dir_all(h.path(".codex")).unwrap();
    let r = h.ok(&["skill", "install", "detected"]);
    let res = r["results"].as_array().unwrap();
    assert_eq!(res[0]["action"], "left_alone", "{r}");
    assert!(
        res[0]["message"]
            .as_str()
            .unwrap()
            .contains(".claude/skills"),
        "{r}"
    );
    assert_eq!(res[1]["action"], "written");
    assert!(h.path(CODEX).is_file());
    assert_eq!(
        fs::read_to_string(h.path(".claude/skills")).unwrap(),
        "not a folder"
    );
    // uninstall all reports the same problem instead of failing.
    let r = h.ok(&["skill", "uninstall", "all"]);
    assert_eq!(r["results"][0]["action"], "left_alone", "{r}");
    assert_eq!(r["results"][1]["action"], "removed");
}

#[test]
fn a_dry_run_names_the_copies_opencode_will_read() {
    let h = Home::new();
    for d in [".claude", ".codex", ".config/opencode"] {
        fs::create_dir_all(h.path(d)).unwrap();
    }
    let r = h.ok(&["skill", "install", "detected", "--dry-run"]);
    let msg = r["results"][2]["message"].as_str().unwrap();
    assert!(msg.contains(CLAUDE) && msg.contains(CODEX), "{msg}");
    assert!(!msg.ends_with("reads "), "{msg}");
    assert_eq!(
        h.files(),
        [".claude/", ".codex/", ".config/", ".config/opencode/"]
    );
}

#[test]
fn created_folders_are_reported_and_removed_again_when_empty() {
    let h = Home::new();
    fs::create_dir_all(h.path(".codex")).unwrap();
    let r = h.ok(&["skill", "install", "codex"]);
    let created: Vec<&str> = r["results"][0]["created_folders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let want: Vec<String> = [".agents", ".agents/skills", ".agents/skills/phyzome"]
        .iter()
        .map(|p| h.path(p).display().to_string())
        .collect();
    assert_eq!(created, want);
    assert!(
        r["results"][0]["message"]
            .as_str()
            .unwrap()
            .contains("folders created")
    );
    let r = h.ok(&["skill", "uninstall", "codex"]);
    assert_eq!(
        r["results"][0]["removed_folders"].as_array().unwrap().len(),
        3,
        "{r}"
    );
    assert_eq!(h.files(), [".codex/"]);
    // A folder that still holds something stays.
    let h = Home::new();
    fs::create_dir_all(h.path(".claude/skills/other")).unwrap();
    h.ok(&["skill", "install", "claude"]);
    h.ok(&["skill", "uninstall", "claude"]);
    assert_eq!(
        h.files(),
        [".claude/", ".claude/skills/", ".claude/skills/other/"]
    );
}

#[test]
fn only_a_marker_on_the_last_line_counts() {
    let h = Home::new();
    fs::create_dir_all(h.path(".claude/skills/phyzome")).unwrap();
    let quoted = "---\nname: phyzome\ndescription: notes\n---\nAn example of the marker:\n<!-- phyzome-skill: written by PHYZOME -->\nMy own text after it.\n";
    fs::write(h.path(CLAUDE), quoted).unwrap();
    let (code, _) = h.run(&["skill", "install", "claude"]);
    assert_eq!(code, 1);
    assert_eq!(fs::read_to_string(h.path(CLAUDE)).unwrap(), quoted);
}
