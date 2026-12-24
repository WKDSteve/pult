pult {tag} for Windows. Unsigned, for private machines only: not for a managed work machine.

**This is a zip whose program installs itself, not a setup.exe.**

1. Download `pult-<version>-x86_64-pc-windows-msvc.zip` and `SHA256SUMS` from this page in the browser. In a PowerShell in the download folder check the file (`$f` is its name):
   `$f = 'pult-<version>-x86_64-pc-windows-msvc.zip'; if ((Get-Content .\SHA256SUMS) -match "^$((Get-FileHash .\$f).Hash)\s+\*?$f$") { 'checksum ok' } else { 'checksum WRONG: delete the file' }`
2. Unpack it in Explorer into a new, empty folder, open a normal (not elevated) PowerShell in it and run `.\pult.exe install`.
3. Open *pult* from the Start menu. It plays what a profile says: `example-profile.toml` in `%LOCALAPPDATA%\pult\bin` is the start for your own copy.

SmartScreen may stop the first start of an unsigned program ("More info", then "Run anyway").
Update: run `.\pult.exe install` of the new zip (a pult that runs goes on with the old program until you close it). Uninstall: *Settings > Apps > pult*.
Details: the `README.md` inside the zip.
