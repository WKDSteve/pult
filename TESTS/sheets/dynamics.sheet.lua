-- Gate and compressor of an input and the limiter of a bus, each one control, from the remote control against the
-- demo hub: the desk takes each change and the state brings it back.
--   testing sheets step dynamics --headed
-- How they sound (no word cut off, no pumping, no clip) is asked in handtest-listen.sheet.lua.
return {
  id = "pult.dynamics",
  feature = "pult.dynamics",
  task = "testing.nvim/feature-blaetter-fuer-die-luecken-der-app-kataloge-pult-stre",
  title = "pult: gate, compressor and limiter each change with one control, from the remote control",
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
    { focus = '[aria-label^="Gate of CABLE"]', note = "the gate of CABLE by keyboard" },
    { press = "ArrowRight" },
    { press = "ArrowRight", note = "two steps up, to 1" },
    { blur = true, note = "let go of it" },
    {
      wait = "document.querySelector('[aria-label^=\"Gate of CABLE\"]').value === '1'",
      timeout = 5000,
      note = "the desk keeps the gate at 1",
    },
    { focus = '[aria-label^="Compressor of CABLE"]', note = "its compressor" },
    { press = "ArrowRight", note = "one step up, to 0.5" },
    { blur = true },
    {
      wait = "document.querySelector('[aria-label^=\"Compressor of CABLE\"]').value === '0.5'",
      timeout = 5000,
      note = "the desk keeps the compressor at 0.5",
    },
    { shot = "knobs" },
    {
      expect = "document.querySelector('[aria-label=\"LIM of A1\"]').getAttribute('aria-pressed') === 'true'",
      note = "the limiter of A1 is on",
    },
    { click = { role = "button", name = "LIM of A1" }, note = "switch it off" },
    {
      wait = "document.querySelector('[aria-label=\"LIM of A1\"]').getAttribute('aria-pressed') === 'false'",
      note = "it is off",
    },
    { click = { role = "button", name = "LIM of A1" }, note = "and on again" },
    {
      wait = "document.querySelector('[aria-label=\"LIM of A1\"]').getAttribute('aria-pressed') === 'true'",
    },
  },
}
