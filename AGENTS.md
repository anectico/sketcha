# AGENTS.md

Guide for AI coding agents working on Sketcha.

## Hard rules

- **Never write comments in code.** No `//`, `///`, `//!` or `/* */` in Rust, no `//` in JS,
  no `#` comments in shell scripts (the shebang line is fine), no `<!-- -->` in HTML.
  Code must explain itself through names, small functions and types. Put explanations in
  README.md or in commit messages instead. When editing a file that still has a comment,
  remove it.
- Commit only when asked.
- **Never put a secret in the repository.** See "Secrets" below; this rule has no exceptions.
- Never change `SUPublicEDKey` in `macos/Info.plist` or the bundle id `cc.sketcha.Sketcha`:
  installed apps would stop accepting updates.
- Do not start roadmap items (Sketcha Cloud, real-time collaboration, the Mac app) unless asked.
  The free web app stays local-first: no servers, accounts or tracking in it.

## Secrets

Sketcha is open source and runs entirely in the browser: everything in `src/`, `web/`, `scripts/`
and the compiled wasm/JS is public. There is no safe place for a secret anywhere in the code.

A secret is anything that grants access or costs money: API keys, tokens, passwords, OAuth client
secrets, JWT/session signing keys, database URLs with credentials, private keys, signing
certificates (`.p12`, `.p8`, Apple `AuthKey_*`, the Sparkle EdDSA private key), Cloudflare API tokens, webhook URLs.

- Never write a secret into source code: not in a `config.rs`, a `const`, a default value, a test,
  a fixture, a script, the README, a commit message or an example. Not even a "temporary" or
  "test" key, and not obfuscated, base64-encoded or split into pieces.
- Non-secret configuration (public URLs, limits, feature flags, a Cloudflare Turnstile *site* key)
  may live in code. If unsure whether a value is secret, treat it as one and ask.
- Where secrets go instead:
  - local development: `.env` or `.dev.vars` (both gitignored); add the variable name with a
    placeholder value to `.env.example` / `.dev.vars.example`
  - Cloudflare Workers in production: `wrangler secret put NAME` or the dashboard, read at runtime
    from the Worker's `env`
  - CI: GitHub Actions secrets
  - Apple signing, notarization and the Sparkle update key: the macOS keychain locally, GitHub
    Actions secrets (`release` environment) in CI
- A secret must only ever be used on a server or in CI, never shipped to the browser or the app.
- Never weaken the secret patterns in `.gitignore`, never `git add -f` an ignored file, and never
  bypass the hook with `git commit --no-verify`.
- Do not commit real user boards (`*.board.json`, backups); they are gitignored for that reason.
- If a secret is found in the code or in git history: stop and tell the user immediately. The secret
  must be revoked and replaced; deleting it or rewriting history is not enough.

Safety nets (they do not replace the rules above):

- `.githooks/pre-commit` runs gitleaks on staged changes. Enable it once per clone with
  `git config core.hooksPath .githooks` (needs `brew install gitleaks`).
- `.github/workflows/ci.yml` scans the full history on every push and pull request.

## Build and run

    scripts/serve.sh          # release build + http://localhost:8080
    scripts/serve.sh --dev    # faster debug build
    scripts/build.sh          # build only, into web/pkg
    git push origin main      # CI builds, checks and deploys https://sketcha.cc
    cargo run                 # native macOS app (debug)
    cargo test                # unit tests; CI runs them, keep them passing
    scripts/build-macos.sh    # signed Sketcha.app + Sketcha.dmg in target/macos
    scripts/release-plan.sh   # what the next push to main would release

Check compilation with `cargo build --target wasm32-unknown-unknown`. A native
`cargo check` fails on machines without the Metal shader compiler; that is expected.
The build must finish with zero warnings, and so must the native `cargo build`
(CI builds both with warnings as errors). Deploys happen only through CI on `main`: every push deploys the web app, so only push to `main`
when asked. The Mac app is released by `.github/workflows/release.yml` weekly (Tuesdays, only if
the app changed) or on demand with `gh workflow run release.yml`; run that only when asked.
Never create `v*` tags by hand; the release workflow creates them.

## Layout

    src/main.rs        entry point, font loading, window
    src/app/           Whiteboard state and behaviour, one file per concern
                       (pointer, keyboard, editing, undo, arrange, present, versions, ...)
    src/ui/            rendering of the window: canvas frame, text layer, tools, panels, chrome
    src/model/         scene (elements, boards, geometry, hit-testing) and rich text
    src/render/        canvas painting, rough path generator, SVG export, theme, fonts
    src/math/          LaTeX parser and TeX-style layout
    src/content/       templates, built-in library, demo boards
    src/storage.rs     autosave, board files, images, version history, input validation
    src/platform/      browser glue (wasm.rs + glue.js) and the macOS platform (native.rs)
    src/app/menu.rs    macOS menu bar and its actions (native only)
    src/app/updater.rs Sparkle automatic updates (only with --features sparkle)
    src/crash.rs       panic hook: crash screen (web) / report offer on next launch (Mac)
    macos/             Info.plist template, app icon (icon.svg → Sketcha.icns)
    web/               static page, PWA manifest, icons, service worker (sw.js), _headers;
                       build output goes to web/pkg (build.js lists the files sw.js caches)
    assets/fonts/      subsetted fonts; originals in assets/fonts/original
    scripts/           build, serve, font subsetting
    .githooks/         pre-commit secret scan
    redirect/          www.sketcha.cc → sketcha.cc redirect Worker
    .github/workflows/ ci.yml: secret scan, web and macOS builds, deploy from main;
                       release.yml: weekly / on-demand signed Mac release

## Conventions

- `impl Whiteboard` is split across `src/app/*.rs` and `src/ui/*.rs`; child modules use
  `use super::*;`. Methods called from sibling modules are `pub(crate)`.
- Colours are authored for the light theme; pass UI colours through `theme::ui` and canvas
  colours through `theme::canvas`.
- Everything loaded from disk, IndexedDB or imported files is untrusted: validate it in
  `storage::fix_ids` and friends.
- New characters shown in the UI must exist in the font subsets (`scripts/subset-fonts.sh`).
- Verify UI changes in the browser, and delete any test boards you create.
- The service worker is skipped on `localhost`; test offline behaviour at `http://127.0.0.1:8080`.
  New files that must work offline go in `web/` and are picked up by `build.sh` automatically.
- `index.html` has a strict Content-Security-Policy: no inline scripts, no `eval`, no third-party
  origins. Keep it that way; put new scripts in their own files under `web/`.
