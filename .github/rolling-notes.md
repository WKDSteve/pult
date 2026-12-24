The rolling build of the newest green commit of `main`, for looking at the state of the work. Not a release, unsigned, replaced after every green CI run.
For private machines only: not for a managed work machine.

The file is `pult-windows-x86_64.zip` (a zip whose program installs itself, not a setup.exe). Download it and `SHA256SUMS` from this page in the browser, and check it in a PowerShell in the download folder:
`$f = 'pult-windows-x86_64.zip'; if ((Get-Content .\SHA256SUMS) -match "^$((Get-FileHash .\$f).Hash)\s+\*?$f$") { 'checksum ok' } else { 'checksum WRONG: delete the file' }`
Unpack it in Explorer into a new, empty folder, open a normal (not elevated) PowerShell in it and run `.\pult.exe install`.
The version shown in *Settings > Apps* is `<version>+<short commit>`. Details: the `README.md` inside the zip.
