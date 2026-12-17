//! `skill install`, `skill uninstall` and `skill targets`: write the skill
//! that `phyzome skill` prints into an agent's own skill folder, only when
//! asked. Nothing else in PHYZOME writes outside the paths it is given.
//!
//! The rule for every folder: PHYZOME replaces or removes only a `SKILL.md`
//! that carries its marker line, which it writes as the file's last line. A
//! file without it was not written by PHYZOME (or its owner deleted the line
//! to keep their edits) and is left alone unless `--force` is given, and then
//! the response says what it replaced. The installer calls this command, so
//! the two follow one rule.
use crate::guide;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// The marker line. The installed file is exactly `phyzome skill`'s output
/// followed by this line and a newline.
pub(crate) const MARKER: &str = "<!-- phyzome-skill: written by PHYZOME (phyzome skill install, or its installer) and replaced on upgrade. Delete this line to keep your own edits; PHYZOME then leaves this file alone. -->";
/// Lines that mark a file as PHYZOME's: this marker, and the one an earlier
/// installer wrote before this command existed.
const MARKS: [&str; 2] = ["<!-- phyzome-skill:", "<!-- phyzome-installer:"];
/// A skill file larger than this is not one PHYZOME wrote.
const MAX_READ: u64 = 1 << 20;
/// The skill's folder name, which must equal its front matter `name`.
const NAME: &str = "phyzome";

/// An agent PHYZOME knows: where its skills live and which directory shows
/// that it is installed. Paths are relative to the home directory.
struct Agent {
    name: &'static str,
    /// The agent's own directory. Its presence means the agent is installed.
    home: &'static str,
    /// The folder that holds `<skill name>/SKILL.md`.
    skills: &'static str,
    /// Agents that read that folder, from their documentation.
    read_by: &'static [&'static str],
}

/// Claude Code reads `~/.claude/skills`; Codex reads `~/.agents/skills` for
/// user skills (OpenAI's Codex documentation); OpenCode reads
/// both of those and its own `~/.config/opencode/skills`.
const AGENTS: [Agent; 3] = [
    Agent {
        name: "claude",
        home: ".claude",
        skills: ".claude/skills",
        read_by: &["Claude Code", "OpenCode"],
    },
    Agent {
        name: "codex",
        home: ".codex",
        skills: ".agents/skills",
        read_by: &["Codex", "OpenCode"],
    },
    Agent {
        name: "opencode",
        home: ".config/opencode",
        skills: ".config/opencode/skills",
        read_by: &["OpenCode"],
    },
];

/// The installed text: the printed skill, then the marker line.
pub(crate) fn installed_text() -> String {
    format!("{}{MARKER}\n", guide::SKILL)
}

/// PHYZOME writes its marker as the file's last line; a marker-like line
/// anywhere else (a quoted example, say) does not count.
fn marked(text: &str) -> bool {
    text.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .is_some_and(|l| MARKS.iter().any(|m| l.starts_with(m)))
}

fn home() -> Result<PathBuf, String> {
    match std::env::var_os("HOME") {
        Some(h) if !h.is_empty() && Path::new(&h).is_absolute() => Ok(PathBuf::from(h)),
        _ => Err("HOME is not set to an absolute directory, so the agent folders cannot be found; pass --dir DIR instead".into()),
    }
}

/// One place a skill can go.
struct Place {
    target: String,
    /// Nothing at or above this is ever removed: the home directory, or
    /// the folder given with --dir.
    top: PathBuf,
    /// Must exist before anything is written, unless `--create-home`.
    home: PathBuf,
    /// `<skills>/phyzome`.
    folder: PathBuf,
}

impl Place {
    fn file(&self) -> PathBuf {
        self.folder.join("SKILL.md")
    }
}

/// What is at the skill file now.
enum Found {
    Absent,
    /// A regular file, with its text if it could be read as UTF-8.
    File {
        text: Option<String>,
        bytes: u64,
    },
    /// A symbolic link, a directory or anything else.
    Other(&'static str),
}

fn found(path: &Path) -> Result<Found, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Found::Absent),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let kind = meta.file_type();
    if kind.is_symlink() {
        return Ok(Found::Other("a symbolic link"));
    }
    if kind.is_dir() {
        return Ok(Found::Other("a directory"));
    }
    if !kind.is_file() {
        return Ok(Found::Other("not a regular file"));
    }
    let text = if meta.len() <= MAX_READ {
        fs::read(path).ok().and_then(|b| String::from_utf8(b).ok())
    } else {
        None
    };
    Ok(Found::File {
        text,
        bytes: meta.len(),
    })
}

/// The skill folder must be a real directory (or absent): writing through a
/// link could put the file anywhere.
fn check_folder(folder: &Path) -> Result<(), String> {
    match fs::symlink_metadata(folder) {
        Ok(m) if m.file_type().is_symlink() => Err(format!(
            "{} is a symbolic link; PHYZOME writes only into a real folder. Remove the link to install there",
            folder.display()
        )),
        Ok(m) if !m.is_dir() => Err(format!(
            "{} is not a directory; move it away to install the skill there",
            folder.display()
        )),
        _ => Ok(()),
    }
}

/// Write `data` to `path` atomically: a temporary file in the same folder,
/// synced, mode 0644, renamed over the destination.
fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    let dir = path.parent().expect("a skill file has a folder");
    let fail = |e: &dyn std::fmt::Display| format!("could not write {}: {e}", path.display());
    let mut tmp = tempfile::Builder::new()
        .prefix(".SKILL.md.")
        .tempfile_in(dir)
        .map_err(|e| fail(&e))?;
    tmp.write_all(data).map_err(|e| fail(&e))?;
    tmp.as_file().sync_all().map_err(|e| fail(&e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o644)).map_err(|e| fail(&e))?;
    }
    tmp.persist(path).map_err(|e| fail(&e.error))?;
    // Make the rename itself durable where the platform allows it.
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Flags {
    create_home: bool,
    force: bool,
    dry_run: bool,
    /// For `detected`: report problems instead of failing.
    lenient: bool,
}

fn result(place: &Place, action: &str, changed: bool, message: String) -> Value {
    json!({"target": place.target, "file": place.file().display().to_string(),
           "action": action, "changed": changed, "message": message})
}

/// Install into one place. In lenient mode (`detected`) every problem with
/// one place, a refusal or an I/O error such as a path through a regular
/// file, is reported as `left_alone` with its reason, so the other agents are
/// still attempted and what was already written is still reported.
fn install_one(place: &Place, f: Flags) -> Result<Value, String> {
    match install_strict(place, f) {
        Err(msg) if f.lenient => Ok(result(place, "left_alone", false, msg)),
        other => other,
    }
}

/// The folders from `folder` up that do not exist yet, outermost first.
fn missing_folders(folder: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = folder
        .ancestors()
        .take_while(|p| fs::symlink_metadata(p).is_err())
        .map(Path::to_path_buf)
        .collect();
    out.reverse();
    out
}

fn install_strict(place: &Place, f: Flags) -> Result<Value, String> {
    let file = place.file();
    let shown = file.display();
    let would = if f.dry_run { "would be " } else { "" };
    let home_exists = place.home.is_dir();
    if !home_exists && !f.create_home {
        if f.lenient {
            let msg = format!(
                "{} not found ({} does not exist), so no skill was written for it; `phyzome skill install {} --create-home` writes it anyway",
                place.target,
                place.home.display(),
                place.target
            );
            return Ok(result(place, "skipped", false, msg));
        }
        return Err(format!(
            "{} does not exist, so the skill was not installed for {}; pass --create-home to create it",
            place.home.display(),
            place.target
        ));
    }
    if let Err(msg) = check_folder(&place.folder) {
        return if f.lenient {
            Ok(result(place, "left_alone", false, msg))
        } else {
            Err(msg)
        };
    }
    let text = installed_text();
    let mut previous = Value::Null;
    let action = match found(&file)? {
        Found::Absent => "written",
        Found::File {
            text: Some(old), ..
        } if old == text => {
            return Ok(result(
                place,
                "unchanged",
                false,
                format!("skill up to date: {shown}"),
            ));
        }
        Found::File {
            text: Some(old), ..
        } if marked(&old) => "updated",
        Found::File { text: old, bytes } => {
            let name = old.as_deref().and_then(front_matter_name);
            if !f.force {
                let msg = format!(
                    "left {shown} alone: it was not written by PHYZOME (no marker line){}. Pass --force to replace it, or move it away",
                    name.map(|n| format!("; its skill name is {n:?}"))
                        .unwrap_or_default()
                );
                return if f.lenient {
                    Ok(result(place, "left_alone", false, msg))
                } else {
                    Err(msg)
                };
            }
            previous = json!({"bytes": bytes, "marked": false, "name": name});
            "replaced"
        }
        Found::Other(what) => {
            if !f.force || what != "a symbolic link" {
                let msg = format!(
                    "left {shown} alone: it is {what}{}",
                    if what == "a symbolic link" {
                        ", not a file PHYZOME wrote. Pass --force to replace the link (its target is left alone)"
                    } else {
                        "; move it away to install the skill there"
                    }
                );
                return if f.lenient {
                    Ok(result(place, "left_alone", false, msg))
                } else {
                    Err(msg)
                };
            }
            previous = json!({"link": fs::read_link(&file).ok().map(|p| p.display().to_string())});
            "replaced"
        }
    };
    let created = missing_folders(&place.folder);
    if !f.dry_run {
        if !home_exists {
            fs::create_dir_all(&place.home)
                .map_err(|e| format!("could not create {}: {e}", place.home.display()))?;
        }
        fs::create_dir_all(&place.folder)
            .map_err(|e| format!("could not create {}: {e}", place.folder.display()))?;
        write_atomic(&file, text.as_bytes())?;
    }
    let made = if created.is_empty() {
        String::new()
    } else {
        format!(
            " ({} created: {})",
            if f.dry_run { "would be" } else { "folders" },
            created
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let message = match action {
        "written" => format!("skill {would}installed: {shown}{made}"),
        "updated" => format!("skill {would}updated: {shown}"),
        _ => format!(
            "{shown} {would}replaced (it had no PHYZOME marker; was {previous}) with the PHYZOME skill"
        ),
    };
    let mut r = result(place, action, !f.dry_run, message);
    if !previous.is_null() {
        r["previous"] = previous;
    }
    if !home_exists {
        r["created_home"] = json!(place.home.display().to_string());
    }
    r["created_folders"] = json!(
        created
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
    );
    Ok(r)
}

/// Remove from one place. Only a marked regular file is removed; in lenient
/// mode any problem is reported as `left_alone`, as for install.
fn uninstall_one(place: &Place, f: Flags, why: &str) -> Result<Value, String> {
    match uninstall_strict(place, f, why) {
        Err(msg) if f.lenient => Ok(result(place, "left_alone", false, msg)),
        other => other,
    }
}

fn uninstall_strict(place: &Place, f: Flags, why: &str) -> Result<Value, String> {
    let file = place.file();
    let shown = file.display();
    match found(&file)? {
        Found::Absent => Ok(result(
            place,
            "absent",
            false,
            format!("no skill at {shown}"),
        )),
        Found::File {
            text: Some(old), ..
        } if marked(&old) => {
            let mut removed_folders = vec![];
            if !f.dry_run {
                fs::remove_file(&file).map_err(|e| format!("could not remove {shown}: {e}"))?;
                // The skill folder and the folders above it that are now
                // empty (such as ~/.agents/skills and ~/.agents, which an
                // install may have created), up to but never including the
                // agent's own directory or the home directory.
                for dir in place.folder.ancestors() {
                    if dir == place.home || dir == place.top || !dir.starts_with(&place.top) {
                        break;
                    }
                    if fs::remove_dir(dir).is_err() {
                        break;
                    }
                    removed_folders.push(dir.display().to_string());
                }
            }
            let would = if f.dry_run { "would be " } else { "" };
            let mut r = result(
                place,
                "removed",
                !f.dry_run,
                format!("skill {would}removed: {shown}{why}"),
            );
            r["removed_folders"] = json!(removed_folders);
            Ok(r)
        }
        _ => {
            let msg = format!(
                "left {shown} alone: it was not written by PHYZOME (no marker line), so PHYZOME never removes it"
            );
            if f.lenient {
                Ok(result(place, "left_alone", false, msg))
            } else {
                Err(msg)
            }
        }
    }
}

/// The `name:` of a skill file's front matter, for a refusal's message.
fn front_matter_name(text: &str) -> Option<String> {
    let body = text.strip_prefix("---\n")?;
    let end = body.find("\n---")?;
    body[..end]
        .lines()
        .find_map(|l| l.strip_prefix("name:"))
        .map(|n| crate::model::clip(n.trim()))
}

fn agent_place(home: &Path, agent: &Agent) -> Place {
    Place {
        top: home.to_path_buf(),
        target: agent.name.into(),
        home: home.join(agent.home),
        folder: home.join(agent.skills).join(NAME),
    }
}

fn dir_place(dir: &str) -> Result<Place, String> {
    let dir = Path::new(dir);
    let dir = if dir.is_absolute() {
        dir.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("the current directory: {e}"))?
            .join(dir)
    };
    Ok(Place {
        top: dir.clone(),
        target: "dir".into(),
        folder: dir.join(NAME),
        home: dir,
    })
}

const AGENT_NAMES: &str = "claude, codex, opencode";

fn usage() -> String {
    format!(
        "skill install AGENT|--dir DIR [--create-home] [--force] [--dry-run] and skill uninstall AGENT|--dir DIR [--dry-run]: AGENT is one of {AGENT_NAMES}, detected (install) or all (uninstall); DIR is a skills folder, and the skill goes in DIR/{NAME}/SKILL.md"
    )
}

/// Parse `TARGET` or `--dir DIR` and the flags.
fn parse(
    args: &[String],
    allowed: &[&str],
) -> Result<(Option<String>, Option<String>, Flags), String> {
    let mut target = None;
    let mut dir = None;
    let mut f = Flags {
        create_home: false,
        force: false,
        dry_run: false,
        lenient: false,
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let seen = |set: bool| {
            if set {
                Err(format!("{a} is given twice; {}", usage()))
            } else {
                Ok(true)
            }
        };
        match a {
            "--create-home" if allowed.contains(&a) => f.create_home = seen(f.create_home)?,
            "--force" if allowed.contains(&a) => f.force = seen(f.force)?,
            "--dry-run" => f.dry_run = seen(f.dry_run)?,
            "--dir" => {
                let Some(d) = args.get(i + 1).filter(|d| !d.is_empty()) else {
                    return Err(format!("--dir needs a directory; {}", usage()));
                };
                if dir.replace(d.clone()).is_some() {
                    return Err(format!("--dir is given twice; {}", usage()));
                }
                i += 1;
            }
            _ if a.starts_with('-') => {
                return Err(format!(
                    "unknown option {}; {}",
                    crate::model::clip(a),
                    usage()
                ));
            }
            _ => {
                if target.replace(a.to_string()).is_some() {
                    return Err(format!("one target at a time; {}", usage()));
                }
            }
        }
        i += 1;
    }
    match (&target, &dir) {
        (None, None) => Err(format!("name a target; {}", usage())),
        (Some(_), Some(_)) => Err(format!("give an agent or --dir, not both; {}", usage())),
        _ => Ok((target, dir, f)),
    }
}

fn find_agent(name: &str, extra: &str) -> Result<&'static Agent, String> {
    AGENTS.iter().find(|a| a.name == name).ok_or_else(|| {
        format!(
            "unknown agent: {}; the agents are {AGENT_NAMES}{extra}, or use --dir DIR",
            crate::model::clip(name)
        )
    })
}

fn report(command: &str, dry_run: bool, results: Vec<Value>) -> Value {
    json!({"ok": true, "command": command, "dry_run": dry_run, "results": results,
           "installed_text": "phyzome skill's output followed by the marker line",
           "marker": MARKER})
}

/// `skill install ...`
pub(crate) fn install(args: &[String]) -> Result<Value, String> {
    let (target, dir, mut f) = parse(args, &["--create-home", "--force"])?;
    if let Some(d) = dir {
        let place = dir_place(&d)?;
        return Ok(report(
            "skill install",
            f.dry_run,
            vec![install_one(&place, f)?],
        ));
    }
    let target = target.unwrap();
    let home = home()?;
    if target != "detected" {
        let agent = find_agent(&target, ", or detected")?;
        let place = agent_place(&home, agent);
        return Ok(report(
            "skill install",
            f.dry_run,
            vec![install_one(&place, f)?],
        ));
    }
    if f.create_home || f.force {
        return Err("detected installs only for agents whose own directory exists and never replaces a file PHYZOME did not write: --create-home and --force need a named agent".into());
    }
    // Every agent found on this machine. One copy per agent: OpenCode reads
    // the Claude Code and Codex folders too, so its own folder gets a copy
    // only when neither of those has a phyzome skill (a second copy would
    // repeat the name, which OpenCode warns against).
    f.lenient = true;
    let mut results = vec![];
    for agent in &AGENTS[..2] {
        results.push(install_one(&agent_place(&home, agent), f)?);
    }
    let opencode = agent_place(&home, &AGENTS[2]);
    // The files OpenCode will read after this run: those that exist, and in
    // a dry run those this run would write.
    let shared: Vec<PathBuf> = AGENTS[..2]
        .iter()
        .zip(&results)
        .map(|(a, r)| (agent_place(&home, a).file(), r))
        .filter(|(p, r)| {
            fs::symlink_metadata(p).is_ok()
                || (f.dry_run && matches!(r["action"].as_str(), Some("written" | "replaced")))
        })
        .map(|(p, _)| p)
        .collect();
    let covered = !shared.is_empty();
    if !opencode.home.is_dir() {
        results.push(result(
            &opencode,
            "skipped",
            false,
            format!(
                "opencode not found ({} does not exist), so no skill was written for it; `phyzome skill install opencode --create-home` writes it anyway",
                opencode.home.display()
            ),
        ));
    } else if covered {
        let why = format!(
            " (OpenCode already reads the skill from {})",
            shared
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(" and ")
        );
        let mut r = uninstall_one(&opencode, f, &why)?;
        if r["action"] == "absent" {
            r["action"] = json!("skipped");
            r["message"] = json!(format!(
                "no copy needed in {}: OpenCode reads {}",
                opencode.folder.display(),
                shared
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(" and ")
            ));
        }
        results.push(r);
    } else {
        results.push(install_one(&opencode, f)?);
    }
    Ok(report("skill install", f.dry_run, results))
}

/// `skill uninstall ...`
pub(crate) fn uninstall(args: &[String]) -> Result<Value, String> {
    let (target, dir, mut f) = parse(args, &[])?;
    if let Some(d) = dir {
        let place = dir_place(&d)?;
        return Ok(report(
            "skill uninstall",
            f.dry_run,
            vec![uninstall_one(&place, f, "")?],
        ));
    }
    let target = target.unwrap();
    let home = home()?;
    if target == "all" {
        f.lenient = true;
        let results = AGENTS
            .iter()
            .map(|a| uninstall_one(&agent_place(&home, a), f, ""))
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(report("skill uninstall", f.dry_run, results));
    }
    let agent = find_agent(&target, ", or all")?;
    Ok(report(
        "skill uninstall",
        f.dry_run,
        vec![uninstall_one(&agent_place(&home, agent), f, "")?],
    ))
}

/// `skill targets`: where each agent's copy goes and what is there now.
pub(crate) fn targets() -> Result<Value, String> {
    let home = home()?;
    let text = installed_text();
    let rows: Vec<Value> = AGENTS
        .iter()
        .map(|a| {
            let place = agent_place(&home, a);
            let state = match found(&place.file()) {
                Ok(Found::Absent) => "absent",
                Ok(Found::File { text: Some(t), .. }) if t == text => "installed",
                Ok(Found::File { text: Some(t), .. }) if marked(&t) => "outdated",
                Ok(Found::File { .. }) => "unmarked",
                Ok(Found::Other(_)) | Err(_) => "unusable",
            };
            json!({"agent": a.name, "home": place.home.display().to_string(),
                   "home_exists": place.home.is_dir(),
                   "file": place.file().display().to_string(), "read_by": a.read_by,
                   "state": state})
        })
        .collect();
    Ok(
        json!({"ok": true, "command": "skill targets", "targets": rows,
              "states": {"absent": "no skill file", "installed": "this version's skill, with the marker",
                         "outdated": "a skill PHYZOME wrote for another version", "unmarked": "a file PHYZOME did not write; never touched without --force",
                         "unusable": "a link, a directory or an unreadable path"},
              "usage": usage()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_installed_text_is_the_printed_skill_then_the_marker() {
        let t = installed_text();
        assert!(t.starts_with(guide::SKILL));
        assert_eq!(&t[guide::SKILL.len()..], format!("{MARKER}\n"));
        assert!(marked(&t));
        assert!(!marked(guide::SKILL), "the printed skill carries no marker");
        // An earlier installer's marker is still recognized.
        assert!(marked(
            "x\n<!-- phyzome-installer: written by the PHYZOME installer -->\n"
        ));
    }

    #[test]
    fn front_matter_names_are_read_for_messages() {
        assert_eq!(
            front_matter_name("---\nname: mine\ndescription: x\n---\nbody"),
            Some("mine".into())
        );
        assert_eq!(front_matter_name("no front matter"), None);
    }
}
