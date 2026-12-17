# Loops

What a loop is in PHYZOME, what is lost at the joint, and how to arrange a loop that repeats acceptably.

PHYZOME has no loop mode. What you can make, and what you lose:

- `render` prints the score plus the fixed tail, so its files are longer than the loop and do not repeat cleanly.
- `deliver` with `seconds` equal to the score's length and `fade_seconds` zero writes exactly one pass of the loop with a hard cut at its end. The score's length in seconds is `seconds` in the response of `new`, or under `score` in the response of `cues`. A short fade instead avoids a click at the cut but dips at every repeat.
- Whatever still rings at the cut (releases, echoes, rooms) is lost: it does not wrap around to the start of the loop, so the first beat carries no echo or room from the end, as it would after a real previous pass.

In the arrangement, so the joint is acceptable:

1. Let the last bar thin out or decay: no new long notes near the end, and short `release_ms` on the layers that sound there.
2. Keep `space` and the sends low on layers that ring across the end, or close the sends with a lane before the last beat.
3. End every note by the loop's end (notes cannot cross it anyway) and start the first bar with something that hides the seam, such as a drum hit or a new chord.
4. To hear what a perfect join would sound like, write the loop twice in a score twice as long and audition across the middle; the delivered loop cannot carry that tail over.

Deeper: `phyzome guide endings`, `phyzome guide delivery`; `phyzome schema deliver`.
