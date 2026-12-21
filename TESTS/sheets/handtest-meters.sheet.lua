-- Meters on a real route: real levels, a real clip, a real glitch. A person does it; the sheet asks. The meters of the
-- remote control against the demo desk are meters.sheet.lua.
return {
  id = "pult.handtest-meters",
  feature = "pult.meters",
  title = "pult: levels, clipping and device glitches of a real route",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  engine = "manual",
  steps = {
    { ask = "Music on a real route: the levels in the status line and in the window follow the music?" },
    { ask = "An input driven into clipping (gain far up): clipped counts up, and the meter shows red?" },
    { ask = "meter pre and meter post (or the switch in the window): pre ignores the fader, post follows it?" },
    { ask = "Another program grabs the device for a moment: glitches or dropouts count it, and pult plays on?" },
  },
}
