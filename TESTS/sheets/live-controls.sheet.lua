-- Controls while running, from the remote control against the demo hub: a gain moved with the keys, a mute on and
-- off, each confirmed by the state that comes back from the desk.
--   testing sheets step live-controls --headed
-- The input line of the terminal (`gain 2 -6`, `save`) is the same set of actions; it is asked in
-- handtest-commands.sheet.lua, this sheet drives them through the page.
return {
  id = "pult.live-controls",
  feature = "pult.live-controls",
  task = "testing.nvim/feature-blaetter-fuer-die-luecken-der-app-kataloge-pult-stre",
  title = "pult: gain and mute of an input change while it runs, from the remote control",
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
      expect = "document.querySelector('[aria-label^=\"Gain of CABLE\"]').value === '0'",
      note = "CABLE starts at 0 dB",
    },
    { focus = '[aria-label^="Gain of CABLE"]', note = "the fader of CABLE by keyboard" },
    { press = "ArrowRight" },
    { press = "ArrowRight", note = "two steps of 0.5 dB up" },
    { blur = true, note = "let go of it" },
    {
      wait = "document.getElementById('notice').textContent.includes('[1] gain 1.0 dB')",
      timeout = 5000,
      note = "the desk confirms the new gain",
    },
    {
      wait = "document.querySelector('[aria-label^=\"Gain of CABLE\"]').value === '1'",
      timeout = 5000,
      note = "and the fader follows the state that comes back after the answer",
    },
    { click = 'role=button[name="Mute CABLE Output (VB-Audio Virtual Cable)"]', note = "mute CABLE" },
    {
      wait = "document.querySelector('[aria-label^=\"Mute CABLE\"]').getAttribute('aria-pressed') === 'true'",
      note = "the mute comes back through the state",
    },
    { shot = "muted" },
    { click = 'role=button[name="Mute CABLE Output (VB-Audio Virtual Cable)"]', note = "and off again" },
    {
      wait = "document.querySelector('[aria-label^=\"Mute CABLE\"]').getAttribute('aria-pressed') === 'false'",
    },
  },
}
