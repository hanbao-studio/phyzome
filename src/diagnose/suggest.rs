//! One optional octave redistribution between two explicitly chosen sonorities.
use super::{pitched, snapshot};
use crate::{
    edit,
    memory::before,
    model::{Layer, Note, Object},
    store,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

const MAX_VOICES: usize = 6;
/// Compared with `schema` by this module's tests.
const MAX_REQUEST: usize = 4096;
const MAX_SPAN: u8 = 36;
const MAX_TRIALS: usize = 8;
/// One line per decision: what it means, the usual next step, the topic.
const OPTION: &str = "An option, not an instruction: preview ops with diff on a copy, listen with the bass and the next chord, and keep the original voicing if it sounds better. More: phyzome guide harmony";
const NO_CHANGE: &str = "Nothing to apply: the voicing already moves least, or the request does not fit (see reason). Keep the chord, or try another at, from or range. More: phyzome guide harmony";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    layer: String,
    from: f64,
    at: f64,
    range: [u8; 2],
}

fn active(layer: &Layer, beat: f64) -> Vec<(usize, Note)> {
    let mut notes: Vec<_> = layer
        .notes
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, n)| !before(beat, n.beat) && before(beat, n.beat + n.len))
        .collect();
    notes.sort_by_key(|(_, n)| n.key);
    notes
}

// MIDI tick rounding can conceal a short overlap in the score. Check only
// changed gates, against the final placement of all voices on this layer.
fn check_unisons(chord: &[(usize, Note)], layer: &Layer) -> Result<(), String> {
    for &(index, old) in chord {
        let n = layer.notes[index];
        if n.key != old.key
            && layer.notes.iter().enumerate().any(|(i, other)| {
                i != index
                    && other.key == n.key
                    && before(n.beat, other.beat + other.len)
                    && before(other.beat, n.beat + n.len)
            })
        {
            return Err(format!("overlapping unison on key {}", n.key));
        }
    }
    Ok(())
}

fn distance(previous: &[u8], keys: &[u8]) -> u16 {
    previous
        .iter()
        .zip(keys)
        .map(|(a, b)| u16::from(a.abs_diff(*b)))
        .sum()
}

pub(crate) fn suggest(path: &Path, input: &str) -> Result<Value, String> {
    if input.len() > MAX_REQUEST {
        return Err(format!("suggest request exceeds {MAX_REQUEST} bytes"));
    }
    let request = serde_json::from_str::<Object<Request>>(input)
        .map_err(|e| {
            format!(
                "invalid suggestion request: {}",
                crate::schema::explain("suggest", input, &e)
            )
        })?
        .0;
    let (p, revision) = snapshot(path)?;
    let [low, high] = request.range;
    let rule =
        "expected 0 <= from < at < beats and inclusive MIDI range spanning at most 36 semitones";
    if !(0. <= request.from && before(request.from, request.at) && before(request.at, p.beats)) {
        return Err(format!(
            "from, at: {rule}; got from {}, at {}, beats {}",
            request.from, request.at, p.beats
        ));
    }
    if high > 127 || low > high || high - low > MAX_SPAN {
        return Err(format!(
            "range: {rule}: [low, high] with keys 0..=127, low <= high and high - low <= 36; got [{low}, {high}]"
        ));
    }
    let layer_index = p
        .layers
        .iter()
        .position(|l| l.id == request.layer)
        .ok_or_else(|| {
            let ids: Vec<&str> = p.layers.iter().map(|l| l.id.as_str()).collect();
            format!(
                "layer: unknown suggestion layer {}; the layers are {}",
                crate::model::clip(&request.layer),
                ids.join(", ")
            )
        })?;
    let layer = &p.layers[layer_index];
    let keep = |reason: &str| {
        json!({"revision":revision,"decision":"no_change","reason":reason,"ops":[],
                              "advice":NO_CHANGE})
    };
    if !pitched(layer) || layer.mute || layer.performance.is_some_and(|v| v.legato) {
        return Ok(keep("choose a non-muted pitched layer without mono legato"));
    }
    let previous: Vec<u8> = active(layer, request.from)
        .iter()
        .map(|(_, n)| n.key)
        .collect();
    let chord = active(layer, request.at);
    if previous.len() != chord.len() || !(2..=MAX_VOICES).contains(&chord.len()) {
        return Ok(keep(
            "need equal groups of 2..6 active pitches; leave rests and single lines alone",
        ));
    }
    let keys: Vec<u8> = chord.iter().map(|(_, n)| n.key).collect();
    if previous
        .windows(2)
        .chain(keys.windows(2))
        .any(|w| w[0] == w[1])
    {
        return Ok(keep("ambiguous overlapping unisons"));
    }
    // At most four octave choices per attack. Never move a carried gate or
    // already-common key. Candidate order keeps the original note identities.
    let mut choices = vec![Vec::new()];
    let mut fixed = Vec::new();
    for (_, n) in &chord {
        let preserve = before(n.beat, request.at) || previous.contains(&n.key);
        if preserve {
            fixed.push(n.key);
        }
        let mut next = Vec::new();
        for key in low..=high {
            if key % 12 != n.key % 12 || (preserve && key != n.key) {
                continue;
            }
            for row in &choices {
                if !row.contains(&key) {
                    let mut candidate = row.clone();
                    candidate.push(key);
                    next.push(candidate);
                }
            }
        }
        choices = next;
    }
    if choices.is_empty() {
        return Ok(keep(
            "no placement in range preserves the sustained and common keys",
        ));
    }
    let current_motion = distance(&previous, &keys);
    let in_range = keys.iter().all(|k| (low..=high).contains(k));
    let mut ranked = Vec::new();
    for candidate in choices {
        let mut ordered = candidate.clone();
        ordered.sort_unstable();
        let motion = distance(&previous, &ordered);
        if in_range && motion >= current_motion {
            continue;
        }
        let new_keys = ordered.iter().filter(|k| !previous.contains(k)).count();
        let edits = keys.iter().zip(&candidate).filter(|(a, b)| a != b).count();
        ranked.push((motion, new_keys, edits, candidate, ordered));
    }
    ranked.sort_unstable();
    let mut reason = "no smaller ordered motion; keep the current voicing".to_string();
    for (motion, _, _, candidate, ordered) in ranked.into_iter().take(MAX_TRIALS) {
        let mut ops = vec![];
        for (&(index, n), key) in chord.iter().zip(candidate) {
            if n.key != key {
                let note = Note { key, ..n };
                ops.push(json!({"op":"modify","layer":layer.id,"index":index,"note":note}));
            }
        }
        // Include intermediate states, all locks, tick collisions and save limits.
        let input = serde_json::to_string(&ops).map_err(|e| e.to_string())?;
        if let Err(e) = edit::apply(&p, &input).and_then(|next| {
            check_unisons(&chord, &next.layers[layer_index])?;
            store::serialize(&next)
        }) {
            reason = format!("no tested option passed validation: {e}");
            continue;
        }
        return Ok(json!({
            "revision":revision,"decision":"option","ops":ops,
            "reason":if in_range {"less ordered motion"} else {"bring target into range"},
            "source":previous,"current":keys,"proposed":ordered,"fixed_keys":fixed,
            "motion_before":current_motion,"motion_after":motion,
            "check":"Compare bass, following transition and register on a copy; keeping the original is valid.",
            "advice":OPTION
        }));
    }
    Ok(keep(&reason))
}

#[cfg(test)]
mod schema_tests {
    use super::*;

    #[test]
    fn the_request_lists_exactly_the_schemas_fields() {
        crate::schema::check::assert_fields::<Request>("suggest", "", json!({}));
    }

    #[test]
    fn the_schema_states_this_modules_limits() {
        let all = crate::schema::command(None).unwrap();
        assert_eq!(
            all["limits"]["request_bytes"]["suggest"].as_u64(),
            Some(MAX_REQUEST as u64)
        );
        let range = &all["inputs"]["suggest"]["schema"]["properties"]["range"];
        assert!(
            range["$comment"]
                .as_str()
                .unwrap()
                .contains(&format!("at most {MAX_SPAN} apart"))
        );
    }
}
