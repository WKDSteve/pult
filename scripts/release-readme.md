# pult: install from this zip

This is the Windows release of pult, the personal virtual audio mixer. It is a zip whose
program installs itself, not a setup.exe. It is not signed (see "SmartScreen" below), and it is meant for private
machines, not for a managed workstation.

## What you need

- Windows 10 or 11 (64 bit).
- For the sound of all programs at once, a virtual cable such as VB-CABLE, which you install yourself:
  it does not belong to pult and is not in this zip. A single program can be a source without one.

## Check the download

In a PowerShell in the folder you downloaded the zip and `SHA256SUMS` to; `$f` is the name of the zip:

```powershell
$f = 'pult-windows-x86_64.zip'; if ((Get-Content .\SHA256SUMS) -match "^$((Get-FileHash .\$f).Hash)\s+\*?$f$") { 'checksum ok' } else { 'checksum WRONG: delete the file' }
```

## Install

Unpack the zip in Explorer into a **new, empty folder** (the installer stops when it finds files in it
that a release does not have). Then, in a normal (not elevated) PowerShell in that folder:

```powershell
.\pult.exe install
```

It installs for the current user, without administrator rights:

| What | Where |
|---|---|
| `pult.exe` (command line), `pult-app.exe` (window) | `%LOCALAPPDATA%\pult\bin` |
| `example-profile.toml`, `LICENSE`, `README.md`, `VERSION` | the same folder |
| The command `pult` for new terminals (`--no-path`: without the entry on your `PATH`) | `%LOCALAPPDATA%\appkit-family\bin` |
| Start menu entry *pult* (`--desktop-shortcut`: one on the desktop too), entry in *Settings > Apps* | your Start menu, your registry |

Your profiles and `%APPDATA%\pult` (settings, logs) are never touched. Installing again replaces the
files; a pult that runs goes on with the old program until you close it, so the sound does not stop.
It refuses a folder (`--install-dir`) that holds files of somebody else's and no pult install.

## First start

pult plays what a profile says. Copy `%LOCALAPPDATA%\pult\bin\example-profile.toml` to a place of your
own, name your devices in it (`pult devices` lists them), and open it once:

```powershell
& "$env:LOCALAPPDATA\pult\bin\pult-app.exe" "$HOME\pult\studio.toml"
```

The window remembers it and opens it the next time, from the Start menu too. Do not edit the copy in
the install folder: the next install replaces it. Without a profile the window offers a demo desk.

Closing the window leaves pult in the tray and the sound running; *Quit pult* in the tray menu ends
it. *Start with Windows* in the same menu is off until you turn it on. *Options* in the window has it
too, and there you choose whether pult then starts in the background (in the tray) or with its window
open.

## SmartScreen

Nothing here is code-signed. A zip you downloaded in a browser carries a Mark-of-the-Web, and so do the
files you unpack from it with Explorer and the installed programs. Windows can therefore stop the first
start of pult ("Windows protected your PC": *More info*, then *Run anyway*). Leave the mark where it is: it
is what Windows checks. The checksum tells you the zip is the release's; it is no signature.

## Uninstall

*Settings > Apps > pult*: the window program removes its own install (`pult-app.exe --uninstall`). It
asks first, in a window; no PowerShell and no console window opens. From a terminal it is the same
command:

```powershell
& "$env:LOCALAPPDATA\pult\bin\pult-app.exe" --uninstall
```

Close pult first (*Quit pult* in the tray menu). Your profiles and `%APPDATA%\pult` stay; delete that
folder by hand if you want the settings gone too.

Windows does not let a running program delete its own file, so *Settings > Apps* moves `pult-app.exe`
into your folder for temporary files (`%TEMP%\pult-app-removed-<number>.exe`) and leaves it there.
Nothing starts it; delete it when you like, or let the cleanup of Windows take it.
