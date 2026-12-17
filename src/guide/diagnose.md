# Diagnose

Reading `diagnose`: what its windows and flags measure, and the usual next step for each flag.

`phyzome diagnose FILE` reads the score; `phyzome diagnose FILE MIX.wav` also measures a print of it (the `mix.wav` that `render` wrote for exactly this score). It changes nothing. Its findings are questions to check by listening, never a grade.

## Windows

The score is cut into windows of four seconds. Each row says how many notes start (`starts`, by layer in `starts_by_layer`), how many notes are held through the whole window (`held`), how much of it some note covers (`gate_coverage`) and its longest rest. A window with no starts and a long held chord is a sustained texture, not a hole.

With a WAV, each row adds `audio`: level (`rms_dbfs`, `peak_dbfs`), left-right `balance`, `correlation`, the mono fold (`fold_power_ratio`), and `rms_delta_db` against the window before. In a silent window these levels and the bands are null, not numbers (`phyzome guide measure`). The top-level `loudness` gives the whole file's integrated loudness and sample peak.

For frequency bands, and how to measure the one layer you changed rather than the mix, see `phyzome guide measure`.

## Flags and what to do

Each row's `review` lists flags; the response's `advice` repeats this table in one line per flag.

| Flag | Means | Usual next step |
| --- | --- | --- |
| `pulse_energy_dip` | A layer that carried a pulse stopped and the mix fell three decibels or more. | If the break is not meant, bring the pulse back or let another part carry it; a planned break is fine. |
| `level_step_down` | The mix is three decibels or more quieter than the window before. | Check it is a planned rest, drop or fade before raising anything; compare the stems of both windows. |
| `silent_with_gates` | Notes are scored but the print is silent there. | Check the WAV belongs to this score, then mutes, gain lanes and zero gains. |
| `check_mono` | Folded to mono the window keeps less than half its power. | Find the layer that causes it (wide `width`, strongly stereo echoes or chorus) and narrow it with `width` or `bass_mono_hz`. |
| `check_adjacent_pitches` | Two notes a semitone apart overlap for a noticeable time. | Listen in context; if unwanted, move one an octave, shorten it, or try `suggest`. |

## Harmony and returns

`harmony` per window lists the pitch classes present, the notes carried in from before, the lowest note and the thirds above it, and possible semitone clashes (`phyzome guide harmony`). `returns` finds replays of captured motifs, exact or varied (`phyzome guide memory`).

## Good habits

- Measure the print you mean: render to a fresh folder after each change and pass that `mix.wav`.
- Compare the same windows before and after a change, not the whole piece at once.
- To find which layer causes a flag, audition the window with layers muted or soloed (`phyzome guide takes`, `phyzome schema audition`).
- Say what you measured. A lower `above_5000` in `bands_dbfs` means less energy above 5 kHz in that window, not that it sounds better.

## The suggester

`suggest` is the other read-only lens: it proposes octave moves that make one chord change move less. Its `advice` says what an option or a refusal means; see `phyzome guide harmony`.

Deeper: `phyzome guide mixing`, `phyzome guide delivery`.
