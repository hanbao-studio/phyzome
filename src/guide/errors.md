# Errors

Reading refusals, guarding edits, and recovering safely when something goes wrong.

## The error object

A refused command writes nothing to stdout, exits 1, and writes one JSON object to stderr: `ok` false, `version`, and `error`. The text says where, what is wrong, and what is allowed. This edit is refused (a leading exclamation mark shows a command that fails):

```sh
! phyzome edit song.json '{"op":"set","layer":"bass","param":"drive","value":1.4}'
```

Its error names the op and its place in the batch, the layer, the field with its allowed range, and the value. Fix that and run again; a further problem is reported then.

An unreadable command line also gets `help` and `usage`.

`phyzome schema NAME` shows what an input accepts, with worked `examples`.

## Guarded edits

1. `phyzome inspect FILE --revision` gives the project and its `revision`.
2. `phyzome diff FILE JSON` previews an edit: `changes` lists each path with before and after, and `revision` is the file it was computed on.
3. `phyzome edit FILE JSON --if-match REVISION` applies it only if the file is still that revision.

A stale revision means the file changed: inspect again and reconsider rather than retrying with the new hash. A batch is all or nothing: the first refused op rejects the whole batch and nothing is saved.

## Undo safely

- `edit`, `undo`, `redo`, `take restore` and `take mix` answer with `changed` and the new `revision`. Undo only a change that said `changed` true.
- `phyzome undo FILE --if-match REVISION`, with the revision that change returned, undoes exactly that change.
- Undo restores the score only. Audio already written stays as it is; render again.

## When a response is lost

If writing the response fails after the command succeeded, the error object has `completed` true; if the reader had closed the pipe, the command exits 0 with nothing written. Either way the change was made: do not repeat it. Inspect the project or output first, as after an interrupted command.

## Files

- `render` writes into a new folder; it replaces only a complete earlier export of its own.
- Each project keeps hidden history beside it (undo, redo, takes). Copy all of it with the file, and work on a copy of anyone else's project.
- PHYZOME locks a project while writing it; if another PHYZOME is busy with it, try again when it is done.

## Common refusals

| Refusal mentions | Usual cause | Fix |
| --- | --- | --- |
| `unknown field` | a misspelled or unsupported key | compare with `phyzome schema NAME` |
| `must be in` | a value outside its limits | use a value inside the range shown |
| `unknown layer` | the id is not in this project | `phyzome inspect FILE` for the real ids |
| a lock's id | an edit would change a protected part | ask before `unlock` |
| `duplicate writer` | a lane or gesture already drives that control | remove it first, in the same batch |
| `already exists` | an output file is already there; PHYZOME never overwrites one | choose a new name |
| `history from an earlier project` | a project was deleted by hand and its hidden undo, redo or takes files remain | choose another name, or remove the files the message names if that project is really gone |
| `inside an export` | an output path inside a folder `render` wrote | write beside that folder, not in it |

Deeper: `phyzome guide takes`, `phyzome guide memory`, `phyzome guide contract`.
