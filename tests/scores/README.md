# Test scores

Short scores the tests render and edit. They are written to exercise the instrument, not to be music: each is a few seconds long, so the tests that use them stay fast in a debug build. Every file is exactly what the binary writes from a `phyzome new` request and `phyzome edit` ops: the recipes are in `tests/scores.rs`, and a test makes each score again from its recipe and compares the bytes.

| Score | Length | What it is for |
| --- | --- | --- |
| `ensemble.json` | 4 bars at 120 BPM (8 s) | The seven original voices (`kick`, `bass`, `snare`, `hat`, `pad`, `pluck`, `lead`, in that order, each layer named after its voice), with CC1 automation on every layer; the lead enters in bar 3. Plain render path. Every note and CC1 point lies on a MIDI tick, so it survives `midi` and `import` byte for byte. Gains sit about 3 dB under the per-voice defaults, so that squeezed into two beats with every layer on the same notes, as several tests do, the mix needs no common trim. The tests' general-purpose multi-layer score: cache, audition, takes, delivery, cues, edits, undo, MIDI. |
| `analog.json` | 4 bars at 96 BPM (10 s) | The other six voices: the three analogue-style synths (`poly`, `round`, `velvet`) and the three newer drum voices (`thump`, `rim`, `tick`), with their patches written out, a `width` and a `bass_mono_hz`. Plain render path; survives MIDI byte for byte. Patch, kit and image settings, their bounds and their defaults. |
| `motion.json` | 2 bars at 100 BPM (4.8 s) | The performance render path: `performance` options on all three synths, lanes on held synth controls, a gesture with two links, and lanes on every per-layer insert (EQ, compressor, color) and send (delay, room, chorus). |
| `hot.json` | 2 bars at 120 BPM (4 s) | Three layers at gain 2 whose sum would clip, so the print takes a common trim. |
| `memory.json` | 4 bars at 90 BPM (10.67 s) | Two sections, a motif captured and replayed, preferences, and one lock of each kind: `layer` (on `bass`), `notes` (on `lead`, beats 0 to 4), `harmony` (on `pad`) and `time` (every layer, beats 14 to 16). |

Between them the scores play all 13 voices. `tests/scores.rs` checks that coverage, renders every score uncached, cold and warm and compares the bytes, and checks each lock in `memory.json`. Tests compare only what holds on every machine (file digests of the JSON, frame counts, structure): rendered audio can differ in its last bits between machines.

A change to a score is a change to the tests: edit its recipe in `tests/scores.rs`, then run `PHYZOME_SCORES_UPDATE=1 cargo test --locked --test scores` to write the files again, and read their diff. `tests/cli.rs` also pins the digests of `ensemble.json` and `analog.json`.
