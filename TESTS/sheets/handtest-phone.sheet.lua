-- The remote control under a finger, on a real phone. A person does it; the sheet asks. That every button and slider is
-- 44 px on a touch screen is measured by touch-targets.sheet.lua (and tools/page-check.mjs); the stream of a hidden tab by hidden-tab.sheet.lua and
-- reconnect.sheet.lua. The page listens on 127.0.0.1 only, so the phone reaches it through adb; pult open without
-- --print would use the link up in the browser of the PC.
return {
  id = "pult.handtest-phone",
  feature = "pult.remote",
  title = "pult: the remote control under a finger, on a phone",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  engine = "manual",
  steps = {
    {
      ask = "Phone on adb and pult running: pult open --print gives a link (once, 60 s), its port goes into"
        .. " adb reverse tcp:PORT tcp:PORT, then adb shell am start -a android.intent.action.VIEW -d 'LINK':"
        .. " the desk is shown in Chrome on the phone?",
    },
    {
      ask = "The finger hits the intended button or slider and not its neighbour, and a slider is dragged without a slip (the 44 px are measured)?",
    },
  },
}
