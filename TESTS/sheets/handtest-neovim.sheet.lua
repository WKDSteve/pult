-- :My pult in Neovim lives in my.nvim, not in this repository: a person does it against a running pult; the sheet
-- asks.
return {
  id = "pult.handtest-neovim",
  feature = "pult.neovim",
  title = "pult: :My pult in Neovim controls the running pult",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  engine = "manual",
  steps = {
    { ask = ":My pult scene abend switches the scene of the running pult?" },
    { ask = ":My pult <Tab> completes commands, then scenes and input names?" },
    { ask = ":My pult without a running pult says so in a message, without an error trace?" },
  },
}
