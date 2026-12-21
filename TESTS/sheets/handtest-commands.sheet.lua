-- pult <command> from outside and the input line under the status line, against a running pult. A person does it;
-- the sheet asks. The same actions from the remote control are live-controls.sheet.lua.
return {
  id = "pult.handtest-commands",
  feature = "pult.commands",
  title = "pult: pult <command> from a second terminal steers the running pult",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  engine = "manual",
  steps = {
    { ask = "pult mute mikro in a second terminal mutes that input, and pult unmute mikro opens it again?" },
    { ask = "pult gain mikro -6 and pult scene abend from outside: the status line shows the change at once?" },
    { ask = "In the input line: gain 2 -6, mute 2, pan 2 -0.5, show and save each do what they say?" },
    { ask = "pult mute with a name that matches nothing lists the inputs there are?" },
    { ask = "pult mute without a running pult says that pult is not running?" },
  },
}
