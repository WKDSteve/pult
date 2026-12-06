-- Meters and the health line on the remote control against the demo hub: the levels move while the desk runs, and
-- the line says how long it runs, the dropouts per hour and the glitches. The demo's sources swell and beat, so a
-- level read twice a moment apart differs.
--   testing sheets step meters --headed
-- Levels of a real device, a clip and a glitch of a real device are asked in handtest-meters.sheet.lua.
return {
  id = "pult.meters",
  feature = "pult.meters",
  task = "testing.nvim/feature-blaetter-fuer-die-luecken-der-app-kataloge-pult-stre",
  title = "pult: the meters move and the health line counts, on the remote control",
  engine = "browser",
  app = "demo-hub",
  sizes = { { cols = 1000, rows = 800 } },
  steps = {
    { open = "${link}", note = "the link out of the terminal" },
    {
      wait = "document.querySelectorAll('#inputs .strip meter').length === 3",
      timeout = 10000,
      note = "paired: a meter per input",
    },
    {
      wait = "/Running for .*dropouts per hour, \\d+ glitches/.test(document.getElementById('health').textContent)",
      note = "the health line",
    },
    {
      expect = "document.querySelectorAll('#inputs [aria-label^=\"Level of\"]').length === 3"
        .. " && document.querySelectorAll('#buses [aria-label^=\"Level of\"]').length === 2",
      note = "every strip has a meter named for a screen reader",
    },
    {
      wait = "(() => { const m = document.querySelector('[aria-label^=\"Level of CABLE\"]');"
        .. " const now = m.value; window.__seen = window.__seen ?? new Set(); window.__seen.add(now);"
        .. " return window.__seen.size >= 3 })()",
      timeout = 5000,
      note = "the level of CABLE takes three different values: it moves",
    },
    {
      expect = "document.querySelector('[aria-label^=\"Level of CABLE\"]').value > -60",
      note = "and is above the floor of the meter",
    },
    { shot = "meters" },
  },
}
