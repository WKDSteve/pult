-- Dropouts and glitches of a real route, read through pult's control interface, and a fader moved in the
-- window that the interface then reports: what the window does not show is checked where pult says it.
--   testing sheets run --sheet control-route
-- It needs the devices of TESTS/sheets/control-route.toml (the silent output "Voicemeeter In 5" and the virtual
-- cable), so it runs on a machine that has them and has no feature. The demo window has no control interface: a
-- `control` step there is a skip. A level is no step here: nothing plays into the cable, and pult says the level of
-- silence as null (`inputs.1.peak_db is null`), not as a number.
return {
  id = "pult.control-route",
  title = "pult: dropouts, glitches and a fader of a real route through the control interface",
  task = "testing.nvim/testblatt-schrittart-ueber-die-steuerschnittstelle-der-app",
  engine = "desktop",
  app = "route-window",
  sizes = { { cols = 1300, rows = 800 } },
  steps = {
    { wait = "A1 gain dB", timeout = 15000, note = "the route plays: its bus is in the window" },
    {
      control = "/api/pult/state",
      at = "glitches",
      max = 0,
      timeout = 15000,
      note = "the interface answers: no glitch",
    },
    { control = "/api/pult/state", at = "dropouts_per_hour", max = 0, note = "no dropouts" },
    { set = "A1 gain dB", value = -12, note = "the bus fader in the window" },
    {
      control = "/api/pult/state",
      at = "buses.1.gain_db",
      min = -12.5,
      max = -11.5,
      timeout = 5000,
      note = "the interface reports the fader the window moved",
    },
    { shot = "route" },
  },
}
