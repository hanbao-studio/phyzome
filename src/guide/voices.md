# Voices

The 13 voices, what each is for, and which controls shape it.

A layer plays one voice. `phyzome params` lists lane targets in `params` and what `set` accepts on any layer in `set`, `tone` included; `about` explains both.

| Voice | Family | Good for |
| --- | --- | --- |
| `poly` | synth | chords, soft keys, drifting stereo parts |
| `velvet` | synth | thick pads and singing leads |
| `round` | synth | bass lines |
| `thump` | drum | kick |
| `rim` | drum | snare or rim click |
| `tick` | drum | hats and small metal |
| `pad` | classic | slow chord beds |
| `lead` | classic | a reed-like melody with vibrato |
| `pluck` | classic | short bell-like notes and arpeggios |
| `bass` | classic | a plain bass with a bright edge |
| `kick`, `snare`, `hat` | classic | drums without a patch |

The synths are shaped by `tone`, their `synth` patch and CC1, the drums by `tone`, their `drum` patch and CC1, and the classic voices only by `tone` and CC1; velocity reaches every voice.

Every voice also takes the mix controls (`gain`, `pan`, `width`, `bass_mono_hz`, `space`, the sends and inserts): see `phyzome guide mixing` and `phyzome guide space`.

## Mono and stereo

A voice's dry sound is either the same on both sides or different:

- Mono: `round`, `bass`, `pluck`, `kick`, `snare`, `hat`, `thump`, `rim`, `tick`.
- Stereo: `poly`, `velvet`, `pad`, `lead`.

`pan` places either kind. `width` widens or narrows only what differs between the sides: on a mono voice that is its echoes, room and chorus, never the dry sound. `space` and the sends return different signals on the two sides, so they make any voice partly stereo.

## Choosing

- Prefer the synths and drums: they have a patch.
- Every voice reads MIDI keys, middle C being sixty; on drums the key sets where the hit settles.
- `diagnose` leaves the drum voices out of its harmony reading.

## What every voice shares

- `tone` is the baseline brightness. Velocity mostly sets level and adds a little brightness; CC1 (`automation`) moves brightness over time, plus more on some voices (`phyzome guide motion`).
- Each note's small variations come from the project `seed`, the layer, the key and the note's start, so moving a note can change its colour slightly. The `stable` performance option drops the note's start time from those variations. On `poly`, `round` and `velvet` the LFO still follows the piece's clock, and every default synth patch has it moving, so identical repeats there also need `lfo_depth` at zero.

## Changing a voice

`{"op":"set","layer":"pad","param":"voice","value":"velvet"}` keeps the layer's notes, CC1, `gain`, `pan`, `width`, `bass_mono_hz`, `tone`, `space`, `mute` and `performance`, and loads the new voice's own default patch. Anything you set on the old patch is gone, so set `voice` first and shape the patch afterwards, in the same batch if you like. The change is refused when the layer has lanes or gestures on controls the new voice lacks, or `performance` settings it does not take (only `stable` applies to every voice): remove or clear them first.

## Default patches

`new`, `add_layer` and a voice change write the voice's default patch, listed by `phyzome params` under `patch_defaults`. The synth defaults are more detuned than finished pieces were and keep the LFO moving; `phyzome guide synths` compares them.

Deeper: `phyzome guide synths`, `phyzome guide bass`, `phyzome guide drums`; starting levels per voice: `phyzome schema new` under `defaults`.
