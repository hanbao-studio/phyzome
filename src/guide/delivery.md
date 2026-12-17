# Delivery

Exact lengths, moments in seconds, cue sheets and loudness: `fit`, `cues` and `deliver`.

PHYZOME does the arithmetic and the finishing; you compose. A marker is an id and a time in seconds, nothing more.

## Plan: `fit JSON`

`phyzome fit '{"seconds":30,"markers":[{"id":"drop","at":12}],"subdivision":4}'` searches tempos and returns candidates that put every marker on a grid line (`subdivision` lines per beat). Each candidate gives `bpm`, `score_beats` (pass them to `new` as `beats`), `bars`, and per marker its `score_beat` and error. `misses` names every marker that does not land; `all_land` is true only when the first candidate has none.

If nothing lands: a finer `subdivision`, a finer `bpm_step`, a wider `tolerance_ms`, or a note placed off the grid and checked with `land` set to `note`. A piece has one tempo; `fit` never proposes a change.

## Check: `fit FILE JSON`

The same request against a score: the length, each marker against a grid line (`land` `grid`) or the start of an audible note (`land` `note`), and with `target_lufs` the loudness `deliver` would reach. Read `pass` and each entry of `checks`: a failed check still exits 0. A marker's `note` is the nearest note start, which may be a quiet one; `layers_at_marker` lists every layer that starts a note there, so you can judge whether something clearly happens.

## Cue sheet: `cues FILE`

`phyzome cues FILE` gives every section, bar, beat and note start, each in beats, seconds and 48 kHz frames. A note's sound begins on the frame after its cue.

## Finish: `deliver FILE OUT.wav JSON`

`deliver` takes the same request and writes one WAV of exactly the requested length:

- the ending: a fade (`fade_seconds`, one second by default), a cut, the whole print, or padding (`phyzome guide endings`);
- with `target_lufs`, one constant gain to that integrated loudness, found by measuring;
- never above `ceiling_dbfs` (minus one by default when a target is set). If the target needs more, nothing is written and the error gives the loudest target that fits, measured, and the layers with the highest peaks: ask for that target, or lower one of those layers. There is no limiter.
- `markers` never stop a delivery: its response reports each one under `markers`, checked as `fit FILE JSON` checks it. Read `pass` there, or run `fit FILE JSON` first.

`phyzome deliver song.json final.wav '{"seconds":40,"target_lufs":-16}'`

## Loudness

The meter is integrated loudness by ITU-R BS.1770 (LUFS) with sample peak in dBFS; it does not measure true peak. PHYZOME sets no target of its own. Finished pieces made with PHYZOME measured between about −19 and −15.6 LUFS as rendered, which is a place to start; a client or a platform may name its own target, and then theirs applies.

## Levels over time in seconds

To lower a layer over ranges given in seconds (under a voice-over, before a hit), the recipe `gain_ranges` writes one `gain` lane (`phyzome guide recipes`).

## What delivery does not do

No true peak, no dither, no limiter or compressor, no tempo changes, no time stretching. `fit` proves timing and loudness, not that the music suits its purpose: the person decides that.

Deeper: `phyzome guide endings`, `phyzome guide takes`; `phyzome schema fit`, `phyzome schema fit_file`, `phyzome schema deliver`, `phyzome schema cues`.
