# ex-concept — a hand-drawn whiteboard in Rust + GPUI, in the browser

Infinite canvas built with Zed's GPUI, compiled to WebAssembly and
rendered on the GPU (WebGPU, WebGL2 fallback).

## Run

    ./serve.sh          # release build + http://localhost:8080
    ./serve.sh --dev    # faster debug build

## Everyday tools
- **Images**: paste (⌘V), drag & drop, or the Image tool (I). Stored once in IndexedDB,
  embedded in board files and SVG export. Resizing keeps proportions (Shift to stretch).
- **Snapping & alignment**: shapes snap to other shapes' edges and centres with pink guides
  (hold Alt to skip, toggle with the magnet button or ⌘'); on Grid paper they also snap to the grid.
  Select 2+ items for align buttons, 3+ for distribute. **Group** with ⌘G, ungroup with ⌘⇧G.
- **Touch & pen**: one finger draws/selects like a mouse, two fingers pinch-zoom and pan.
  Stylus strokes follow pen pressure; once a pen is used, fingers only pan (palm rejection).
- **Dark mode**: follows the system at first; toggle with the moon/sun button or ⌥⇧D.

## Explaining & teaching
- **Frames** (S): named areas of the board. Moving a frame moves what's inside it.
- **Present** (▶ button or F5): each frame becomes a slide, in reading order (rows, then
  left to right). Arrows/Space/click to advance, ← to go back, Esc to exit.
- **Version history** (clock button): a version is kept every couple of minutes while you edit,
  plus "Save a version now". Click one to preview it read-only, then restore or go back.
  Restoring first saves the current state as "Before restore", so nothing is lost.
- **Templates**: the + next to the board tabs offers Blank, Flowchart, Retrospective, Kanban,
  Maths worksheet, Lesson slides (ready to present) and Mind map.
- **Library** (books button): save a selection for reuse, plus built-in shapes
  (sticky note, decision, database, person, cloud, labelled box).

## Saving, files and export
- **Autosave** to the browser's IndexedDB (much larger than localStorage; the app also asks the
  browser to keep the data from being cleared). Older localStorage data is migrated automatically.
  If a save ever fails, the status turns red: "NOT SAVED — use Backup all".
- File actions live in the ☰ menu (top left).
- **Open / Save** (⌘O / ⌘S): one board as a `.board.json` file. Opening never overwrites —
  it adds a new tab. **Backup all** (⌘⇧S) saves every board in one file, and Open restores it.
- **Export PNG / SVG** (⌘⇧E for PNG): the selection, or the whole board if nothing is selected.
  SVG is fully vector with the fonts embedded; PNG is rendered at 2×.

## Size
The app is 3.2 MB gzipped (7.5 MB raw, down from 17.6 MB): `opt-level = "z"`, fat LTO,
`wasm-opt -Oz`, and fonts subsetted to the characters we use (`tools/subset-fonts.sh`,
originals in `assets/fonts/original/`). Serve it from a host that compresses (most do).

## Features

| Users asked for (GitHub 👍)               | Here |
|-------------------------------------------|------|
| Tables (260)                              | Table tool (B); Tab/Enter cell navigation; + / − rows & cols; header row; paste a Markdown or spreadsheet (TSV) table; typing a Markdown table into a text element turns it into a table |
| Highlight words (185), colour ranges (145), rich text (38) | Per-character colour, highlight and bold, with a real caret, mouse/keyboard selection and ⌘B / ⌘⇧H |
| Several canvases / tabs (88), "lost my canvas" | Board tabs (add, rename by double-click, delete with confirmation), autosaved to IndexedDB |
| Notebook background (83), isometric grid  | Blank, Dots, Grid, Ruled (with margin) and Isometric paper |
| LaTeX maths (75)                          | Formula tool (F): type LaTeX in an inline editor and see it typeset live by a built-in Rust TeX layout engine — fractions, roots, sub/superscripts, ∑/∫ with limits, Greek, \\left…\\right, matrices/cases, accents, \\mathbb; paste `$$…$$` to create one; unknown commands show in red |
| Code blocks with syntax highlighting (49) | Code tool (C): monospace block, live highlighting, auto-indent, Tab inserts spaces |
| Layers / organising big drawings (30)     | Layers panel: show/hide, lock, rename, reorder, delete, move selection to a layer |
| Arrows jump on resize, heads too big (21) | Arrows bind to shapes and re-attach deterministically; S/M/L arrowheads (small by default) |
| Partial eraser, highlighter, rounded rectangles | Partial eraser cuts freehand strokes; highlighter tool (M); sharp/round edges |
| Pen lag on large drawings                 | GPU rendering, cached stroke geometry, viewport culling; "Perf test" board with 2,000 shapes pans at ~120 fps |
| "I lost my canvas", can't save drawings   | IndexedDB autosave, board files, full backups, PNG/SVG export |
| Self-hosting is hard (54)                 | Static files only: `web/` can be served by any web server; no backend needed |

## Roadmap (planned, not built yet)
1. **Shareable read-only links** — the board compressed into the URL itself, no server needed.
2. **Real-time collaboration** — a small server (e.g. Cloudflare Workers + Durable Objects) syncing
   edits with CRDTs.

Also not done: stylus eraser button.

## Shortcuts
H hand · V select · R rect · D diamond · O ellipse · A arrow · L line · P draw ·
M highlighter · T text · C code · F formula · B table · I image · S frame · E eraser
⌘G group · ⌘⇧G ungroup · ⌘' snapping on/off · F5 or ⌘⇧Enter present · ⌥⇧D dark mode ·
⌘S save board · ⌘O open · ⌘⇧S backup all · ⌘⇧E export PNG · ⌘Z / ⌘⇧Z undo/redo · ⌘D duplicate · ⌘C/⌘V copy/paste · ⌘A select all · Del delete ·
Enter edits the selected text/table · double-click canvas adds text · Space+drag pans ·
Ctrl/⌘+scroll zooms · while editing: ⌘B bold, ⌘⇧H highlight, Shift+arrows select

## Layout
- `src/scene.rs`   — elements, tables, layers, boards, geometry, hit-testing
- `src/text.rs`    — rich text, code highlighter, Markdown/TSV table parsing
- `src/math.rs`    — LaTeX parser + TeX-style math layout
- `src/rough.rs`   — hand-drawn path generator (rough.js-like)
- `src/app.rs`     — state, commands, input, text editing, platform input handler
- `src/ui.rs`      — render pass, text overlays, panels
- `src/paint.rs`   — canvas painting, paper backgrounds, icons
- `src/storage.rs` — autosave, board files, images, version history, library, input validation
- `src/web.rs`     — browser glue: IndexedDB, downloads, file pickers, image decoding, touch/pen, SVG→PNG
- `src/theme.rs`   — light/dark colour mapping
- `src/templates.rs` — board templates and built-in library shapes
- `src/svg.rs`     — SVG export
- `src/fonts.rs`   — bundled font registry
- `src/demo.rs`    — welcome board and perf board

GPUI comes from the `gpui-pre` 0.3.14 crates (snapshot of zed@f126950, incl. `gpui_web`).
Fonts (OFL): IBM Plex Sans (UI), Kalam (hand-drawn), JetBrains Mono (code), STIX Two Text + Noto Sans Math (maths).
