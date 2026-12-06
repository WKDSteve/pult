-- The tile of pult in an installed hub-desktop: an installation is never done from a sheet. A person does it; the
-- sheet asks.
return {
  id = "pult.handtest-hub-tile",
  feature = "pult.hub-tile",
  title = "pult: the tile in hub-desktop shows pult and opens it",
  task = "pult/abnahme-hand-blaetter-der-feature-luecken-geraete-ton",
  engine = "manual",
  steps = {
    { ask = "In the running hub-desktop, pult is a tile with its icon and name?" },
    { ask = "A click on the tile starts the window with the last profile, or brings the running one to the front?" },
    { ask = "While pult runs, the tile says so, and Stop in its menu ends it?" },
  },
}
