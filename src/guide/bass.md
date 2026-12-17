# Bass

Bass lines on `round` and `bass`: register, warmth, weight, movement, and room for the kick.

Use `round` for new bass parts: its sine sub stays locked to the note, so the lowest octave never drifts or beats; the drift lives in a quieter pulse an octave up. Mono. The classic `bass` voice is a sine with a bright set of upper partials whose strength follows `tone`, velocity and CC1.

## Starting points

Reference values from the `round` layers of finished pieces made with PHYZOME (five pieces): `round: key 33–38`, `round: gain 0.31–0.44`, `round: vel 84–101`, `round: tone 0.27–0.44`, `round: drive 0.22–0.63`, `round: detune_cents 0.85–1.4`, `round: pan 0`, `round: space 0`. Attack and release times were spread too widely to give a range.

A new `round` layer starts from its default patch, not from those ranges: `round: detune_cents 3`, `round: drive 0.55`, `round: release_ms 80`, and the LFO moving the filter (`round: lfo_depth 0.12`). Bring `detune_cents` down if the line beats; set `lfo_depth` to zero for a steady filter.

## Check the register first

On a test `round` line, the same notes an octave lower (`round: key 38–45` instead of `round: key 50–57`) raised `below_150` by about eight decibels and lowered every other band by about eight to eleven, more than any patch move below.

Move a line with `modify` (each note whole, only `key` changed).

## Warmer, rounder, darker

1. Lower `tone`. On `round` it closes the filter above the sub, keeping the fundamental. Measured on a low line, `tone` from `round: tone 0.25` to `round: tone 0.45` raised `500_1500` by about two decibels and `1500_5000` and `above_5000` by about four, with `below_150` unchanged; an octave higher the same move raised the top bands by less, about three.
2. Lower CC1 (`automation`) if it is high: it also opens the filter.
3. Leave `drive` for level, not colour. On a test line, `drive` from `round: drive 0.55` down to `round: drive 0.1` made the stem about half a decibel louder with a higher peak, and left the balance of the bands almost unchanged.
4. `detune_cents` only spreads the upper octave: beating there, no measured change in the bands.

Brighter is the reverse.

## Heavier

1. A lower octave (above).
2. Then `gain`, watching the common trim (`phyzome guide mixing`).
3. A longer `release_ms` lets each note ring on; on a short-note test line `round: release_ms 262` instead of the default made the stem only slightly louder.
4. `sustain` (in `performance`) below its default of one makes the note fall after its attack to that level over `decay_ms`, a plucked shape: on a test line the level fell by about one to three and a half decibels, the low band with it.

## Measure the bass alone

The full mix is dominated by the other layers and can move the other way: measure the bass stem, `phyzome diagnose FILE DIR/stems/bass.wav`, and compare `score_dbfs` under `bands` before and after (`phyzome guide measure`).

## Connected lines

With `legato` true and a short `glide_ms` in `performance`, touching or overlapping notes join without a new attack; a gap starts a fresh one. The op replaces the whole object:

`{"op":"performance","layer":"bass","performance":{"legato":true,"glide_ms":40,"stable":true}}`

## Bass and kick

- Finished pieces made with PHYZOME kept both centred and the bass dry. `space` keeps the deepest bass out of its echoes, but the upper octave still feeds them.
- Give the kick room in time: start bass notes just after kicks, or end them before. Two low sounds that start together can partly cancel or reinforce each other.

Deeper: `phyzome guide synths`, `phyzome guide mixing`, `phyzome guide words`.
