# pult

A personal virtual audio mixer for Windows in Rust (Linux and macOS are meant to work too, see README). The README and
`docs/` are in German on purpose; code, code comments and commit messages are in English.

## Layout

- `crates/pult-core`: mixing, routing, levels, drift control; no device I/O, fully testable.
- `crates/pult-engine`: devices through `cpal`, profiles, process loopback (`ffi`).
- `crates/pult-hub`: the local control interface on `appkit-hub` (`docs/CONTROL.md`), with the remote control page in
  `crates/pult-hub/ui` (one HTML, one JS, two CSS files, vanilla, no build step; CSP and Trusted Types in `src/pages.rs`).
- `crates/pult-app` (the window), `pult-cli`, `pult-midi`, `pult-plughost` (spike).

## Rules

- Real time: nothing allocates, locks or logs in an audio callback (`assert_no_alloc` aborts a debug build).
- `unsafe` only in the `ffi` module of `pult-engine`, in `pult-app` and in `pult-plughost`.
- Measuring runs of an automatic session use only "Voicemeeter In 4" and "Voicemeeter In 5"; every other device may be
  what someone is listening to (README, "Bauen und prüfen").
- CI runs on GitHub's hosted runners (`.github/workflows/ci.yml`: Windows, Linux, macOS side by side after the `plan` job of appkit ci-kit; the paths of every job in `.github/ci-plan.txt`); release and rolling build stay on the author's self-hosted Windows runner. No `pull_request` trigger on purpose (`tools/check-workflows.py` keeps both).

## Checks

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny check
cargo audit --deny warnings   # the ignored advisories are in ci.yml
```

The integration tests of pult-engine are **one** program: a new test file goes to `crates/pult-engine/tests/it/` and
as `mod <name>;` into `tests/it/main.rs` (one module: `cargo test -p pult-engine --test it <module>::`), never directly
into `tests/` (each file there is a program of its own, and cargo runs them one after the other). Only
`clicks_sabotage.rs` stays apart: it switches the smoothing off for its whole process.

Under WSL run the tests with `GALLIUM_DRIVER=llvmpipe` (`.testing.lua` sets it off Windows): otherwise Mesa picks its
d3d12 driver for wgpu and `tests/design.rs` dies with SIGSEGV while tearing down in about half of the runs (README,
"Bauen und prüfen"). Do not put the `ignore` back for that.

The page: `pnpm --dir tools/page-check install --frozen-lockfile`, `cargo build -p pult-hub --example demo-hub --locked`,
`node tools/page-check.mjs tools/page-check/node_modules target/debug/examples/demo-hub.exe` (Chrome, axe light and
dark). `pnpm --dir tools/page-check lint:css` (job `page`): every CSS feature of `crates/pult-hub/ui` against the
target of `.mwgrc`, Biome's `useBaseline` (`biome.jsonc` at the root, exact devDependency in `tools/page-check`); a newer
feature stands behind `@supports`, the code inside it is not checked. Test sheets: `TESTS/sheets`, started through `.testing.lua` (testing.nvim).

Check cadence with `testing ci commit` (`.testing.lua`): the default profile `full` (quick, clippy, Rust tests) contains
**neither the page check nor the sheets**; the hosted CI runs both. Before a push that changes the page (`page/`,
`tools/page-check`) or the sheets (`TESTS/sheets`), also run `testing ci commit HEAD --base=@{upstream}
--profile=browser` (in a worktree without upstream `--base=origin/main`): `page-install`, `page-build`, `page-check`
and the sheets of the `browser` engine with `--strict` (step `sheets`, as the CI runs `sheets run --all --strict`). A
CLEAN of `full` alone is not enough.

## Web platform
- Browser Support: Baseline Newly available (`.mwgrc`; no `browserslist`, the page has no package.json and no build
  step). The hub listens on `127.0.0.1` only, so the page opens in the local desktop browser (`pult open`), an
  evergreen Chrome, Edge or Firefox; the page check runs in Chrome. Newer features only behind feature detection with
  a fallback; polyfills where browsers still in use need them (rather one too many), run only after the check: dynamic `import()`, or bundled in a `file://` page.
- Before writing or changing HTML, CSS or client-side JS, use the `modern-web-guidance` skill (`search` → `retrieve` →
  verify). Not for Rust, backend, CI or build config.
- For open-ended modernisation: `npx -y modern-web-guidance@latest legacy-scan crates/pult-hub/ui --json`, check each
  finding against `keepWhen`/`dropWhen`. The CI fails on a new finding (`pnpm --dir tools/page-check lint:legacy`, job
  `page`, pinned scanner); one that is right as it is goes into `tools/page-check/lint/legacy-scan.baseline.json` with
  its reason.
- Rules: the maintainer's ruleset for the web platform (private, so not named or cited here by id).
- `.claude/settings.json` turns the tool's telemetry off and allows only `npx -y modern-web-guidance@latest *`.
- Git: in a cloud session (`CLAUDE_CODE_REMOTE` is set) never push to `main`, only to your own `claude/…` branch; a local session lands it by rebase and the device key re-signs it (`GIT-09`). "Push to main" (`GIT-01`) applies locally only.
