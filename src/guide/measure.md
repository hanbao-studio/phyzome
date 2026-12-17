# Measure

Measuring a change: the five frequency bands of `diagnose`, measuring one layer instead of the mix, and the sizes of change to expect.

An agent cannot listen; these measurements are its evidence. Report them as measurements, and let the person listen.

## Frequency bands

`phyzome diagnose FILE WAV` measures a print of the score, four seconds per window. `bands_dbfs` in each row gives the level in five bands, and `score_dbfs` under `bands` gives each over the whole score (the tail left out): `below_150`, `150_500`, `500_1500`, `1500_5000` and `above_5000`, in hertz. Each edge is an 8th-order Butterworth filter, 48 dB per octave and −3 dB at the edge, so a sine at one band's centre is about 40 dB or more down in its neighbours. Use these for brightness and warmth.

## Empty bands and silence

Near the floor a level means nothing audible. Treat a band below −120 dBFS, or more than 60 dB below the stem's loudest band, as empty, and do not report a change there as a result:

- The last bit of a 24-bit file alone reads −141 to −162 dBFS per band, and a steady 24-bit sine leaves about −150 dBFS in a band it does not reach.
- Each filter passes a little from beyond its edge: a 2 kHz sine read 66 dB below itself in `above_5000`, and a 4 kHz sine 69 dB below in `500_1500`. A band that far below a strong neighbour may hold only that leakage.
- −120 dBFS, with full scale played at 110 dB SPL, is −10 dB SPL: below the threshold of hearing.

In a window of exact silence `rms_dbfs`, `peak_dbfs`, `correlation`, `balance`, the other levels and every band are null, not a number; `correlation` is also null when one side alone is silent. `score_dbfs` holds null for a band only when the whole score is silent.

Measured on single-layer stems, as a guide to sizes:

- An EQ cut (`eq_db -12` at `eq_hz 6000`) on a `round` line lowered `above_5000` by about ten decibels; the same cut at `eq_hz 100` lowered `below_150` by about eleven and left `above_5000` unchanged.
- `tone` from `tone 0.25` to `tone 0.55`, the patches `new` writes, four-note chords across `poly: key 45–67`: `above_5000` rose up to seven to nine decibels on `poly` and eleven to thirteen on `velvet`. On `poly`, `tone 0.36` to `tone 0.5` gave three to four, and a darker patch about one less. On `pad` that band stayed empty; `1500_5000` moved instead. On lines around `lead: key 69–76`, `pluck` and `lead` rose three.
- The same `round` line an octave lower raised `below_150` by about eight decibels and lowered the other bands by eight to eleven.

The older `low_dbfs`, `high_dbfs` and `high_to_full_db` keep their meaning: one-pole filters at 120 Hz and 2 kHz, 6 dB per octave. On bass material that "high" reading is mostly low-frequency leakage: a −12 dB cut at 6 kHz moved `high_to_full_db` by a few hundredths of a decibel. Use the bands.

## Measure the layer you changed

The mix is dominated by its loudest layers and can move the wrong way. Measure one layer on its own:

- its stem from `render`: `phyzome diagnose FILE DIR/stems/ID.wav`;
- or an audition of the whole print with only that layer (`"solo":["ID"]`, no `start` or `end`), which has the print's length that `diagnose` requires.

The audio fields then describe that layer; `starts`, `held`, `harmony` and `returns` still describe the whole score. Compare the same windows, or `score_dbfs`, before and after.

Deeper: `phyzome guide diagnose`, `phyzome guide words`.
