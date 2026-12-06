-- The profile as the remote control shows it against the demo hub: its file, the buses it defines and where each
-- input is routed (the matrix), each with its own gain and mute. Saving and loading a profile file is asked in
-- handtest-profiles.sheet.lua; the matrix of the window is in demo-window.sheet.lua.
--   testing sheets step profiles --headed
return {
  id = "pult.profiles",
  feature = "pult.profiles",
  task = "testing.nvim/feature-blaetter-fuer-die-luecken-der-app-kataloge-pult-stre",
  title = "pult: the remote control shows the profile, its buses and the routing of every input",
  engine = "browser",
  app = "demo-hub",
  sizes = { { cols = 1000, rows = 800 } },
  steps = {
    { open = "${link}", note = "the link out of the terminal" },
    {
      wait = "document.querySelectorAll('#inputs .strip').length === 3",
      timeout = 10000,
      note = "paired: three inputs",
    },
    {
      expect = "document.getElementById('route').textContent === 'Profile: pult.toml'",
      note = "the profile file of the route",
    },
    {
      expect = "[...document.querySelectorAll('#buses .strip .name')].map((n) => n.textContent).join() === 'A1,A2'",
      note = "its two buses",
    },
    {
      expect = "[...document.querySelectorAll('#inputs .strip .detail')].map((n) => n.textContent)"
        .. ".some((t) => t.endsWith('to A1, A2'))",
      note = "the microphone goes to both buses",
    },
    {
      expect = "[...document.querySelectorAll('#inputs .strip .detail')].map((n) => n.textContent)"
        .. ".filter((t) => /to A\\d$/.test(t)).length === 2",
      note = "the other two to one bus each",
    },
    {
      expect = "document.querySelector('[aria-label^=\"Mute Analogue\"]').getAttribute('aria-pressed') === 'true'",
      note = "the microphone starts muted, as the profile says",
    },
    {
      expect = "document.querySelector('[aria-label^=\"Gain of Analogue\"]').value === '-6'",
      note = "and at -6 dB",
    },
    { shot = "profile" },
  },
}
