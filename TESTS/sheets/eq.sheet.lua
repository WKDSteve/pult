-- The equalizer of a bus, switched from the remote control against the demo hub. Its bands are set on the EQ tab of
-- the window (demo-window.sheet.lua); how they sound is asked in handtest-listen.sheet.lua.
--   testing sheets step eq --headed
return {
  id = "pult.eq",
  feature = "pult.eq",
  task = "testing.nvim/feature-blaetter-fuer-die-luecken-der-app-kataloge-pult-stre",
  title = "pult: the equalizer of a bus switches off and on from the remote control",
  engine = "browser",
  app = "demo-hub",
  sizes = { { cols = 1000, rows = 800 } },
  steps = {
    { open = "${link}", note = "the link out of the terminal" },
    {
      wait = "document.querySelectorAll('#buses .strip').length === 2",
      timeout = 10000,
      note = "paired: two buses",
    },
    {
      expect = "document.querySelector('[aria-label=\"EQ of A2\"]').getAttribute('aria-pressed') === 'true'",
      note = "the equalizer of A2 is on",
    },
    { click = { role = "button", name = "EQ of A2" }, note = "switch it off" },
    {
      wait = "document.querySelector('[aria-label=\"EQ of A2\"]').getAttribute('aria-pressed') === 'false'",
      note = "the state says it is off",
    },
    {
      expect = "document.querySelector('[aria-label=\"EQ of A1\"]').getAttribute('aria-pressed') === 'true'",
      note = "the other bus keeps its equalizer",
    },
    { shot = "eq-off" },
    { click = { role = "button", name = "EQ of A2" }, note = "and on again" },
    {
      wait = "document.querySelector('[aria-label=\"EQ of A2\"]').getAttribute('aria-pressed') === 'true'",
    },
  },
}
