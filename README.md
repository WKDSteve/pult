![pult](assets/icons/pult/png/pult-128.png)

# pult

[![wkd](https://img.shields.io/badge/wkd-family-c6ff3d)](https://wkdsteve.github.io/wkd/apps/pult/)

Ein virtueller Audio-Mixer für Windows, in Rust: mischt den Ton von Programmen, Mikrofonen und Interface-Eingängen und verteilt ihn auf Hardware- und virtuelle Ausgänge. Der Name kommt vom *Mischpult*. Schwester-App von [takt](https://github.com/WKDSteve/takt); beide laufen eigenständig, takt soll sich später mit pult verbinden können.

> **Status (2026-11-06): Alpha. Stufen 1, 2 und 5a bis 5e fertig, Stufe 3 (natives Fenster) bis auf den Handtest, Stufe 4 (DSP) im Bau.** Ein Fenster und ein Kommandozeilen-Programm, das Eingangsgeräte mischt und auf einen oder mehrere Ausgänge (Busse) spielt, zum Beispiel alle Programme über ein virtuelles Kabel auf das Scarlett 2i2 und weiter zum Verstärker; am echten Aufbau 2 Stunden ohne Aussetzer gelaufen. Welcher Eingang auf welchen Bus geht, mit Gain, Mute und Pan, steht in einem Profil (TOML); während des Laufs lassen sich die Regler per Befehl ändern und als Profil speichern. Pegel, Aussetzer und die Korrektur der Takt-Drift erscheinen live in der Konsole; jeder Eingang läuft durch einen adaptiven Resampler, der dem Takt des Ausgangs folgt. Ein abgestecktes Gerät beendet den Lauf nicht: der Rest spielt weiter, das Gerät wird wieder aufgenommen, sobald es zurück ist. Auch der Ton eines einzelnen Programms kann ein Eingang sein (Prozess-Loopback). Geräte dürfen verschiedene Abtastraten haben. Einrichtung und Bedienung: [docs/USAGE.md](docs/USAGE.md).

**English.** pult is a virtual audio mixer for Windows. It takes the sound of programs, microphones and interface inputs, mixes it and sends it to speakers, headphones or a virtual cable, with EQ, compressor and a loudness meter on the way. Which input goes to which output is set in a TOML profile; while it plays, the faders move in the window or from a command line. Written in Rust; the documentation is in German.

## Was geht schon

| Funktion | Stand |
|---|---|
| Geräte auflisten (`pult devices`) | fertig |
| Eingänge mischen und auf einen Ausgang spielen (`pult run --from … --to …`), Gain je Eingang | fertig |
| Mehrere Busse (Ausgänge) mit Routing-Matrix, Gain/Mute/Pan je Eingang, Gain/Mute je Bus, als Profil-Datei (`pult run --profile`) | fertig |
| EQ und Limiter je Eingang, EQ wahlweise vor oder hinter Gate und Kompressor (`eq 2 3 gain -4`, `eq 2 pre`, `limit 2 on`; im Tab EQ unter den Bussen) | fertig |
| Kanalzug je Eingang: Polarität, Hoch-/Tiefpass, Verzögerung, Stereobreite (`hpf 2 80`, `polarity 2 on`, HPF/LPF/Ø im Fenster) | fertig |
| Ducking: ein Eingang wird leiser, solange ein anderer klingt (`duck 1 by 2`, `duck_by = 2` im Profil) | fertig; im Fenster in der Ansicht EQ unter jedem Eingang |
| Sidechain je Eingang: Gate und Kompressor hören auf einen anderen Eingang oder durch Hoch-/Tiefpass auf den eigenen (`sidechain 1 by 2`, `sidechain 1 hpf 4000`; Zeile SIDECHAIN in der Ansicht EQ) | fertig |
| Dynamischer EQ: ein Band eines Bus- oder Eingangs-EQ greift erst ab einer Schwelle, je nach Pegel in seinem eigenen Bereich (`eq A1 2 threshold -30`, `threshold_db = -30` unter `[[bus.eq]]` oder `[[input.eq]]`, von außen und per MIDI; im Fenster die Zeile DYNAMIC unter jeder Kurve, die Kurve zeigt, was die Bänder gerade tun) | fertig; Ratio und Zeiten sind fest |
| De-Esser je Eingang: nur das Band der Zischlaute geht zurück, solange es über der Schwelle liegt (`deess 1 -30`, `deess 1 freq 7000`, `deess_db = -30` im Profil; Zeile DE-ESS in der Ansicht EQ) | fertig |
| Bus-Kompressor auf der Summe mit Parallel-Mix und Sidechain-Hochpass (`comp A1 3`, `comp A1 mix 50`, Spalte COMPRESSOR in der EQ-Ansicht) | fertig |
| Multiband-Kompressor je Bus: drei Bänder mit Linkwitz-Riley-Weichen, je Band ein Regler (`mb A1 low 4`, Spalte MULTIBAND in der EQ-Ansicht) | fertig |
| Mono und Seiten je Bus: Summe auf beide Seiten, eine Seite auf beide oder getauscht (`mix A1 mono`, **MONO** im Buszug, alle fünf in der EQ-Ansicht) | fertig |
| Aufnahme je Bus: was ein Bus spielt als WAV mit 24 Bit, von Hand gestartet (`rec A1 on`, **REC** im Buszug), oder jeder Eingang in eine eigene Datei (`rec A1 tracks`) | fertig |
| Loudness je Bus nach EBU R128 (LUFS momentary/short-term/integrated, LRA, True Peak), unter dem Bus-Fader und im Zustand | fertig |
| Mix-Minus (N-1): ein Bus für einen Anrufer hört alles außer dessen Stimme (`minus = 2` am Bus) | fertig |
| PFL/AFL: Solo hört auf dem Monitor-Bus wahlweise vor dem Fader, unabhängig von Fader, Mute und Routing (`pfl on`, **SOLO** in der Kopfzeile) | fertig |
| Dim je Bus und Talkback: ein Talkback-Mikrofon ist still, bis `talk on` es öffnet und die Monitor-Busse dimmt (`dim A1 on`, `talkback 3 on`, **DIM** und **TB** im Fenster) | fertig |
| Monitor-Bus: Solo wirkt nur auf dem Abhör-Bus, ein Gesprächs-Bus hört weiter alles (`monitor = true`, `monitor B1 on`, **MON** im Fenster) | fertig |
| Sends: eigener Pegel je Kreuzung aus Eingang und Bus, vor oder nach dem Fader (`send 2 B1 -6`, `send 2 B1 pre`, Profil, Szenen, Fernsteuerung, MIDI, Matrix im Fenster) | fertig |
| Regler während des Laufs: `gain A1 -6`, `mute 2`, `pan`, `show`, `save profil.toml` in einer Eingabezeile unter der Statuszeile | fertig |
| Testton auf ein Gerät (`pult tone`) | fertig |
| Messen: ein Gerät oder das, was ein Ausgang spielt, als WAV aufnehmen (`pult record`), und Knackser in der Aufnahme eines Testtons suchen (`pult clicks`) | fertig |
| Messen: wie lange ein Weg braucht, von einem Ausgang bis zu einem Eingang (`pult roundtrip`) | fertig |
| Grundlage der Oberfläche (`pult_core::view`): Solo, Meter vor/nach dem Fader, Matrix während des Laufs umschalten | fertig, auch im Fenster |
| Ausgleich der Takt-Drift zwischen Geräten: adaptiver Resampler (rubato, Sinc) je Eingang und Bus, PI-Regler auf dem geglätteten Füllstand, Korrektur in ppm live | fertig (Stufe 2) |
| Pegel, Aussetzer, Korrekturen, Clipping, Geräte-Glitches live | fertig |
| Verschiedene Abtastraten: jeder Eingang wird auf die Rate seines Busses umgerechnet (44,1 / 48 / 96 kHz gemischt) | fertig (Stufe 2) |
| Geräte ab- und anstecken während des Laufs (Hot-Plug): der Rest spielt weiter, das Gerät kommt von selbst zurück | fertig, am echten Aufbau geprüft |
| Ton einzelner Programme als Eingang (Prozess-Loopback, `--from app:Spotify`, `pult programs`); beendet sich das Programm, wird es beim Neustart wieder aufgenommen | fertig |
| Szenen im Profil: Gain, Pan, Mute, Matrix, Gate, Kompressor und EQ wechseln ohne Aussetzer, auf Wunsch weich überblendet; keine Änderung springt mehr (`docs/USAGE.md`) | fertig |
| Ereignisse im Profil: geht oder kommt ein Gerät oder Programm, wechselt pult von selbst eine Szene, einen Mute oder einen Gain (`[[event]]`, aus, bis `events_on = true`; `docs/USAGE.md`) | fertig; mit einem echten Gerät noch ungeprüft |
| Steuern von außen: `pult mute mikro`, `:My pult` in Neovim, eine Fernbedienung im Browser (`pult open`), Kachel im Hub, MIDI-Controller (`pult learn`) (`docs/USAGE.md`, `docs/CONTROL.md`) | fertig |
| Gate und Kompressor je Eingang, je ein Regler von 0 (aus) bis 10: `gate 2 3`, `comp 2 4`, im Profil, von außen, per MIDI und im Fenster (`docs/USAGE.md`) | fertig |
| Parametrischer EQ je Bus, 4 Bänder (Kuhschwanz oder Glocke): `eq A1 2 gain 6`, im Profil als `[[bus.eq]]`, von außen, per MIDI und im Fenster auf dem Tab **EQ** (`docs/USAGE.md`) | fertig |
| Limiter je Bus hinter dem Fader, von Anfang an an: `limit A1 -3`, `limit A1 look 2`, im Profil, von außen, per MIDI und im Fenster (`docs/USAGE.md`) | fertig |
| Automixer für mehrere Mikrofone nach dem Gain-Sharing-Prinzip (Dugan): `automix = true` je Eingang im Profil (`docs/USAGE.md`) | fertig |
| Verzögerung je Bus hinter dem Limiter, ohne Knacken beim Ändern: `delay A1 12`, `delay_ms` im Profil, von außen und per MIDI (`docs/USAGE.md`) | fertig; im Fenster Spalte DELAY in der Ansicht EQ, darunter die Summe dessen, was den Ton des Busses aufhält |
| Rauschunterdrückung | geplant |

## Plattformen

| Plattform | Stand |
|---|---|
| Windows 10/11 (WASAPI, Shared Mode) | Hauptentwicklung, getestet, voller Umfang |
| Linux (ALSA) | soll genauso funktionieren. Baut und besteht die Tests (CI auf Ubuntu), ist aber noch nie mit echtem Ton gelaufen. Fehlt noch: Ton einzelner Programme, Echtzeit-Priorität, Installer |
| macOS (CoreAudio, Apple Silicon) | soll genauso funktionieren. Wird von der CI nur kompiliert, ist also noch nie gelaufen. Es fehlt dasselbe wie unter Linux |

## Aufbau

| Crate | Aufgabe |
|---|---|
| `crates/pult-core` | Mischen, Kanal-Zuordnung, Pegel, Drift-Regelung mit Resampler, Geräteauswahl, Testton; ohne Geräte-I/O, komplett testbar. Diese Typen kann takt später für die Anbindung nutzen. |
| `crates/pult-engine` | Geräte über `cpal` (WASAPI, ALSA, CoreAudio): auflisten, Streams öffnen, Callbacks an den Kern binden; Profile lesen (`profile`); Ton einzelner Programme (`process`, Windows-Aufrufe in `ffi`) |
| `crates/pult-hub` | die lokale Steuerschnittstelle auf `appkit-hub` ([`docs/CONTROL.md`](docs/CONTROL.md)); hält `axum` und `tokio` von den Audio-Crates fern |
| `crates/pult-midi` | der MIDI-Controller auf `midir`: Gerät und Belegung, außerhalb der Audio-Callbacks |
| `crates/pult-cli` | das Programm `pult` |
| `crates/pult-app` | das Fenster `pult-app` mit Tray-Symbol |
| `crates/pult-plughost` | Spike, von pult noch nicht benutzt: der Weg zu Plug-ins in einem eigenen Prozess. Ein Einschleifpunkt schreibt jeden Block in einen Ring im Shared Memory und liest den Block davor zurück (ein Block Latenz, nie ein Warten); `pult-plughost bench` misst Ausfälle, Weckzeiten und CPU und beendet auf Wunsch den Host-Prozess mittendrin. Statt eines Plug-ins rechnet ein Gain. Nicht im Release-Zip |

Den Weg des Tons zeigt [docs/diagrams/signal-path.mmd](docs/diagrams/signal-path.mmd) (Mermaid): ein Eingang läuft einmal durch seinen Eingangszug, dann in einen Ring je Bus, und jeder Bus mischt im Takt seines eigenen Ausgangs.

Echtzeit-Regel wie in takt: In den Audio-Callbacks wird nichts allokiert, nichts gesperrt und nichts geloggt. Ein Debug-Build bricht mit `assert_no_alloc` ab, sobald ein Callback doch allokiert.

`unsafe` gibt es nur in den Modulen `ffi` von `pult-engine` (die Windows-Aufrufe für den Prozess-Loopback), `pult-app` und `pult-plughost` (Shared Memory, Ereignis, Zeitgeber); der Workspace verbietet es sonst, `pult-core` und `pult-cli` verbieten es ganz (`forbid`).

Welche Programme pult startet (das Fenster aus `pult start`, den Browser für die Fernbedienung, sonst keins): [docs/PROCESSES.md](docs/PROCESSES.md).

## Bauen und prüfen

```
cargo build --release
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check
cargo audit --deny warnings
```

Die Programme liegen danach unter `target\release\pult.exe` (Kommandozeile) und `target\release\pult-app.exe` (Fenster).

Knackser prüft `cargo test` ohne Audiogerät: `crates/pult-engine/tests/it/clicks.rs` rechnet ein Profil mit zwei Bussen durch eine Folge von Änderungen (Rampen, Szenenwechsel, Mute, Matrix, EQ und Limiter-Vorschau an/aus) mit der Engine (`pult_engine::Offline`) und sucht in der Ableitung des Ausgangs nach Sprüngen, die steiler sind, als der Testton bei seinem Pegel sein kann (`pult_core::clicks`). Die Sabotage-Probe `clicks_sabotage.rs` schaltet die Rampen ab und muss dann bei jeder Änderung einen Knackser finden.

Dieselbe Folge über echte Geräte fährt `python tools/click-run.py target/debug/pult.exe <Ordner>`: ein Testton, ein eigenes `pult run`, die Änderungen über dessen Steuerschnittstelle, eine Aufnahme dessen, was der Bus spielt (`pult record`), und derselbe Detektor über der Aufnahme (`pult clicks`). Ohne Angaben läuft das unhörbar und ohne Kabel über „Voicemeeter In 4“ und „In 5“; mit `--tone-to`, `--from`, `--bus` und `--record` über ein Kabel. Das ist ein Handlauf, kein Teil der CI: er braucht Audiogeräte. Zum Ergebnis gehört auch das Ende der Route (`pult stop`): jeder Bus blendet in 5 ms aus, bevor sein Stream fällt.

Welche Geräte ein Messlauf benutzen darf: Automatische Sitzungen (KI-Agenten, Skripte ohne jemanden am Rechner) benutzen nur „Voicemeeter In 4“ und „Voicemeeter In 5“, die nach Vereinbarung niemand hört. Alles andere, auch VB-CABLE, das Scarlett und Onboard, kann Teil dessen sein, was gerade zu hören ist; Läufe darüber fährt der Nutzer selbst von Hand.

Die Toolchain gibt `rust-toolchain.toml` vor, die CI läuft auf gehosteten Runnern von GitHub (Windows, Linux, macOS nebeneinander, `.github/workflows/ci.yml`); Release und Rolling-Build bauen auf dem eigenen Windows-Runner. `scripts\test-release.ps1` prüft das Zip ohne Build, mit `-AppExe target\debug\pult-app.exe` auch Installation und Deinstallation, ohne echte Installation.

Die Bilder-Tests (`crates/pult-app/tests/design.rs`) rendern über wgpu. Unter WSL wählt Mesa dafür seinen d3d12-Treiber (die GPU von Windows), und der Testprozess stürzt dann in etwa der Hälfte der Läufe beim Abbau mit `SIGSEGV` ab, nachdem die Bilder schon gestimmt haben (gemessen mit Mesa 26.3.1, 12 von 20 Läufen). Mit Mesas Software-Renderer läuft er stabil (30 von 30): unter WSL deshalb `GALLIUM_DRIVER=llvmpipe cargo test --workspace`; `testing ci` setzt das außerhalb von Windows selbst (`.testing.lua`, auf anderem Linux schadet es nicht). Die gehostete Linux-CI rendert über lavapipe und braucht es nicht.

Debug- und Test-Builds tragen nur Zeilentabellen (`[profile.dev] debug = "line-tables-only"`): Backtraces behalten Datei und Zeile, im Debugger fehlen aber die lokalen Variablen. Dafür einmal mit `CARGO_PROFILE_DEV_DEBUG=full` bauen.

## Installieren

Alles für den eigenen Benutzer, ohne Setup und ohne Adminrechte: Programme nach `%LOCALAPPDATA%\pult\bin`, ein Startmenü-Eintrag „pult“ für das Fenster und ein Eintrag in *Einstellungen > Apps*. Profile und `%APPDATA%\pult` bleiben unberührt. Ein laufendes pult spielt beim Update mit dem alten Programm weiter, bis es geschlossen wird. Nichts ist signiert; nur für private Rechner, nicht für einen verwalteten Arbeitsrechner.

- **Rolling-Build:** Nach jedem grünen CI-Lauf auf `main` liegt der Stand auf dem Pre-Release [`latest`](https://github.com/WKDSteve/pult/releases/tag/latest).
  1. `pult-windows-x86_64.zip` und `SHA256SUMS` im Browser laden.
  2. In einer PowerShell im Download-Ordner prüfen:

     ```powershell
     $f = 'pult-windows-x86_64.zip'; if ((Get-Content .\SHA256SUMS) -match "^$((Get-FileHash .\$f).Hash)\s+\*?$f$") { 'checksum ok' } else { 'checksum WRONG: delete the file' }
     ```

  3. Das Zip im Explorer in einen neuen, leeren Ordner entpacken und dort in einer normalen PowerShell (ohne Adminrechte) starten:

     ```powershell
     .\pult.exe install
     ```

  Das Programm richtet sich selbst ein, ohne Skript. Beim ersten Start kann SmartScreen fragen, weil nichts signiert ist. Mehr steht im `README.md` des Zips.
- **Release:** Ein Tag `vX.Y.Z` macht einen Entwurf mit `pult-X.Y.Z-x86_64-pc-windows-msvc.zip`, den ein Mensch ansieht und veröffentlicht (`.github/workflows/release.yml`).
- **Aus dem Checkout:** `scripts\build-install.ps1` baut und ruft dasselbe `pult.exe install` (`-BuildOnly` baut nur).

**Der Befehl `pult` im Terminal:** Der Installer legt einen Starter `pult.cmd` (und `pult` für Git Bash) in `%LOCALAPPDATA%\appkit-family\bin` an und trägt diesen einen Ordner einmal in den Benutzer-`PATH` ein (`HKCU\Environment`, keine Administratorrechte, nie doppelt). Danach ruft jedes *neue* Terminal `pult mute mikro` oder `pult show` mit dem Namen auf; ein schon offenes Terminal sieht den Eintrag erst nach einem Neustart. Wer den `PATH` nicht ändern will, installiert mit `pult.exe install --no-path` (aus dem Checkout `build-install.ps1 -NoPath`): der Starter wird trotzdem angelegt, den Ordner trägt man selbst ein. Der Befehl dahinter ist `pult command install [--no-path]` und `pult command remove`. Unter Linux und macOS bleibt es bei `~/.local/bin`; fehlt der Ordner im `PATH`, sagt `install` es, geändert wird er nicht.

Entfernen: *Einstellungen > Apps > pult* (das Fenster-Programm entfernt seine Installation selbst, `pult-app.exe --uninstall`, mit Rückfrage in einem Fenster, ohne PowerShell und ohne Konsolenfenster) oder im Terminal mit genau diesem Aufruf, aus dem Checkout auch mit `scripts\uninstall.ps1`. Beides nimmt auch den Starter zurück, den Ordner mit seinem `PATH`-Eintrag, sobald kein Starter der Familie mehr darin liegt.

## Planung

Konzept, Stufenplan und Tasks liegen im privaten Vault unter `tasks-vault/pult/`.

## Lizenz

[MIT](LICENSE). VB-CABLE und andere virtuelle Audiotreiber gehören nicht zu pult und werden nicht mitgeliefert.

<!-- connections:begin (written by the app-icons tool of the workshop; change integrations.json there, not this block) -->
## Connections

![pult: what it uses and what uses it](assets/graphs/pult.png)

**Uses**

- [appkit](https://github.com/WKDSteve/appkit): The hub of pult is built on appkit: guard, pairing and install (`appkit-core`, `appkit-hub`). ([picture](assets/graphs/pair/pult--appkit.png))

**Used by**

- [hub-desktop](https://github.com/WKDSteve/hub-desktop): hub-desktop shows pult as a tile and starts its hub. ([picture](assets/graphs/pair/hub-desktop--pult.png))
<!-- connections:end -->

## Release channels

The rolling build has one channel, `latest`: the newest commit of `main` whose CI is green, rebuilt after every
green CI run and only ever moving forward. Releases are separate (`vX.Y.Z`). The channels an app has switched on
are the `channels:` line of the prepare step in `.github/workflows/rolling.yml`; `nightly` (the tip of `main`) and
`stable` (a `latest` that has stayed up for 14 days) are not switched on.
