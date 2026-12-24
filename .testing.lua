-- .testing.lua -- what the test sheets of this repository run against (testing.nvim, docs/SHEETS.md there). The sheets
-- in TESTS/sheets only name an app; how it starts is here, under testing.nvim's trust gate. pult has no Lua spec.
--
-- `ci`: the pipeline of `testing ci` / `testing ci commit` (testing.nvim docs/CI.md, "Native apps") as process steps,
-- so a commit is checked in a worktree of its own and never in the checkout other sessions work in. pult has no Lua
-- spec, so `--quick` has no spec selection to make: `quick` is the cheap part that reaches every diff (format and the
-- repository's own checks), `full` adds clippy and the Rust tests, as the jobs hygiene and rust of the CI. `browser` is
-- the page check of the job page (Chrome, axe): not in `full`, it needs the Chrome of the machine; run it by name
-- (`--profile=browser`). A worktree has no `target/` and no `node_modules`: start the run with CARGO_TARGET_DIR set to
-- the target of the main checkout (cargo locks it), pnpm links from its store. cargo and node live on Windows, not in
-- WSL2: start a quick run with `--no-wsl`.

-- On Windows pnpm is a shell script libuv cannot spawn, so the step starts the pnpm.cmd shim; elsewhere it is `pnpm`.
local windows = package.config:sub(1, 1) == "\\"
local pnpm = windows and "pnpm.cmd" or "pnpm"
local exe = windows and ".exe" or ""
-- the target the run builds into (CARGO_TARGET_DIR, else target/): a worktree of `ci commit` builds into the one of
-- the main checkout, so the programs of the sheets are there, not under the tree
local target = os.getenv("CARGO_TARGET_DIR") or "target"

return {
  ci = {
    default = "full",
    profiles = {
      quick = { "fmt", "tools-test", "control-chars", "color-literals", "process-starts" },
      full = { "quick", "clippy", "test" },
      browser = { "page-install", "lint-css", "lint-legacy", "page-build", "page-check", "sheets" },
    },
    steps = {
      -- the test sheets of the browser engine, as the job page runs them: desktop sheets (a window) stay out
      sheets = { preset = "sheets", args = { "--all", "--engine", "browser", "--strict" } },
      fmt = { run = { "cargo", "fmt", "--all", "--check" } },
      ["tools-test"] = { run = { "python", "-m", "unittest", "discover", "tools" }, timeout = "5m" },
      ["control-chars"] = { run = { "python", "tools/check-control-chars.py" }, timeout = "2m" },
      ["color-literals"] = {
        run = {
          "python",
          "tools/check-color-literals.py",
          "--root",
          "crates/pult-hub/ui",
          "--tokens",
          "crates/pult-hub/ui/palette.css",
        },
        timeout = "2m",
      },
      ["process-starts"] = { run = { "python", "tools/check-process-starts.py" }, timeout = "2m" },
      clippy = {
        run = { "cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings" },
        timeout = "40m",
      },
      -- Off Windows the snapshots of tests/design.rs render through Mesa's software renderer: under WSL Mesa picks its
      -- d3d12 driver for wgpu's GL backend, and the test process dies with SIGSEGV in about half of the runs while it
      -- tears down (README, "Bauen und prüfen"). llvmpipe held 30 runs out of 30.
      test = {
        run = { "cargo", "test", "--workspace", "--locked" },
        env = (not windows) and { GALLIUM_DRIVER = "llvmpipe" } or nil,
        timeout = "40m",
      },
      ["page-install"] = {
        run = { pnpm, "--dir", "tools/page-check", "install", "--frozen-lockfile", "--prefer-offline" },
        timeout = "10m",
      },
      -- every CSS feature of the page against the target of .mwgrc (Biome useBaseline)
      ["lint-css"] = { run = { pnpm, "--dir", "tools/page-check", "lint:css" }, timeout = "5m" },
      -- no new legacy web pattern in the page (modern-web-guidance, tools/page-check/lint)
      ["lint-legacy"] = { run = { pnpm, "--dir", "tools/page-check", "lint:legacy" }, timeout = "5m" },
      ["page-build"] = {
        run = { "cargo", "build", "-p", "pult-hub", "--example", "demo-hub", "--locked" },
        timeout = "30m",
      },
      -- the demo hub from the target the run builds into (CARGO_TARGET_DIR, else target/)
      ["page-check"] = {
        run = {
          "node",
          "tools/page-check.mjs",
          "tools/page-check/node_modules",
          target .. "/debug/examples/demo-hub" .. exe,
        },
        timeout = "10m",
      },
    },
  },
  sheets = {
    -- the Chrome of the machine, like tools/page-check.mjs; playwright-core comes at a fixed version from that folder
    browser = { playwright_dir = "tools/page-check", channel = "chrome" },
    apps = {
      -- The hub with a demo mixer: no audio device, nothing of the user's settings (a folder of the run).
      ["demo-hub"] = {
        build = { "cargo", "build", "-p", "pult-hub", "--example", "demo-hub", "--locked" },
        run = { target .. "/debug/examples/demo-hub" .. exe },
        env = { PULT_PORT = "0", PULT_CONFIG_DIR = "${temp}" },
        ready = { stdout = "^http", as = "link" },
        -- its hub.json and control.secret: a `control` step reads what the hub holds, past the page
        control = "${temp}",
      },
      -- The window with the demo desk: no audio device, its settings in a folder of the run. One instance per session,
      -- so with a pult already running this start hands over and ends.
      ["demo-window"] = {
        build = { "cargo", "build", "-p", "pult-app", "--locked" },
        run = { target .. "/debug/pult-app" .. exe, "--demo" },
        -- `testing check-start`: the same program asked without a window (appkit-check-start/1: settings, the profile
        -- opened last), with this env, so its settings are the run's. No render is proven; the sheet is the real start.
        check_start = { exe = target .. "/debug/pult-app" .. exe, args = { "--check-start" } },
        env = { APPDATA = "${temp}" },
        window = "pult",
        ended_early = "a pult is running already on this desktop: close it to run this sheet",
      },
      -- The window over a real route (TESTS/sheets/control-route.toml: the silent output "Voicemeeter In 5"), its
      -- settings and its hub in a folder of the run. Unlike the demo it has the control interface: `control` is the
      -- folder of its hub.json and control.secret, which the `control` steps of a sheet read (testing.nvim).
      ["route-window"] = {
        build = { "cargo", "build", "-p", "pult-app", "--locked" },
        run = { target .. "/debug/pult-app" .. exe, "TESTS/sheets/control-route.toml" },
        env = { APPDATA = "${temp}", PULT_CONFIG_DIR = "${temp}" },
        window = "pult",
        control = "${temp}",
        ended_early = "a pult is running already on this desktop: close it to run this sheet",
      },
    },
  },
}
