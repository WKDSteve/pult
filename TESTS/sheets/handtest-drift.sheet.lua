-- Clock drift between two real devices: only real clocks drift. A person does it; the sheet asks.
-- The resampler itself is machine-checked in pult-core's tests; what is left is two devices and a long run.
return {
  id = "pult.handtest-drift",
  feature = "pult.drift",
  title = "pult: drift between two real devices and mixed sample rates, without a click",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  engine = "manual",
  steps = {
    { ask = "An input of one device to an output of another: after two minutes drift settles within some 10 ppm?" },
    { ask = "After half an hour of music on that route: no click, no growing delay, resync stays 0 or near it?" },
    { ask = "An input at 44.1 kHz to an output at 48 kHz plays at the right pitch, without a click?" },
  },
}
