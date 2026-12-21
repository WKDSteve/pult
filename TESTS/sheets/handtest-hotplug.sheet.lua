-- A device unplugged while pult runs: needs a real USB device. A person does it; the sheet asks.
return {
  id = "pult.handtest-hotplug",
  feature = "pult.hotplug",
  title = "pult: a device unplugged while running, the rest plays on, and it comes back",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  engine = "manual",
  steps = {
    { ask = "A USB input pulled out while pult plays: the other inputs and buses play on, and its strip says (gone)?" },
    { ask = "Plugged in again: it plays again by itself within a few seconds, without restarting pult?" },
    { ask = "The same with the output of a bus: the other buses play on, and it comes back?" },
  },
}
