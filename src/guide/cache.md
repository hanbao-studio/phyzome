# Cache

The stem cache: why reprints are fast, and how to inspect, check or switch it off.

`render`, `audition`, `preview`, `fit FILE JSON` and `deliver` keep each layer's audio in a cache. After an edit, only the layers whose sound can have changed are synthesized again; the rest are read back. The bytes are the same as an uncached print.

## Reading what happened

Responses of `audition`, `deliver` and `fit FILE JSON` list `synthesized`, `reused` and `silent` layers. After a one-layer edit, `synthesized` should name only that layer. If every layer is synthesized, something shared changed (tempo, length, seed), or this is a new build.

`PHYZOME_CACHE_LOG=1` adds one JSON line to stderr after a print, with each layer's result. With `PHYZOME_METERS=1` as well, stderr has two lines: read them one by one.

## Controls

| Setting | Effect |
| --- | --- |
| `PHYZOME_CACHE=off` | no cache; same bytes, slower |
| `PHYZOME_CACHE=verify` | synthesize every cached layer again and fail on any difference |
| `PHYZOME_CACHE_DIR` | where the cache lives |
| `PHYZOME_CACHE_MAX_BYTES` | its size cap |

`phyzome cache status` shows the location, entries, size and the engine identity; `phyzome cache clear` empties it.

## Rules

- Point `PHYZOME_CACHE_DIR` at a private directory of its own, never inside a project folder or an export. An existing directory is used only if it belongs to you, is not writable by others, and is empty or already a PHYZOME cache.
- If a print sounds wrong after an upgrade, print again with `PHYZOME_CACHE=verify`.
- If the cache cannot be used, every command still works, without it, and the cache log gives the reason; nothing fails because of it.

Deeper: `phyzome guide takes`, `phyzome guide delivery`.
