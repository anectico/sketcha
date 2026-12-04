# Sketcha

A hand-drawn infinite whiteboard written in Rust with Zed's GPUI, compiled to WebAssembly and
rendered on the GPU (WebGPU, with a WebGL2 fallback). It runs entirely in the browser as static
files: no account, no backend, everything stays on your device. Use it at **https://sketcha.cc**,
or download **Sketcha for Mac**, a native app built from the same code
(https://github.com/anectico/sketcha/releases/latest).

Beyond sketching it covers what whiteboards usually leave out: tables, rich text, LaTeX maths,
syntax-highlighted code, layers, frames you can present as slides, and version history.

![Sketcha showing a hand-drawn table, a code block, LaTeX formulas and a sketched flowchart](.github/readme/sketcha.png)

## Run

Needs Rust (stable, with the `wasm32-unknown-unknown` target; `rust-toolchain.toml` sets it up)
and `wasm-bindgen-cli` matching the version in `Cargo.lock` (optionally `wasm-opt`):

    cargo install wasm-bindgen-cli wasm-opt --root .tools

Then:

    scripts/serve.sh          # release build + http://localhost:8080
    scripts/serve.sh --dev    # faster debug build
    scripts/build.sh          # build only, into web/pkg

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
  Maths worksheet, Lesson slides (ready to present), Mind map and Tier list (S/A/B/C/D rows on a
  locked layer, with items to drag into them).
- **Your own templates**: "Save this board as a template" (in the + menu or the ☰ menu) keeps a copy
  of the board in My templates. Click a template to start a board from it, double-click its name
  to rename it. Each template can be shared two ways:
  - **Link** (link button): the template is compressed into the URL after `#template=`, so no
    server is involved. Opening the link asks "Use this template?" and then adds it to My templates.
    Images are left out of links; links over ~60 KB are refused.
  - **File** (download button): a `.template.json` file, images included. Open it with ⌘O or drop it
    on the page to add it to My templates.
  Re-importing a template you already have opens the existing one instead of adding a copy.
- **Library** (books button): save a selection for reuse, plus built-in shapes
  (sticky note, decision, database, person, cloud, labelled box).

## Saving, files and export
- **Autosave** to the browser's IndexedDB (much larger than localStorage; the app also asks the
  browser to keep the data from being cleared). Older localStorage data is migrated automatically.
  If a save ever fails, the status turns red: "NOT SAVED — use Backup all".
- **Backup reminder**: after 7 days without a backup (Backup all, or saving your only board to a
  file), the status in the bottom-right corner shows "No backup for N days — Back up"; click it to
  back up. If the browser refuses to protect the stored boards from being cleared, it says so after
  3 days instead.
- File actions live in the ☰ menu (top left).
- **Open / Save** (⌘O / ⌘S): one board as a `.board.json` file. Opening never overwrites —
  it adds a new tab. **Backup all** (⌘⇧S) saves every board in one file, and Open restores it.
- **Saving back to the same file** (Chrome, Edge and other Chromium browsers): the first ⌘S asks
  where to save; after that ⌘S writes to that file directly, even after a reload (the browser may
  ask once to allow editing it). A board opened with ⌘O saves back to the file it came from.
  **Save board as…** (⌥⌘S) picks a new location. Keep the file in iCloud Drive, Dropbox or
  Google Drive to have it on every device. Safari and Firefox download a new copy on each save.
- **Share a board by link** (☰ → Copy link to board): the board is compressed into the URL after
  `#board=`. That part of a URL is never sent to a server, so the board travels only inside the link.
  Opening it shows a preview and opens a copy as a new board; the sender's board is never affected.
  Images are left out and links over ~60 KB are refused — send the board file for those.
- **Export PNG / SVG** (⌘⇧E for PNG): the selection, or the whole board if nothing is selected.
  SVG is fully vector with the fonts embedded; PNG is rendered at 2×.

## Sketcha for Mac
A native macOS app (Apple Silicon and Intel, macOS 11+) built from the same Rust code with GPUI's
Metal renderer. Boards are stored in `~/Library/Application Support/Sketcha`. It has a full menu
bar, native open/save dialogs (⌘S writes back to the file a board came from), opens board files
and images from Finder ("Open With → Sketcha") or by dropping them on the window, pastes images,
and exports PNG/SVG. Board and template links it copies open on https://sketcha.cc.

**Automatic updates** use [Sparkle](https://sparkle-project.org) 2.10.1 (`scripts/fetch-sparkle.sh`
downloads it and checks its SHA-256). The app checks
https://github.com/anectico/sketcha/releases/latest/download/appcast.xml once a day, and
"Check for Updates…" checks right away. Each release attaches `appcast.xml`, written by
`scripts/make-appcast.sh`, which signs `Sketcha.dmg` with Sketcha's EdDSA update key; the app only
installs an update whose signature matches the public key in `macos/Info.plist` and whose code
is signed by the same Developer ID team. Sparkle is only built into release builds
(`--features sparkle`); `cargo run` builds without it and "Check for Updates…" opens the releases
page instead.

If the app crashes, it records what happened and offers on the next launch to open a pre-filled
GitHub issue; the web app shows a "Sketcha hit a bug" screen with Reload and Report buttons.
Nothing is sent anywhere unless the user submits the issue.

    cargo run                         # run the native app in debug mode
    cargo test                        # unit tests (files, links, input repair, parsers)
    scripts/build-macos.sh --native   # signed Sketcha.app + Sketcha.dmg for this Mac only
    scripts/build-macos.sh            # universal (Apple Silicon + Intel) build

`build-macos.sh` signs with the first "Developer ID Application" certificate in your keychain
(or ad hoc if there is none) and notarizes when `NOTARY_KEYCHAIN_PROFILE`, or
`APPLE_API_KEY_PATH` + `APPLE_API_KEY_ID` + `APPLE_API_ISSUER`, are set. Output goes to
`target/macos/`.

**Releasing is automatic, once a week.** Every push to `main` only updates the website. The Mac
app is released by `.github/workflows/release.yml` every Tuesday at 15:00 UTC, and only if the app
(`src/`, `assets/`, `macos/`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`) changed since the
last release; otherwise the run does nothing. For an urgent fix, release right away with Actions →
"Release the Mac app" → **Run workflow** (or `gh workflow run release.yml`). Either way it releases
the newest `main` commit that passed CI.

`scripts/release-plan.sh` compares that commit with the latest `v*` tag and picks the next patch
version (1.0.0 → 1.0.1 → 1.0.2 …). The `version` in `Cargo.toml` only sets the release line:
change it to `1.1.0` to start 1.1.x, or `2.0.0` for 2.x.

CI then builds the universal app on a GitHub macOS runner, signs it with the Morco Labs Developer
ID certificate, notarizes and staples `Sketcha.app` and `Sketcha.dmg`, verifies them with
`scripts/verify-macos.sh` (both architectures, team ID, tickets, Gatekeeper), creates the tag
`vX.Y.Z` on the released commit and publishes the DMG with release notes. Releases run one at a
time, and the version is picked only once the previous release has finished. The signing secrets
(`MACOS_CERTIFICATE`, `MACOS_CERTIFICATE_PASSWORD`, `APPLE_API_KEY`, `APPLE_API_KEY_ID`,
`APPLE_API_ISSUER`) live in the `release` environment, which only `main` can use.

If CI is unavailable, `scripts/release-macos.sh` releases the same version from a Mac that has the
Developer ID certificate in its keychain and the `MegaCleaner-Notarize` notarytool profile.

The latest app is always at https://github.com/anectico/sketcha/releases/latest/download/Sketcha.dmg.

## Contributing
Enable the secret-scanning pre-commit hook once per clone (needs `brew install gitleaks`):

    git config core.hooksPath .githooks

Never commit API keys, tokens or signing keys — they belong in `.env` / `.dev.vars` (gitignored),
Cloudflare secrets or GitHub Actions secrets. See "Secrets" in [AGENTS.md](AGENTS.md).

## Install & offline
Sketcha is an installable web app (Install button in Chrome/Edge's address bar, "Add to Dock" or
"Add to Home Screen" in Safari) and works fully offline after the first visit. Installing matters on
Safari, which clears a site's storage after 7 days without a visit unless the app is installed.

- `web/sw.js` caches the app on first load and serves it from the cache from then on. `build.sh`
  writes `web/pkg/build.js` with a build ID (a hash of every file) and the list of files to cache;
  a new build gets a new cache, the old one is deleted, and users get the update on the next launch.
- The service worker is not registered on `localhost`, so `scripts/serve.sh` always shows the
  latest build. Use `http://127.0.0.1:8080` to test offline mode locally.
- The page sets a strict Content-Security-Policy; `web/_headers` adds the headers a meta tag can't
  (`frame-ancestors`, `nosniff`) and stops caching of `sw.js` and `pkg/` on Cloudflare (Workers or Pages) and Netlify.

## Deploy
Sketcha is live at **https://sketcha.cc**, served as static assets on Cloudflare Workers
(free, no Worker code runs). `wrangler.jsonc` points at `web/` and attaches the `sketcha.cc` domain.
`www.sketcha.cc` is a tiny separate Worker in `redirect/` that sends every request to `sketcha.cc`
with a 301, so there is only one origin and users' locally stored boards never split in two.

**Every push to `main` deploys automatically** through GitHub Actions (`.github/workflows/ci.yml`):

| Job | Runs on | What it does |
|-----|---------|--------------|
| Secret scan | every push and pull request | gitleaks over the full git history |
| Web build | every push and pull request | release wasm build with warnings as errors, 25 MiB file check |
| macOS build | every push and pull request | native build with warnings as errors, so the Mac app keeps compiling |
| Deploy | `main` only (each push, or Actions → CI → Run workflow), after the scan and web build pass | deploys `web/` and the `www` redirect, then checks the live site serves the new build |

The Deploy job runs in the `production` environment, which only `main` may use; it holds the
`CLOUDFLARE_API_TOKEN` secret (a Cloudflare "Edit Cloudflare Workers" token limited to the
sketcha.cc zone), and the account ID is the repository variable `CLOUDFLARE_ACCOUNT_ID`.

The Mac app is released separately, weekly or on demand (see "Sketcha for Mac").

Manual deploy, only if CI is unavailable: `scripts/build.sh && wrangler deploy && (cd redirect && wrangler deploy)`.
To self-host instead, publish the `web/` folder to any static host.

## Size
The app is 3.2 MB gzipped (7.5 MB raw, down from 17.6 MB): `opt-level = "z"`, fat LTO,
`wasm-opt -Oz`, and fonts subsetted to the characters we use (`scripts/subset-fonts.sh`,
originals in `assets/fonts/original/`). Serve it from a host that compresses (most do).

## Features

| Area | What you get |
|------|--------------|
| Tables | Table tool (B); Tab/Enter cell navigation; + / − rows & cols; header row; paste a Markdown or spreadsheet (TSV) table; typing a Markdown table into a text element turns it into a table |
| Rich text | Per-character colour, highlight and bold, with a real caret, mouse/keyboard selection and ⌘B / ⌘⇧H |
| Boards | Board tabs (add, rename by double-click, delete with confirmation), autosaved to IndexedDB |
| Paper | Blank, Dots, Grid, Ruled (with margin) and Isometric |
| Maths | Formula tool (F): type LaTeX in an inline editor and see it typeset live by a built-in Rust TeX layout engine — fractions, roots, sub/superscripts, ∑/∫ with limits, Greek, \\left…\\right, matrices/cases, accents, \\mathbb; paste `$$…$$` to create one; unknown commands show in red |
| Code | Code tool (C): monospace block, live highlighting, auto-indent, Tab inserts spaces |
| Layers | Layers panel: show/hide, lock, rename, reorder, delete, move selection to a layer |
| Arrows | Arrows bind to shapes and re-attach deterministically; S/M/L arrowheads (small by default) |
| Drawing | Partial eraser cuts freehand strokes; highlighter tool (M); sharp/round edges; pen pressure |
| Performance | GPU rendering, cached stroke geometry, viewport culling; a board with 2,000 shapes pans at ~120 fps |
| Safety of your work | IndexedDB autosave, version history, board files, full backups, PNG/SVG export |
| Self-hosting | Static files only: `web/` can be served by any web server |

## Roadmap (planned, not built yet)
1. **Sketcha Cloud** (paid) — sync across devices and real-time collaboration on a small server
   (Cloudflare Workers + Durable Objects) syncing edits with CRDTs.

Also not done: stylus eraser button.

## Shortcuts
H hand · V select · R rect · D diamond · O ellipse · A arrow · L line · P draw ·
M highlighter · T text · C code · F formula · B table · I image · S frame · E eraser
⌘G group · ⌘⇧G ungroup · ⌘' snapping on/off · F5 or ⌘⇧Enter present · ⌥⇧D dark mode ·
⌘S save board · ⌥⌘S save as · ⌘O open · ⌘⇧S backup all · ⌘⇧E export PNG · ⌘Z / ⌘⇧Z undo/redo · ⌘D duplicate · ⌘C/⌘V copy/paste · ⌘A select all · Del delete ·
Enter edits the selected text/table · double-click canvas adds text · Space+drag pans ·
Ctrl/⌘+scroll zooms · while editing: ⌘B bold, ⌘⇧H highlight, Shift+arrows select

## Project structure
```
src/
  main.rs          entry point: fonts, window
  app/             whiteboard state and behaviour
    mod.rs         state, setup, core accessors
    pointer.rs     mouse input        keyboard.rs   shortcuts
    touch.rs       touch, pinch, pen  editing.rs    in-place text editing, IME
    undo.rs        undo/redo          commands.rs   style, delete, duplicate, zoom
    arrange.rs     groups, align, snapping
    arrows.rs      arrow binding      hit.rs        hit-testing
    boards.rs  layers.rs  tables.rs  images.rs  files.rs
    library.rs     built-in templates, library  present.rs   presentation
    templates.rs   user templates: save, share by link or file
    versions.rs    version history
  ui/              rendering
    mod.rs         canvas frame, text layer, render entry
    tools.rs       toolbar, hints, properties panel
    panels.rs      layers, library, history panels
    chrome.rs      top bar, menus, tabs, overlays, status
  model/           scene.rs (elements, boards, geometry), text.rs (rich text, code, tables)
  render/          paint.rs, rough.rs (hand-drawn paths), svg.rs, theme.rs, fonts.rs, icons.rs
  math/            LaTeX: parse.rs, layout.rs
  content/         templates.rs, demo.rs
  storage.rs       autosave, board/template files, template links, images, history, library, input validation
  platform/        wasm.rs + glue.js (browser), native.rs (desktop fallback)
web/               static page (build output in web/pkg)
assets/fonts/      subsetted fonts (originals in assets/fonts/original)
assets/icons/      Lucide SVG icons embedded into the binary
scripts/           build.sh, serve.sh, subset-fonts.sh
```

GPUI comes from the `gpui-pre` 0.3.14 crates (snapshot of zed@f126950, incl. `gpui_web`).
Fonts (OFL): IBM Plex Sans (UI), Kalam (hand-drawn), JetBrains Mono (code), STIX Two Text + Noto Sans Math (maths).
Icons: [Lucide](https://lucide.dev) v1.66.0 (ISC, see `assets/icons/LICENSE`); style previews such as
stroke width, roughness and fill are still drawn in code.

## License

Copyright 2026 Anectico. Sketcha is licensed under the [GNU Affero General Public License v3.0](LICENSE)
(AGPL-3.0-only). If you run a modified version as a network service, you must offer its source
to its users.
Bundled fonts keep their own SIL Open Font License (`assets/fonts/OFL.txt`).
