# Takes

Saving versions, hearing two of them side by side at the same loudness, and keeping one.

## Takes

`phyzome take FILE save NAME` keeps the project's exact bytes as a take. A take never changes and a name is never reused (lowercase letters, digits and underscores, starting with a letter). Takes live in a hidden folder beside the project; keep it with the file.

`phyzome take FILE list` shows every take with its tempo, length, layers and which layers differ from the current project.

## A/B at matched loudness

Given `compare`, an audition (`phyzome audition FILE OUT.wav JSON`) holds take A, half a second of silence, then take B, over the same beats:

`phyzome audition song.json ab.wav '{"start":0,"end":16,"compare":["before","after"]}'`

By default the louder half is turned down to the quieter one's loudness, so you judge the music rather than the level. The response gives each version's loudness before and after, the gain applied, `b_start_frame` (where B begins), `difference_lu_before` (how far apart A and B were, in LU, before matching) and `difference_lu` (after matching: at most a tenth when matched). Either is null when a half is too quiet or short to measure. A matched A/B is not exactly what either print holds; `"match":false` writes two halves that are. `@current` names the project itself.

Present both halves to the person with what changed between them, and let them choose. Include a version without the change: keeping the original is a valid result.

## Keeping one

- `phyzome take FILE restore NAME` makes the project that take's exact bytes.
- `phyzome take FILE mix JSON` builds the project from whole layers of several takes. `phyzome take song.json mix '{"base":"before","layers":{"pad":"after"}}'` takes the pad from `after` and everything else from `before`. The takes must share tempo, length and seed.

Both are one guarded, undoable edit, checked against the project's locks like any edit.

## Undo and redo

- `undo` steps back one changing edit, restore or mix; `redo` re-applies what the last undo took away. Any new change clears the redo history.
- Never undo after a response with `changed` false: nothing was recorded, and undo would remove an earlier change.
- `redo` applies only to exactly the project it was recorded for. If the file changed in between, it is refused as stale: inspect instead of forcing it.
- History is kept beside the project in hidden files. Keep them with it.

Deeper: `phyzome guide errors`, `phyzome guide mixing`; `phyzome schema take_mix`, `phyzome schema audition`.
