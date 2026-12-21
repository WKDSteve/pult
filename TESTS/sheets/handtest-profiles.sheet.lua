-- A profile file on disk: saved, edited and loaded on a real route. A person does it; the sheet asks. How the remote
-- control shows a profile is profiles.sheet.lua.
return {
  id = "pult.handtest-profiles",
  feature = "pult.profiles",
  title = "pult: a profile is saved, edited and loaded again",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  engine = "manual",
  steps = {
    { ask = "pult run --profile <file> starts its buses and inputs with the gain, mute, pan and matrix it says?" },
    { ask = "Changes made while running, then saved: they are in the file, and a new start brings them back?" },
    { ask = "A profile with a mistake (a bus that is not there) is refused with the place named, and nothing starts?" },
  },
}
