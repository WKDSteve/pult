-- The device list on this machine: what only the real audio devices can say. A person does it; the sheet asks.
return {
  id = "pult.handtest-devices",
  feature = "pult.devices",
  title = "pult: pult devices lists the inputs and outputs of this machine",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  engine = "manual",
  steps = {
    { ask = "pult devices lists every input and output the Windows sound settings show, each under its heading?" },
    { ask = "A device plugged in now is in the next pult devices, and one pulled out is gone?" },
    { ask = "pult run --to with a part of a name two devices share names both instead of picking one?" },
  },
}
