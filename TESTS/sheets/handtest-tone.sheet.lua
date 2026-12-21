-- The test tone on a real output: what only an ear can say. A person does it; the sheet asks.
return {
  id = "pult.handtest-tone",
  feature = "pult.tone",
  title = "pult: pult tone plays a test tone on a device",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  engine = "manual",
  steps = {
    { ask = "pult tone --to <your speakers> plays a clean, steady tone you hear, and it ends by itself?" },
    { ask = "On an output that is not plugged in, pult tone says so instead of hanging?" },
  },
}
