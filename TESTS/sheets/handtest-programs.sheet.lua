-- The sound of one program as an input: needs a real program that plays. A person does it; the sheet asks.
return {
  id = "pult.handtest-programs",
  feature = "pult.programs",
  title = "pult: one program as an input, picked up again when it restarts",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  engine = "manual",
  steps = {
    { ask = "pult run --from app:Spotify --to <your speakers>: you hear Spotify through pult, and no other program?" },
    { ask = "Spotify closed and started again while pult runs: its sound comes back without restarting pult?" },
    { ask = '--from "app:*spotify*" (a pattern) finds the same program?' },
    { ask = "point at APP under the name of the input and follow the hint (Windows volume mixer, another output device): you hear the program once, only through pult, and its meter still moves?" },
  },
}
