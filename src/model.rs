use crate::control::{self, Gesture, Lane, Performance};
use crate::memory::{self, Memory};
use serde::{Deserialize, Serialize};

pub const PPQ: u16 = 480;
pub const MAX_LAYERS: usize = 16;
pub(crate) const VOICES: [&str; 13] = [
    "kick", "bass", "hat", "snare", "pad", "lead", "pluck", "poly", "round", "velvet", "thump",
    "rim", "tick",
];

/// Inclusive limits of the plain numeric fields, by wire name. Validation,
/// `schema` and the error messages all read these tables, so the three cannot
/// drift apart.
pub(crate) type Limits = [(&'static str, f64, f64)];
pub(crate) const BPM: [f64; 2] = [30., 300.];
pub(crate) const LAYER_LIMITS: &Limits = &[
    ("gain", 0., 2.),
    ("pan", -1., 1.),
    ("width", 0., 1.6),
    ("tone", 0., 1.),
    ("space", 0., 1.),
];
/// `bass_mono_hz` is 0 (off) or in this range.
pub(crate) const BASS_MONO_HZ: [f64; 2] = [40., 300.];
pub(crate) const SYNTH_LIMITS: &Limits = &[
    ("lfo_hz", 0.01, 12.),
    ("lfo_depth", 0., 1.),
    ("detune_cents", 0., 30.),
    ("drive", 0., 1.),
    ("attack_ms", 1., 2500.),
    ("release_ms", 10., 3000.),
    ("thickness", 0., 1.),
    ("pwm", 0., 1.),
];
pub(crate) const DRUM_LIMITS: &Limits = &[
    ("noise", 0., 1.),
    ("strike", 0., 1.),
    ("damping", 0., 1.),
    ("decay_ms", 20., 600.),
    ("tune_semitones", -12., 12.),
    ("body", 0., 1.),
];
pub(crate) const TITLE_BYTES: usize = 256;
/// Per project, across all layers.
pub(crate) const MAX_NOTES: usize = 8192;
pub(crate) const MAX_AUTOMATION: usize = 8192;
/// Summed note gates, in seconds.
pub(crate) const MAX_HELD_SECONDS: f64 = 1800.;
/// A score lasts at most this long before the tail: `beats <= bpm * 2`.
pub(crate) const MAX_SCORE_SECONDS: f64 = 120.;
/// So no beat position is ever past this: 2 × the fastest tempo.
pub(crate) const MAX_BEATS: f64 = 2. * BPM[1];
pub(crate) const ID_PATTERN: &str = "^[a-z][a-z0-9_]{0,31}$";

/// The limits of `name` in `table`. Panics on a name that is not there: the
/// tables and their readers are both in this crate.
pub(crate) fn limit(table: &Limits, name: &str) -> (f64, f64) {
    let (_, min, max) = table
        .iter()
        .find(|(n, ..)| *n == name)
        .unwrap_or_else(|| panic!("no limit for {name}"));
    (*min, *max)
}

/// Check `value` against `name`'s limits in `table`, naming it `prefix` + `name`.
pub(crate) fn within(table: &Limits, prefix: &str, name: &str, value: f64) -> Result<(), String> {
    let (min, max) = limit(table, name);
    range(&format!("{prefix}{name}"), value, min, max)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub version: u32,
    pub title: String,
    pub bpm: f64,
    pub beats: f64,
    pub seed: u64,
    #[serde(deserialize_with = "objects")]
    pub layers: Vec<Layer>,
    #[serde(
        default,
        deserialize_with = "memory::read",
        skip_serializing_if = "memory::empty"
    )]
    pub memory: Option<Memory>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub id: String,
    pub voice: String,
    pub gain: f64,
    pub pan: f64,
    #[serde(default = "unity", skip_serializing_if = "is_unity")]
    pub width: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bass_mono_hz: f64,
    pub tone: f64,
    pub space: f64,
    pub mute: bool,
    #[serde(
        default,
        deserialize_with = "present_object",
        skip_serializing_if = "Option::is_none"
    )]
    pub synth: Option<Synth>,
    #[serde(
        default,
        deserialize_with = "present_object",
        skip_serializing_if = "Option::is_none"
    )]
    pub drum: Option<Drum>,
    /// Use `None` for defaults. JSON and MIDI omit `Some(Performance::default())`
    /// too; reading either form normalizes it to `None`.
    #[serde(
        default,
        deserialize_with = "control::performance",
        skip_serializing_if = "control::default_performance"
    )]
    pub performance: Option<Performance>,
    #[serde(
        default,
        deserialize_with = "objects",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub lanes: Vec<Lane>,
    #[serde(
        default,
        deserialize_with = "objects",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub gestures: Vec<Gesture>,
    #[serde(deserialize_with = "objects")]
    pub notes: Vec<Note>,
    #[serde(deserialize_with = "objects")]
    pub automation: Vec<Point>,
}

// serde's derived structs also accept positional arrays. Require named fields,
// without going through Value (which would silently collapse duplicate keys).
pub(crate) fn object<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<T, D::Error> {
    struct Map<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Map<T> {
        type Value = T;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a JSON object")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
            T::deserialize(serde::de::value::MapAccessDeserializer::new(map))
        }
    }
    d.deserialize_map(Map(std::marker::PhantomData))
}

#[derive(Deserialize)]
#[serde(transparent, bound(deserialize = "T: Deserialize<'de>"))]
pub(crate) struct Object<T>(#[serde(deserialize_with = "object")] pub T);

pub(crate) fn objects<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    Vec::<Object<T>>::deserialize(d).map(|items| items.into_iter().map(|v| v.0).collect())
}

fn present_object<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    object(d).map(Some)
}

// Only an omitted field can select defaults, never an explicit JSON null.
pub(crate) fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

fn unity() -> f64 {
    1.
}
fn is_unity(v: &f64) -> bool {
    *v == 1.
}
fn is_zero(v: &f64) -> bool {
    *v == 0.
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drum {
    pub noise: f64,
    pub strike: f64,
    pub damping: f64,
    pub decay_ms: f64,
    pub tune_semitones: f64,
    pub body: f64,
}

impl Drum {
    pub fn for_voice(voice: &str) -> Option<Self> {
        let [noise, strike, damping, decay_ms, body] = match voice {
            "thump" => [0.025, 0.60, 0.54, 340., 0.90],
            "rim" => [0.16, 0.58, 0.59, 175., 0.74],
            "tick" => [0.04, 0.55, 0.63, 110., 0.65],
            _ => return None,
        };
        Some(Self {
            noise,
            strike,
            damping,
            decay_ms,
            tune_semitones: 0.,
            body,
        })
    }

    fn validate(&self) -> Result<(), String> {
        let check = |name, value| within(DRUM_LIMITS, "drum.", name, value);
        check("noise", self.noise)?;
        check("strike", self.strike)?;
        check("damping", self.damping)?;
        check("decay_ms", self.decay_ms)?;
        check("tune_semitones", self.tune_semitones)?;
        check("body", self.body)
    }
}

/// The wire names of `Target` and `Wave`, for `schema`.
pub(crate) const TARGETS: [&str; 2] = ["filter", "pitch"];
pub(crate) const WAVES: [&str; 2] = ["sine", "triangle"];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", try_from = "String")]
pub enum Target {
    Filter,
    Pitch,
}

impl TryFrom<String> for Target {
    type Error = &'static str;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        match s.as_str() {
            "filter" => Ok(Self::Filter),
            "pitch" => Ok(Self::Pitch),
            _ => Err("expected filter or pitch"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", try_from = "String")]
pub enum Wave {
    Sine,
    Triangle,
}

impl TryFrom<String> for Wave {
    type Error = &'static str;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        match s.as_str() {
            "sine" => Ok(Self::Sine),
            "triangle" => Ok(Self::Triangle),
            _ => Err("expected sine or triangle"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Synth {
    pub lfo_hz: f64,
    pub lfo_depth: f64,
    pub lfo_target: Target,
    pub lfo_wave: Wave,
    pub detune_cents: f64,
    pub drive: f64,
    pub attack_ms: f64,
    pub release_ms: f64,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub thickness: Option<f64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub pwm: Option<f64>,
}

impl Synth {
    pub fn for_voice(voice: &str) -> Option<Self> {
        let [
            lfo_hz,
            lfo_depth,
            detune_cents,
            drive,
            attack_ms,
            release_ms,
        ] = match voice {
            "poly" => [0.18, 0.28, 7., 0.5, 36., 420.],
            "round" => [0.22, 0.12, 3., 0.55, 19., 80.],
            "velvet" => [0.12, 0.34, 8., 0.55, 115., 650.],
            _ => return None,
        };
        Some(Self {
            lfo_hz,
            lfo_depth,
            detune_cents,
            drive,
            attack_ms,
            release_ms,
            lfo_wave: Wave::Sine,
            lfo_target: Target::Filter,
            thickness: (voice == "velvet").then_some(0.72),
            pwm: (voice == "velvet").then_some(0.55),
        })
    }

    fn validate(&self, voice: &str) -> Result<(), String> {
        let check = |name, value| within(SYNTH_LIMITS, "synth.", name, value);
        match (voice, self.thickness, self.pwm) {
            ("velvet", Some(thickness), Some(pwm)) => {
                check("thickness", thickness)?;
                check("pwm", pwm)?;
            }
            ("velvet", _, _) => {
                return Err(
                    "synth: velvet patch needs thickness and pwm; supply both, or omit synth for the voice's defaults"
                        .into(),
                );
            }
            ("poly" | "round", None, None) => (),
            ("poly" | "round", _, _) => {
                return Err(format!(
                    "synth: thickness and pwm require velvet; this layer's voice is {voice}, so omit them"
                ));
            }
            _ => {
                return Err(format!(
                    "synth: synth settings require poly, round or velvet; this layer's voice is {voice}, so omit synth"
                ));
            }
        }
        check("lfo_hz", self.lfo_hz)?;
        check("lfo_depth", self.lfo_depth)?;
        check("detune_cents", self.detune_cents)?;
        check("drive", self.drive)?;
        check("attack_ms", self.attack_ms)?;
        check("release_ms", self.release_ms)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub beat: f64,
    pub len: f64,
    pub key: u8,
    pub vel: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub beat: f64,
    pub value: f64,
}

pub(crate) fn tick(beat: f64) -> u32 {
    tick_at(beat, PPQ)
}

pub(crate) fn tick_at(beat: f64, ppq: u16) -> u32 {
    let ticks = beat * f64::from(ppq);
    // The same endpoint may come from (start + duration) or the next
    // onset. Treat only floating-point noise around half ticks as a tie.
    if (ticks.fract() - 0.5).abs() <= 4. * f64::EPSILON * ticks {
        ticks.ceil() as u32
    } else {
        ticks.round() as u32
    }
}

pub(crate) fn valid_id(id: &str) -> bool {
    id.len() <= 32
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Caller input repeated in a message, cut to 64 characters so a huge
/// wrong value cannot make a huge error.
pub(crate) fn clip(text: &str) -> String {
    const MAX: usize = 64;
    if text.chars().count() <= MAX {
        return text.to_string();
    }
    let head: String = text.chars().take(MAX).collect();
    format!("{head}… ({} bytes)", text.len())
}

/// At most 20 names, then how many more: a "what exists" list stays short.
pub(crate) fn names<'a>(items: impl Iterator<Item = &'a str>) -> String {
    let all: Vec<&str> = items.collect();
    let mut out: Vec<String> = all.iter().take(20).map(|s| clip(s)).collect();
    if all.len() > 20 {
        out.push(format!("and {} more", all.len() - 20));
    }
    out.join(", ")
}

/// Why `id` is not a valid id, in words an agent can act on.
pub(crate) fn id_rule(what: &str, id: &str) -> String {
    format!(
        "invalid or duplicate {what} id: {:?} must match {ID_PATTERN} (a lowercase letter, then up to 31 lowercase letters, digits or _)",
        clip(id)
    )
}

pub(crate) fn range(name: &str, value: f64, min: f64, max: f64) -> Result<(), String> {
    if !(min..=max).contains(&value) {
        return Err(format!("{name} must be in {min}..={max}, got {value}"));
    }
    Ok(())
}

/// `items[index] (id)`: where a list entry is, for error messages.
pub(crate) fn at(items: &str, index: usize, id: &str) -> String {
    format!("{items}[{index}] ({id})")
}

impl Project {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err(format!(
                "version: expected project version 1 (the project format version, not the tool version), got {}",
                self.version
            ));
        }
        if self.title.trim().is_empty()
            || self.title.len() > TITLE_BYTES
            || self.title.contains(char::is_control)
        {
            return Err(format!(
                "title: expected nonempty title without controls, at most {TITLE_BYTES} bytes; got {} bytes",
                self.title.len()
            ));
        }
        range("bpm", self.bpm, BPM[0], BPM[1])?;
        if !(1. / f64::from(PPQ)..=self.bpm * 2.).contains(&self.beats) {
            return Err(format!(
                "beats must be in {}..={} (one MIDI tick up to 2 × bpm: {MAX_SCORE_SECONDS} seconds at {} BPM), got {}",
                1. / f64::from(PPQ),
                self.bpm * 2.,
                self.bpm,
                self.beats
            ));
        }
        if !(1..=MAX_LAYERS).contains(&self.layers.len()) {
            return Err(format!(
                "layers: expected 1..={MAX_LAYERS} layers, got {}",
                self.layers.len()
            ));
        }
        let mut notes = 0;
        let mut points = 0;
        let mut native_points = 0;
        let mut held = 0.;
        let mut held_ticks = 0u64;
        for (i, l) in self.layers.iter().enumerate() {
            let here = at("layers", i, &l.id);
            if !valid_id(&l.id) {
                return Err(format!("layers[{i}]: {}", id_rule("layer", &l.id)));
            }
            if let Some(first) = self.layers[..i].iter().position(|o| o.id == l.id) {
                return Err(format!(
                    "layers[{i}]: invalid or duplicate layer id: {:?} is already used by layers[{first}]; ids must be unique",
                    l.id
                ));
            }
            notes += l.notes.len();
            points += l.automation.len();
            if notes > MAX_NOTES || points > MAX_AUTOMATION {
                return Err(format!(
                    "{here}: maximum {MAX_NOTES} notes and {MAX_AUTOMATION} automation points per project; \
                     {notes} notes and {points} automation points by this layer"
                ));
            }
            // The voice first: every check after it depends on the voice.
            if !VOICES.contains(&l.voice.as_str()) {
                return Err(format!(
                    "{here}: voice: unknown voice: {:?}; allowed: {}",
                    clip(&l.voice),
                    VOICES.join(", ")
                ));
            }
            control::validate(l, self.beats, self.bpm, &mut native_points)
                .map_err(|e| format!("{here}: {e}"))?;
            held_ticks += l.validate(self.beats).map_err(|e| format!("{here}: {e}"))?;
            held += l.notes.iter().map(|n| n.len).sum::<f64>();
        }
        // Exactly `bpm * 30.`, as before: 1800 / 60 is exact.
        let limit = self.bpm * (MAX_HELD_SECONDS / 60.);
        // Summing many fractional gates can add a few ulps at the limit.
        let sum_error = (notes + 1) as f64 * f64::EPSILON * limit;
        if held > limit + sum_error {
            return Err(format!(
                "combined note duration exceeds {MAX_HELD_SECONDS} seconds ({limit} beats at {} BPM): the notes' len values sum to {held} beats",
                self.bpm
            ));
        }
        if held_ticks as f64 / f64::from(PPQ) > limit {
            return Err(format!(
                "combined note duration exceeds {MAX_HELD_SECONDS} seconds after MIDI quantization ({limit} beats at {} BPM): shorten some notes",
                self.bpm
            ));
        }
        if let Some(memory) = &self.memory {
            memory.validate(self).map_err(|e| format!("memory.{e}"))?;
        }
        Ok(())
    }
}

impl Layer {
    /// Return the layer's gate budget in MIDI ticks, using the export endpoints.
    fn validate(&self, beats: f64) -> Result<u64, String> {
        if !VOICES.contains(&self.voice.as_str()) {
            return Err(format!(
                "voice: unknown voice: {:?}; allowed: {}",
                clip(&self.voice),
                VOICES.join(", ")
            ));
        }
        if let Some(synth) = &self.synth {
            synth.validate(&self.voice)?;
        }
        if let Some(drum) = &self.drum {
            if Drum::for_voice(&self.voice).is_none() {
                return Err(format!(
                    "drum: drum settings require thump, rim or tick; this layer's voice is {}, so omit drum",
                    self.voice
                ));
            }
            drum.validate()?;
        }
        let check = |name, value| within(LAYER_LIMITS, "", name, value);
        check("gain", self.gain)?;
        check("pan", self.pan)?;
        check("width", self.width)?;
        if self.bass_mono_hz != 0. {
            range(
                "bass_mono_hz (or 0 to disable)",
                self.bass_mono_hz,
                BASS_MONO_HZ[0],
                BASS_MONO_HZ[1],
            )?;
        }
        check("tone", self.tone)?;
        check("space", self.space)?;
        let mut previous = None;
        for (i, point) in self.automation.iter().enumerate() {
            range(&format!("automation[{i}].beat"), point.beat, 0., beats)?;
            range(&format!("automation[{i}].value"), point.value, 0., 1.)?;
            if previous.is_some_and(|t| t >= tick(point.beat)) {
                return Err(format!(
                    "automation[{i}]: automation must be increasing on distinct MIDI ticks; beat {} is not after the previous point",
                    point.beat
                ));
            }
            previous = Some(tick(point.beat));
        }
        validate_notes(&self.notes, beats)
    }
}

pub(crate) fn validate_notes(notes: &[Note], beats: f64) -> Result<u64, String> {
    // Preserve note indexes for editing; only sort a private list for MIDI pairing.
    let mut spans = Vec::with_capacity(notes.len());
    let mut held_ticks = 0u64;
    for (i, note) in notes.iter().enumerate() {
        let end = note.beat + note.len;
        let (on, off) = (tick(note.beat), tick(end));
        let bad = |why: String| Err(format!("invalid note {i} (notes[{i}]): {why}"));
        if !(0.0..beats).contains(&note.beat) {
            return bad(format!(
                "beat must be in 0..{beats} (from 0, before the end at beat {beats}), got {}",
                note.beat
            ));
        }
        if note.key > 127 {
            return bad(format!("key must be in 0..=127, got {}", note.key));
        }
        if !(1..=127).contains(&note.vel) {
            return bad(format!("vel must be in 1..=127, got {}", note.vel));
        }
        if !end.is_finite() || end > beats + 1e-9 || off > tick(beats) {
            return bad(format!(
                "the note ends at beat {end} (beat + len), after the score's end at beat {beats}; shorten len or lengthen the score"
            ));
        }
        if note.len + 4. * f64::EPSILON * end < 0.5 / f64::from(PPQ) || off <= on {
            return bad(format!(
                "len must be at least one MIDI tick (1/{PPQ} beat) once start and end are rounded to ticks, got {}",
                note.len
            ));
        }
        held_ticks += u64::from(off - on);
        spans.push((note.key, on, off, i));
    }
    spans.sort_unstable();
    if let Some(w) = spans
        .windows(2)
        .find(|w| w[0].0 == w[1].0 && w[0].2 > w[1].1)
    {
        return Err(format!(
            "overlapping notes on the same MIDI key: notes[{}] and notes[{}] both hold key {} at the same tick",
            w[0].3, w[1].3, w[0].0
        ));
    }
    Ok(held_ticks)
}
