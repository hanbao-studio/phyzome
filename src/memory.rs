//! Project-local annotations, silent phrase snapshots and edit guards.
//! Nothing here generates events at playback or rewrites imported MIDI.
use crate::model::{Note, Project, at, id_rule, object, objects, valid_id, validate_notes};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;

mod locks;
pub(crate) use locks::KINDS;
pub use locks::{Kind, Lock};
pub(crate) use locks::{check_locks, remedy};

pub(crate) const SECTIONS: usize = 64;
pub(crate) const LOCKS: usize = 32;
pub(crate) const MOTIFS: usize = 32;
pub(crate) const MOTIF_NOTES: usize = 256;
pub(crate) const TOTAL_NOTES: usize = 1024;
pub(crate) const PREFERENCES: usize = 16;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Memory {
    #[serde(
        default,
        deserialize_with = "objects",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub sections: Vec<Section>,
    #[serde(
        default,
        deserialize_with = "objects",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub motifs: Vec<Motif>,
    #[serde(
        default,
        deserialize_with = "objects",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub locks: Vec<Lock>,
    #[serde(
        default,
        deserialize_with = "preferences",
        skip_serializing_if = "Option::is_none"
    )]
    pub preferences: Option<Preferences>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub id: String,
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motif {
    pub id: String,
    /// The complete phrase length, including any final rest.
    pub beats: f64,
    #[serde(deserialize_with = "objects")]
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prefer: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub avoid: Vec<String>,
}

fn preferences<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Preferences>, D::Error> {
    object(d).map(Some)
}

pub(crate) fn empty(memory: &Option<Memory>) -> bool {
    memory.as_ref().is_none_or(|m| *m == Memory::default())
}

pub(crate) fn read<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Memory>, D::Error> {
    let m: Memory = object(d)?;
    Ok((m != Memory::default()).then_some(m))
}

// An endpoint may be a literal, a sum, or a MIDI onset plus a decoded gate.
// Ignore only arithmetic noise; a real crossing need not span a whole tick.
pub(crate) fn before(a: f64, b: f64) -> bool {
    b - a > 4. * f64::EPSILON * a.abs().max(b.abs())
}

fn window(start: f64, end: f64, beats: f64) -> Result<(), String> {
    if start < 0. || !before(start, end) || before(beats, end) {
        return Err(format!(
            "expected 0 <= start < end <= project beats ({beats}), got start {start}, end {end}"
        ));
    }
    Ok(())
}

fn overlaps(n: &Note, start: f64, end: f64) -> bool {
    before(n.beat, end) && before(start, n.beat + n.len)
}

/// Each id valid and unique; errors name the list and the index.
fn ids<'a>(items: impl Iterator<Item = &'a str>, list: &str, what: &str) -> Result<(), String> {
    let mut seen = HashSet::new();
    for (i, id) in items.enumerate() {
        if !valid_id(id) {
            return Err(format!("{list}[{i}]: {}", id_rule(what, id)));
        }
        if !seen.insert(id) {
            return Err(format!(
                "{list}[{i}]: invalid or duplicate {what} id: {id:?} is used twice; ids must be unique"
            ));
        }
    }
    Ok(())
}

impl Memory {
    /// Errors start with the field inside `memory`; the project adds `memory.`.
    pub(crate) fn validate(&self, project: &Project) -> Result<(), String> {
        for (list, len, max) in [
            ("sections", self.sections.len(), SECTIONS),
            ("motifs", self.motifs.len(), MOTIFS),
            ("locks", self.locks.len(), LOCKS),
        ] {
            if len > max {
                return Err(format!(
                    "{list}: maximum {SECTIONS} sections, {MOTIFS} motifs and {LOCKS} locks; got {len} {list}"
                ));
            }
        }
        ids(
            self.sections.iter().map(|s| s.id.as_str()),
            "sections",
            "section",
        )?;
        ids(self.motifs.iter().map(|m| m.id.as_str()), "motifs", "motif")?;
        ids(self.locks.iter().map(|l| l.id.as_str()), "locks", "lock")?;
        for (i, s) in self.sections.iter().enumerate() {
            window(s.start, s.end, project.beats)
                .map_err(|e| format!("{}: {e}", at("sections", i, &s.id)))?;
        }
        let mut total = 0;
        for (i, m) in self.motifs.iter().enumerate() {
            let here = at("motifs", i, &m.id);
            if !before(0., m.beats) || before(project.beats, m.beats) {
                return Err(format!(
                    "{here}: beats must be above 0 and at most the project's beats ({}), got {}",
                    project.beats, m.beats
                ));
            }
            total += m.notes.len();
            if !(1..=MOTIF_NOTES).contains(&m.notes.len()) || total > TOTAL_NOTES {
                return Err(format!(
                    "{here}: notes: expected 1..={MOTIF_NOTES} notes per motif, {TOTAL_NOTES} total; got {} here, {total} so far",
                    m.notes.len()
                ));
            }
            validate_notes(&m.notes, m.beats)
                .map_err(|e| format!("{here}: motif {}: {e}", m.id))?;
            if let Some(n) = m.notes.iter().position(|n| before(m.beats, n.beat + n.len)) {
                return Err(format!(
                    "{here}: notes[{n}]: note crosses end of motif {} (beats {})",
                    m.id, m.beats
                ));
            }
        }
        for (i, lock) in self.locks.iter().enumerate() {
            lock.validate(project)
                .map_err(|e| format!("{}: {e}", at("locks", i, &lock.id)))?;
        }
        if let Some(p) = &self.preferences {
            if p == &Preferences::default() {
                return Err(
                    "preferences: supply preferences: at least one of references, prefer or avoid; use reset_preferences to clear them"
                        .into(),
                );
            }
            for (list, len) in [
                ("references", p.references.len()),
                ("prefer", p.prefer.len()),
                ("avoid", p.avoid.len()),
            ] {
                if len > PREFERENCES {
                    return Err(format!(
                        "preferences.{list}: supply preferences, at most {PREFERENCES} per list; got {len}"
                    ));
                }
            }
            let mut names = HashSet::new();
            for (i, name) in p.references.iter().enumerate() {
                if name.is_empty()
                    || name.len() > 128
                    || name.trim() != name
                    || name.contains(char::is_control)
                    || !names.insert(name)
                {
                    return Err(format!(
                        "preferences.references[{i}]: expected distinct reference titles, 1..=128 bytes without controls or outer spaces; got {name:?}"
                    ));
                }
            }
            ids(
                p.prefer.iter().map(String::as_str),
                "preferences.prefer",
                "preference",
            )?;
            ids(
                p.avoid.iter().map(String::as_str),
                "preferences.avoid",
                "preference",
            )?;
            // Distinct across both lists, as before.
            let mut all = HashSet::new();
            for (list, tags) in [("prefer", &p.prefer), ("avoid", &p.avoid)] {
                for (i, tag) in tags.iter().enumerate() {
                    if !all.insert(tag) {
                        return Err(format!(
                            "preferences.{list}[{i}]: invalid or duplicate preference id: {tag:?} is in both prefer and avoid"
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn section(&mut self, section: Section) {
        if let Some(old) = self.sections.iter_mut().find(|s| s.id == section.id) {
            *old = section;
        } else {
            self.sections.push(section);
        }
    }
}

/// Don't silently shorten a pedal or borrow a note from the next phrase.
fn inside(notes: &[Note], start: f64, end: f64) -> Result<Vec<Note>, String> {
    let mut selected = Vec::new();
    for (i, n) in notes
        .iter()
        .enumerate()
        .filter(|(_, n)| overlaps(n, start, end))
    {
        if before(n.beat, start) || before(end, n.beat + n.len) {
            return Err(format!(
                "start, end: a note crosses the phrase boundary: notes[{i}] runs from beat {} to {}, across [{start}, {end})",
                n.beat,
                n.beat + n.len
            ));
        }
        selected.push(*n);
    }
    Ok(selected)
}

fn layer_list(project: &Project) -> String {
    crate::edit::layer_ids(project)
}

pub(crate) fn capture(
    project: &mut Project,
    id: String,
    layer: &str,
    start: f64,
    end: f64,
) -> Result<(), String> {
    window(start, end, project.beats).map_err(|e| format!("start, end: {e}"))?;
    let known = layer_list(project);
    let source = project
        .layers
        .iter()
        .find(|l| l.id == layer)
        .ok_or_else(|| {
            format!(
                "layer: unknown capture layer: {}; the layers are {known}",
                crate::model::clip(layer)
            )
        })?;
    let mut notes = inside(&source.notes, start, end)?;
    let beats = end - start;
    for n in &mut notes {
        // Subtracting a large origin can magnify roundoff in local units.
        // `inside` already rejected any actual crossing in project beats.
        n.beat = (n.beat - start).max(0.);
        if before(beats, n.beat + n.len) {
            n.len = beats - n.beat;
        }
    }
    let motifs = &mut project.memory.get_or_insert_default().motifs;
    if motifs.iter().any(|m| m.id == id) {
        return Err(format!(
            "id: motif exists: {:?}; remove_motif first or use a new id",
            crate::model::clip(&id)
        ));
    }
    motifs.push(Motif { id, beats, notes });
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Replay {
    id: String,
    layer: String,
    start: f64,
    #[serde(default)]
    transpose: i8,
    #[serde(default)]
    velocity_delta: i8,
    #[serde(default)]
    omit: Vec<usize>,
    #[serde(default)]
    replace: bool,
}

impl Replay {
    pub(crate) fn apply(self, project: &mut Project) -> Result<(), String> {
        let known = layer_list(project);
        let motif = project
            .memory
            .as_ref()
            .and_then(|m| m.motifs.iter().find(|m| m.id == self.id))
            .ok_or_else(|| {
                let ids: Vec<&str> = project
                    .memory
                    .iter()
                    .flat_map(|m| &m.motifs)
                    .map(|m| m.id.as_str())
                    .collect();
                format!(
                    "id: unknown motif {:?}; the motifs are [{}]",
                    crate::model::clip(&self.id),
                    crate::model::names(ids.into_iter())
                )
            })?;
        let target = project
            .layers
            .iter_mut()
            .find(|l| l.id == self.layer)
            .ok_or_else(|| {
                format!(
                    "layer: unknown replay layer: {}; the layers are {known}",
                    crate::model::clip(&self.layer)
                )
            })?;
        let end = self.start + motif.beats;
        window(self.start, end, project.beats)
            .map_err(|e| format!("start: the motif ({} beats) must fit: {e}", motif.beats))?;
        let old = inside(&target.notes, self.start, end)?;
        if !old.is_empty() && !self.replace {
            return Err(format!(
                "replace: occupied replay span: layer {} has {} notes in [{}, {end}); review before using replace:true",
                self.layer,
                old.len(),
                self.start
            ));
        }
        let mut omit = HashSet::new();
        for (k, i) in self.omit.into_iter().enumerate() {
            if i >= motif.notes.len() || !omit.insert(i) {
                return Err(format!(
                    "omit[{k}]: invalid or duplicate motif note index {i}; the motif has {} notes (0..={})",
                    motif.notes.len(),
                    motif.notes.len().saturating_sub(1)
                ));
            }
        }
        let mut notes = Vec::new();
        for (i, mut n) in motif.notes.iter().copied().enumerate() {
            if omit.contains(&i) {
                continue;
            }
            n.beat += self.start;
            if before(end, n.beat + n.len) {
                return Err("replayed note crosses the phrase boundary".into());
            }
            n.key = n.key.checked_add_signed(self.transpose).ok_or_else(|| {
                format!(
                    "transpose: invalid transposition: key {} + {} is outside 0..=127",
                    n.key, self.transpose
                )
            })?;
            n.vel = n
                .vel
                .checked_add_signed(self.velocity_delta)
                .ok_or_else(|| {
                    format!(
                        "velocity_delta: invalid velocity: vel {} + {} is outside 1..=127",
                        n.vel, self.velocity_delta
                    )
                })?;
            notes.push(n);
        }
        if notes.is_empty() {
            return Err("omit: replay requires at least one remaining note".into());
        }
        if old != notes {
            target.notes.retain(|n| !overlaps(n, self.start, end));
            target.notes.extend(notes);
        }
        Ok(())
    }
}

pub(crate) fn catalog() -> Value {
    json!({
        "time": "beats [start,end)",
        "id": "[a-z][a-z0-9_]{0,31}",
        "limits": {"sections":SECTIONS,"locks":LOCKS,"motifs":MOTIFS,
            "notes_per_motif":MOTIF_NOTES,"motif_notes_total":TOTAL_NOTES,"preferences_per_list":PREFERENCES},
        "preferences":{"references":"positive titles (1..128 bytes)", "prefer":"tags", "avoid":"tags",
            "effect":"project notes only; no automatic changes"},
        "replay":{"required":["id","layer","start"],"transpose":"semitones","velocity_delta":"integer",
            "omit":"zero-based snapshot note indices","replace":"replace whole span including rests; never split gates",
            "defaults":{"transpose":0,"velocity_delta":0,"omit":[],"replace":false}},
        "tempo":"blocked by any lock",
        "locks": {
            "layer":"entire named layer",
            "notes":"named layer, all or intersecting notes and gaps; settings free",
            "harmony":"named layer, voice and legato mode, all or intersecting pitch/gate sequence and gaps; velocity free",
            "time":"intersecting notes and gaps plus all settings; one layer or all, window required"
        },
        "examples":[
            {"op":"section","section":{"id":"call","start":0,"end":4}},
            {"op":"capture","id":"echo","layer":"line","start":0,"end":4},
            {"op":"replay","id":"echo","layer":"line","start":4,"transpose":0,"velocity_delta":-6,"omit":[],"replace":false},
            {"op":"lock","lock":{"id":"pedal","kind":"harmony","layer":"bed","start":0,"end":8}},
            {"op":"preferences","preferences":{"references":["Night Study","First Light"]}},
            {"op":"unlock","id":"pedal"},
            {"op":"remove_motif","id":"echo"},
            {"op":"remove_section","id":"call"},
            {"op":"reset_preferences"}
        ]
    })
}
