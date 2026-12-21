-- The remote control under a finger, on a real phone. A person does it; the sheet asks. That every button and slider is
-- 44 px on a touch screen is checked by tools/page-check.mjs; the stream of a hidden tab by hidden-tab.sheet.lua and
-- reconnect.sheet.lua.
return {
  id = "pult.handtest-phone",
  feature = "pult.remote",
  title = "pult: the remote control under a finger, on a phone",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  engine = "manual",
  steps = {
    {
      ask = "Phone on adb, adb reverse tcp:<port> tcp:<port> with the port of the link of pult open, the link opened in"
        .. " Chrome there: the desk is shown?",
    },
    { ask = "Every button and slider is hit safely with the finger, without touching its neighbour?" },
  },
}
