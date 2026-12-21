-- A real MIDI controller: learning, faders, keys and lights. A person does it; the sheet asks. The same in the real
-- window is part of handtest-listen.sheet.lua; this one is the terminal.
return {
  id = "pult.handtest-midi",
  feature = "pult.midi",
  title = "pult: a MIDI controller learns its faders and keys and lights them",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  engine = "manual",
  steps = {
    { ask = "pult midi devices lists the controller, also without a running pult?" },
    { ask = "pult learn input/1/gain, then a fader moved within 30 s: that fader now moves the gain of input 1?" },
    { ask = "pult learn bus/A1/mute on a key: the key mutes A1, and its light follows a mute made elsewhere?" },
    { ask = "pult learn scene/abend on a key starts that scene; pult unlearn takes the binding away again?" },
    { ask = "On quit, the lights of the controller go off?" },
  },
}
