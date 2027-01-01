# Asemic writing

Build an alphabet of invented marks, then join them into words. The shapes
suggest handwriting without encoding a message. Each glyph starts and ends at
fixed points on a seven-hexagon grid, so neighbouring strokes can meet even
when the rest of the drawing varies.

[![Two generated words with the underlying grid above and the ink paths below](../reference/asemic-writing.svg)](../reference/asemic-writing.svg)

## First page

From the `asemic-writing` directory, with a Rust toolchain that supports
edition 2024, run:

```sh
cargo run --locked -p word-composer
```

The composer makes its own alphabet at startup. No input file is required.
Set **Letter spacing** to zero to join adjacent glyphs. Try **Use bspline**
to round the shapes without changing the sequence of letters.

## Make your own alphabet

1. Run `cargo run --locked -p glyph-editor` from the same directory. The
   first batch appears automatically. Green and red dots mark the start and
   end of each glyph.
2. Move **Selected glyph** (zero-based) to position the blue outline, then
   use **Accept selected**. Repeat for other candidates, or use **Accept all
   visible** to take the entire batch. **Generate batch** gives you fresh
   candidates. Switch **View library** on to inspect your collection and
   off to return to the candidates.
3. Set **Library file** to a new filename such as `my-marks.json` and use
   **Save library**. Saving replaces the file. Load an existing collection
   before adding to it.
4. Start `word-composer`, enter the same path and use **Load library**.
   This replaces the current alphabet and composes a fresh page. Relative
   paths use the directory you launched each app from. If the page does
   not change, check the terminal for a load error.

## Controls

Both apps use **Hex size** for scale. **Vertex jitter** moves internal
points while the ends stay fixed. **Control point jitter** varies the
curves. **Tightness** applies only to the default Catmull–Rom curves.

### Glyph editor

| Controls | Effect |
| --- | --- |
| Min / max path length | Bounds on the number of edges in the main stroke. |
| Max edge visits / max vertex visits | Limit retracing and returns to the same point. |
| Backtrack probability | Allow an immediate reversal during sampling. |
| Decoration probability / max decorations per glyph | Control how often short branches appear and cap their number. |
| Max decoration branch length / branch continuation probability | Limit branch length and tune the chance of extending a branch. |
| Batch size | Number of candidates requested on the next batch. |
| Remove index / remove glyph | Remove a zero-based library entry. Save again to keep the change on disk. |

### Word composer

| Controls | Effect |
| --- | --- |
| Alphabet size / generate alphabet | Replace the in-memory alphabet with a random one. |
| Matrix seed / vowel fraction | Set before generating or loading an alphabet. These shape which glyphs tend to follow one another. |
| Nb r / nb p | Word length parameters. Raise r for longer words or raise p for shorter words, on average. |
| Word count / regenerate | Rebuild the word list using the current length and count settings. |
| Columns / word spacing | Fill columns in turn and set the vertical gap in units of glyph height. |
| Letter spacing | Add a gap in units of hex size, or use a negative value for overlap. |

**Regenerate** reuses the current transition matrix. If a page extends
beyond the paper, try a smaller hex size or fewer words.

See the [design notes](asemic-writing-project.md) for the graph and
sampling algorithms. The two apps above cover glyphs and words.
