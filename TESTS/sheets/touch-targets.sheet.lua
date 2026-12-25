-- The remote control on a touch screen, measured in the page of the real hub (demo mixer): Chromium with `touch = true`
-- answers `(pointer: coarse)`, and then every button and slider of the mixer is 44 x 44 px or more (each strip opened with its More first), and the names a translator must not touch carry
-- `translate="no"`. tools/page-check.mjs asks the first of these of a stubbed stream; this one asks it of the demo hub.
-- The page has no text field (no iOS zoom to measure). Only the thumb itself (a neighbour hit by mistake, a slider dragged without a slip) stays with a person:
-- handtest-phone.sheet.lua.
--   testing sheets step touch-targets --headed
return {
  id = "pult.touch-targets",
  feature = "pult.remote",
  title = "pult: buttons and sliders are 44 px on a touch screen, names not translated",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  engine = "browser",
  app = "demo-hub",
  touch = true,
  sizes = { { cols = 390, rows = 800 } },
  steps = {
    { open = "${link}", note = "the link out of the terminal" },
    {
      wait = "document.querySelectorAll('#buses .strip').length === 2",
      timeout = 10000,
      note = "paired: two buses",
    },
    { expect = "matchMedia('(pointer: coarse)').matches", note = "the page runs on a touch screen" },
    {
      expect = "[...document.querySelectorAll('.extra')].every((e) => getComputedStyle(e).display === 'none')",
      note = "a strip shows its fader and its mute only",
    },
    {
      expect = "[...document.querySelectorAll('.more')].map((e) => e.click()).length > 0"
        .. " && [...document.querySelectorAll('.strip')].every((e) => e.classList.contains('open'))",
      note = "every strip opened",
    },
    {
      measure = "Math.min(...[...document.querySelectorAll('#mixer button, #mixer input[type=range]')]"
        .. ".map((e) => { const r = e.getBoundingClientRect(); return Math.min(r.width, r.height); }))",
      name = "smallest button or slider side",
      unit = "px",
      min = 43.5,
    },
    {
      expect = "document.querySelectorAll('#mixer button, #mixer input[type=range]').length >= 10",
      note = "the measure above saw the whole mixer, not an empty page",
    },
    {
      expect = "document.querySelector('h1').translate === false && document.querySelector('.strip .name').translate === false",
      note = "the mark and the names of the strips are not translated",
    },
    { tap = "#buses .strip button", note = "a finger taps a bus button" },
    {
      expect = "document.querySelector('#buses .strip').isConnected",
      note = "the tap hits the button and the page lives",
    },
  },
  judge = { "the buttons read as buttons and sit clear of each other at 390 px" },
  manual = { "on a real phone the neighbour is not hit and a slider is dragged without a slip" },
}
