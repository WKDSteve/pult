-- Scenes from the remote control against the demo hub: each one sets what the profile says, and the strips follow.
-- The demo's scenes: Abend pulls CABLE to -12 dB and opens the microphone, Laut sets CABLE to 0 dB and mutes it.
--   testing sheets step scenes --headed
-- That a scene change crossfades without a click is a question for the ear (handtest-listen.sheet.lua) and is
-- machine-checked offline in pult-engine/tests/clicks.rs.
return {
  id = "pult.scenes",
  feature = "pult.scenes",
  task = "testing.nvim/feature-blaetter-fuer-die-luecken-der-app-kataloge-pult-stre",
  title = "pult: a scene from the remote control sets gain and mute of the inputs as the profile says",
  engine = "browser",
  app = "demo-hub",
  sizes = { { cols = 1000, rows = 800 } },
  steps = {
    { open = "${link}", note = "the link out of the terminal" },
    {
      wait = "document.querySelectorAll('#scenes button').length === 2",
      timeout = 10000,
      note = "paired: the two scenes of the profile",
    },
    { click = { role = "button", name = "Abend" }, note = "the quiet scene" },
    {
      wait = "document.getElementById('notice').textContent.includes('scene Abend')",
      note = "the scene is confirmed",
    },
    {
      wait = "document.querySelector('[aria-label^=\"Gain of CABLE\"]').value === '-12'",
      note = "CABLE is down at -12 dB",
    },
    {
      expect = "document.querySelector('[aria-label^=\"Mute Analogue\"]').getAttribute('aria-pressed') === 'false'",
      note = "the microphone is open",
    },
    { shot = "abend" },
    { click = { role = "button", name = "Laut" }, note = "the loud scene" },
    {
      wait = "document.getElementById('notice').textContent.includes('scene Laut')",
      note = "the scene is confirmed",
    },
    {
      wait = "document.querySelector('[aria-label^=\"Gain of CABLE\"]').value === '0'",
      note = "CABLE is back at 0 dB",
    },
    {
      expect = "document.querySelector('[aria-label^=\"Mute Analogue\"]').getAttribute('aria-pressed') === 'true'",
      note = "the microphone is muted",
    },
    { shot = "laut" },
  },
}
