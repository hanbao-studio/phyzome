# Contract

What a script or an agent may rely on in PHYZOME, and what it may not.

0.5.1 is the first public version, and these promises start with it: 0.5.1 and every later 0.5.x release keep everything below. 0.5.0, a private build, had the same commands and outputs plus a command named demo, which 0.5.1 removed. A later minor version (0.6) may change commands, outputs and inputs and will say what changed; project files are promised for longer ([below](#project-files)). `phyzome --version` gives the version.

## Commands

- The command forms are the ones `phyzome help` lists under `usage`. Every listed form keeps its name, its arguments and their order. New commands and new forms may be added.
- A JSON argument is one shell argument holding one JSON value. Paths are ordinary file paths.
- `phyzome`, `phyzome help`, `phyzome --help` and `phyzome -h` all say, in the field `help`, that `phyzome skill` prints the working instructions.

## Output and exit status

| Outcome | Exit status | stdout | stderr |
| --- | --- | --- | --- |
| success | 0 | one JSON object on one line | nothing, except the opt-in lines below |
| success of `skill`, `guide TOPIC` or `licences` | 0 | Markdown text | nothing |
| refusal or failure | not 0 (1 for every refusal PHYZOME reports) | nothing | one JSON object on one line |

- Every JSON success object has `ok` true, `command` (a string) and `version` (the tool version as a string, as `phyzome --version` prints it).
- **The one exception:** `inspect FILE` prints exactly the project object, so it can be saved as a project file. Its `version` is the project format version, the integer 1. `inspect FILE --revision` follows the rule above and holds the project under `project`.
- A check that runs and fails is a success: `fit FILE JSON` exits 0 with `pass` false.
- Every error object has `ok` false, `version` and `error` (a string). It may also have `completed` true: the operation was done but its response could not be written, so do not repeat it. A command line PHYZOME cannot read (no command, an unknown command, wrong arguments) also gets `help` and `usage`, both strings.
- Exit status 0 means success. Every refusal or failure PHYZOME reports exits with 1 and its error object; a crash that PHYZOME could not report (a panic) exits non-zero with another code, such as 101, and may print no JSON. A bare `phyzome` is an unread command line: exit 1, with the help in its error object. When the reader of stdout closes the pipe early (`phyzome schema` piped into head, say), the command still completes and exits 0 without a message.
- Opt-in lines on stderr, written only after a success: `PHYZOME_METERS=1` with `render` adds one JSON object of meters; `PHYZOME_CACHE_LOG=1` adds one JSON object under `phyzome_cache`; a live `preview` writes one JSON object when it is ready. Each carries `version`. With several of them, stderr has one object per line.

## JSON fields

- **Outputs.** From 0.5.1 through 0.5.x no key of a success object is removed or renamed and no key changes its JSON type, at every depth: nested objects and the elements of arrays too (`candidates[].bpm`, `checks[].pass`, `stems[].file`, `windows[].audio.bands_dbfs`). New keys may be added: read the keys you need. Key order and spacing are not part of the contract.
- **The catalogs** `params`, `musician` and `schema` promise their top-level keys only: what lies below describes the binary and grows with it.
- **Keys that can be null.** Some keys are present but null when they do not apply: `cache status` `reason` (null when the cache is usable); `deliver` `target_lufs` and `ceiling_dbfs` (null when not asked for), and in `fit FILE JSON` the same in `checks[]` along with `checks[].reason` (null when nothing stops the check); `fit JSON` `candidates[].markers[].reason`; `diagnose` `loudness`, `bands`, `audio_alignment` and each window's `audio` and `rms_delta_db` (null without a WAV, or where nothing was measured), every level in a window's `audio`, `bands_dbfs` values included (null in a silent window), each `bands.score_dbfs` value (null for a silent score), `windows[].longest_rest_beats` and `windows[].harmony.pedal_candidate` (null when there is none); `preview` `first_changed_frame_pre_fade` and the wall-clock `timing` figures (null when not measured); `render` `stems[].peak_dbfs` (a silent stem) and `mix_peak_before_trim_dbfs` (no trim); `audition` `layer_peaks_dbfs` (no `solo` or `mute`) and its values (a layer silent there). A level that cannot be measured is null, not a number.
- **Inputs.** `phyzome schema` describes the project file and every JSON input, with their limits. A request that 0.5.1 accepts is accepted by every later 0.5.x with the same meaning; new optional fields may be added. Unknown fields are refused, never ignored.
- **Projects.** The project format is version 1. Optional fields may be added; a project written without them keeps opening. Project files have their own promise, below.
- **Layers.** Today every layer plays a synthesized voice named by `voice`, one of those `params` lists. The format is not a promise that every layer is a synth voice: a later version may add another kind of layer, so read the fields that describe a layer rather than assume.

tests/contract.rs pins the command list, each success object's keys and JSON types at every depth (the catalogs at the top level), the error object and the exit status against a committed snapshot, tests/contract.snapshot.json; a second test shows each kind of break is caught. An accidental change fails the tests; a deliberate one changes the snapshot.

## Project files

1. **Saved by 0.5.1 or later:** a project file opens and renders in every later 0.x version.
2. **If the format must change** before a major version, the newer version will read the old format and convert it, not refuse the file. The `"version": 1` field of every project file says which format it is in. 0.5.1 has only format 1, so nothing needs converting yet.
3. **A major version** (1.0 and later) may break project files or convert them.
4. **Sound.** The same version (one build of it) renders the same file to identical audio on the same machine. Later versions are meant to keep existing files sounding the same, but not bit for bit. A version that changes how existing files sound will say so in its release notes, and will be the first to record in each project file which version saved it. Files saved by 0.5.1 carry no such record.
5. **Not promised:** an older version opening a file saved by a newer one.
6. **Exported files** are standard: WAV (48 kHz, 24-bit, stereo PCM) and Standard MIDI files stay usable whatever becomes of PHYZOME.

**Files from before 0.5.1.** Project files saved by earlier builds open in 0.5.1 unchanged and their undo history keeps working. Nothing is done to break them, but later versions are not held to them.

## Not covered

- The exact wording of error messages, beyond the structure above.
- The text of `phyzome skill` and of `guide` topics; they improve between releases.
- How long anything takes.
- The bytes of audio across machines or builds: another machine, operating system or compiler can differ in the last bits.
- The format of hidden files beside a project (undo, redo, takes), the stem cache and export manifests: PHYZOME reads its own, but they are not an interface.
- The content of `params`, `musician` and `schema` beyond their top-level keys (above).

Deeper: `phyzome guide errors`, `phyzome guide limits`.
