# pult benutzen

Ein Kommandozeilen-Programm und ein Fenster, ein Ausgang direkt über `--to` oder mehrere über ein Profil; Eingänge sind Geräte oder einzelne Programme. Beispiel durchgehend: Alle Programme spielen über das virtuelle Kabel VB-CABLE, pult leitet den Ton über ein Focusrite Scarlett 2i2 zum Verstärker.

```
Programme ──► CABLE Input ══ VB-CABLE ══ CABLE Output ──► pult ──► Scarlett 2i2 ──► Verstärker
                (Standard-Wiedergabegerät)                  │
                                     Scarlett-Eingänge ─────┘ (optional: Mikro, Gitarre)
```

## 1. Einmalig einrichten

1. **VB-CABLE installieren**, falls noch nicht vorhanden: von der Seite des Herstellers VB-Audio. VB-CABLE ist Donationware und für private Nutzung frei; pult liefert es nicht mit. Den Installer selbst starten (Rechtsklick, als Administrator), danach neu starten.
2. **Abtastrate** (empfohlen, nicht nötig): In *Systemsteuerung, Sound* bei `CABLE Output` (Aufnahme), `CABLE Input` (Wiedergabe) und dem Scarlett (Wiedergabe) unter *Eigenschaften, Erweitert* dasselbe Standardformat wählen, zum Beispiel 24 Bit, 48000 Hz. Weichen die Raten ab, rechnet pult jeden Eingang auf die Rate seines Busses um; mit gleichen Raten bleibt nur der feine Ausgleich der Takt-Drift. `pult run` zeigt beim Start die Rate jedes Geräts.
3. **Bauen**: `cargo build --release` im Repo. Das Programm liegt dann unter `target\release\pult.exe`, daneben das Fenster `pult-app.exe`: Mit einem Profil als Argument startet es dessen Route, `--demo` zeigt ein Demo-Pult ohne Audiogerät, `--tray` öffnet das zuletzt geöffnete Profil mit dem Fenster im Tray.

## 2. Geräte ansehen

```
pult devices
```

Das zeigt alle Ein- und Ausgänge mit Kanälen, Rate und Format; `*` markiert das Standardgerät. Dahinter steht die Periode, in der Windows das Gerät im Shared Mode bedient (`period 10.00 ms`), und, wo das Gerät kürzere zulässt, ihr Bereich (`2.67 to 10.00 ms`). pult läuft heute immer mit der eigenen Periode des Geräts; der Bereich zeigt, was kurze Perioden dort bringen könnten. Für `--from` und `--to` reicht ein eindeutiger Teil des Namens, Groß- und Kleinschreibung zählen nicht: `Focusrite` findet `Lautsprecher (2- Focusrite USB Audio)`. Passt ein Teil auf mehrere Geräte, nennt pult alle Treffer.

## 3. Kette mit dem Testton prüfen

Den Verstärker zuerst leise drehen, dann:

```
pult tone --to Focusrite
```

Spielt einen Sinus mit 440 Hz bei -30 dB, bis Enter gedrückt wird. Lauter oder anders: `--gain-db -20`, `--freq 1000`. Kommt der Ton aus den Boxen, stimmt der Weg Scarlett → Verstärker. Der Ton endet hart, ohne Ausblenden, und kann dabei knacken: er ist ein Prüfton und bleibt so (eine Route dagegen blendet an ihrem Ende aus).

Zum Messen gibt es zwei Befehle dazu. `pult record --from <Gerät> --to aufnahme.wav --seconds 20` nimmt ein Eingangsgerät auf, mit `out:` vor dem Namen das, was ein Ausgang gerade spielt (`--from "out:Focusrite"`, unter Windows ein Loopback; spielt dort nichts, kommt auch nichts, und die Aufnahme wird kürzer); Enter beendet sie früher. `pult clicks aufnahme.wav` sucht in der Aufnahme eines gleichmäßigen Testtons (`--freq`, Standard 103 Hz) nach Knacksern: Sprüngen von einem Sample zum nächsten, die steiler sind, als der Ton bei seinem Pegel sein kann. `--quiet 2` sagt, dass die ersten 2 s noch keinen Ton enthalten (ihr Rauschen setzt den Boden, wichtig bei einer Aufnahme über Wandler und Kabel), `--skip` und `--until` grenzen ein, was beurteilt wird. Status 0 heißt kein Knackser, 1 Knackser, 2 nicht beurteilbar. Beides zusammen, mit einer Folge von Änderungen an einem laufenden pult, fährt `tools/click-run.py` (siehe README).

Wie lange ein Weg braucht, misst `pult roundtrip --to <Ausgang> --from <Eingang>`: Es spielt kurze Töne (eine Welle von 1 kHz, 20 Stück im Abstand von 500 ms bei -12 dBFS; anders mit `--count`, `--gap-ms`, `--gain-db`) auf den Ausgang, nimmt währenddessen den Eingang auf (mit `out:` vor dem Namen das, was ein Ausgang spielt) und nennt je Ton die Zeit dazwischen, danach Median, Minimum, Maximum und Streuung. `--keep datei.wav` hebt die Aufnahme auf. Die Zeit stammt aus den Frame-Zählern beider Ströme, nicht aus der Uhrzeit einzelner Callbacks, sie schwankt deshalb nur um Hundertstel Millisekunden.

Der Wert enthält die Puffer der beiden Ströme der Messung selbst. Deshalb zweimal messen: einmal direkt (der Ausgang über ein Kabel in den Eingang, ohne pult) und einmal mit dem Weg, um den es geht, dazwischen; die Differenz ist dieser Weg. Sie sollte ungefähr die Summe aus `rings`, `latency_ms` und `device_latency_ms` des Busses sein (`pult show --json`). Ein Probelauf auf zwei virtuellen Geräten ergab direkt 109,5 ms und über pult 200,8 ms, also 91,3 ms für den Weg durch pult; die drei Kennzahlen nannten zusammen 91,2 ms. Kurz nach dem Start einer Route ist der Wert noch einige Millisekunden höher, bis sich der Ring eingependelt hat. Der Verstärker bleibt bei einer Messung über Lautsprecher-Ausgänge aus. Status 0 heißt, jeder Ton kam an, 1 einige fehlen, 2 keiner kam an (kein Weg vom Ausgang zur Aufnahme, oder er dauert länger als der Abstand).

## 4. Ton über pult leiten

1. In Windows `CABLE Input` als **Standard-Wiedergabegerät** wählen (Taskleiste, Lautsprecher-Symbol, Ausgabegerät). Ab jetzt spielen alle Programme ins Kabel.
2. pult starten:

```
pult run --from "CABLE Output" --to Focusrite
```

pult zeigt eine Statuszeile, darunter eine Eingabezeile für Befehle (siehe 7.). Enter auf leerer Zeile beendet (jeder Bus blendet dabei in 5 ms aus, damit das Ende nicht knackt; das dauert samt dem, was das Gerät noch hält, rund eine Zehntelsekunde):

```
0:12:41 [1]  -18.3 dB out 0 lost 0 drift +12 ppm resync 0 | A1  -18.3 dB clipped 0 | glitches 0 | 0.0 dropouts/h
```

| Feld | Bedeutung |
|---|---|
| `[1] -18.3 dB` | Spitzenpegel des Eingangs 1 nach Gain |
| `out` | Aussetzer: der Puffer des Eingangs lief leer |
| `lost` | an der Aufnahme verlorene Frames: der Puffer war voll, weil der Ausgang länger als eine Sekunde nichts abgenommen hat |
| `drift` | Korrektur des Resamplers gegen die Takt-Drift zwischen Eingang und Bus, in ppm (Millionstel): `+12` heißt, der Eingang liefert 12 Frames pro Million mehr, als der Ausgang abnimmt. Echte Takte liegen meist innerhalb weniger zehn ppm; nach dem Start pendelt der Wert ein bis zwei Minuten lang ein. Bei mehreren Bussen steht der größte Wert da |
| `resync` | harte Sprünge zurück auf die Ziel-Pufferung, wenn der Puffer weit überlief; sollte 0 bleiben. Der einmalige Abgleich beim Start zählt hier nicht mit (siehe Protokoll) |
| `A1 … dB` / `clipped` | je Bus: Spitzenpegel dessen, was den Bus verlässt, Samples über Vollaussteuerung (auf ±1 begrenzt) oder ungültig (NaN, durch Stille ersetzt). Mit dem Limiter (siehe 5.) bleibt `clipped` normalerweise bei 0; solange er arbeitet, steht dahinter `limit -2.5 dB`. Mit `--to` heißt der eine Bus `A1` |
| `glitches` | Unter- oder Überläufe, die Windows selbst meldet |
| `dropouts/h` | Aussetzer pro Stunde Laufzeit, hochgerechnet. Gezählt wird, was man hört: `out`, `resync` und `glitches`, die innerhalb einer Sekunde zusammenkommen (etwa wenn ein stockendes Ausgabegerät beide Eingänge zugleich neu ausrichtet), sind ein Aussetzer; hält eine Störung an, zählt sie einmal pro Sekunde. In den ersten Minuten springt der Wert, weil schon ein einzelner Aussetzer stark zählt |
| `missing` | statt des Pegels: das Gerät ist gerade weg (siehe unten, Geräte ab- und anstecken) |

Die Lautstärke regelt weiter der Windows-Lautstärkeregler (er steuert `CABLE Input`) und der Verstärker. Solange pult nicht läuft, bleibt es still, weil alle Programme ins Kabel spielen. Zurück geht es, indem man das Standardgerät wieder auf das Scarlett stellt.

### Langzeit-Test mit Protokoll

```
pult run --from "CABLE Output" --to Focusrite --log abend.csv
```

Schreibt alle 10 Sekunden eine Zeile nach `abend.csv` (die Datei wird neu angelegt; schreibt gerade ein anderer Lauf
hinein, startet pult nicht und lässt sie unberührt, mitlesen geht weiter): Laufzeit, Spitzenpegel des
Abschnitts in dB, dazu alle Zähler der Statuszeile als laufende Summen. Jede Zeile wird sofort gespeichert, auch wenn
das Fenster einfach geschlossen wird. Die Spalte `drift_ppm` zeigt die Korrektur des Resamplers zum Zeitpunkt der
Zeile: Sie pendelt sich nach dem Start ein und bleibt dann ungefähr auf dem Unterschied der beiden Gerätetakte. Die
Spalten `dropouts` (Aussetzer bisher, gezählt wie in der Statuszeile) und `dropouts_per_hour` sind die Kennzahl für
die Stabilität; die Einzelzähler davor zeigen, woher ein Aussetzer kam. Die
Statuszeile beginnt mit der Laufzeit (`h:mm:ss`).

Beim Beenden fasst pult den Lauf in einer Zeile zusammen, zum Beispiel:

```
ran 1:00:00: 0 dropouts (0.0 per hour), 0 frames lost, 0 samples clipped
```

Nach dem Start (und nach jedem Aussetzer) misst pult zwei Sekunden lang, wo sich der Puffer einpendelt, und
überspringt einen Überschuss dann auf einmal, statt ihn langsam über den Resampler abzubauen. Die Spalte
`aligned` zählt diese übersprungenen Frames; typisch sind einige hundert (ein paar Millisekunden). Stockt ein Gerät beim
Anlaufen so, dass der Puffer schon in diesen zwei Sekunden weit überläuft, springt pult sofort zurück; auch das zählt
einmal als `aligned`, erst ein weiteres Mal als `resync`.

Geht ein Eingang auf mehrere Busse, zählen Statuszeile und Protokoll seine Werte über alle Busse zusammen. Je Bus gibt
es die Spalten `<Bus>_peak_db`, `<Bus>_clipped` und `<Bus>_limited_db` (wie weit der Limiter zurückgedreht hat). Für jedes Gerät stehen außerdem `present` (1 spielt, 0 ist weg) und
`outages` (wie oft es bisher weg war) im Protokoll.

### Geräte ab- und anstecken

Verschwindet ein Gerät während des Laufs (USB gezogen, in Windows deaktiviert, Treiber neu gestartet), läuft pult weiter:

```
0:41:07 A1 Lautsprecher (2- Focusrite USB Audio) is gone (…); the rest plays on, it is taken back when it returns
0:41:31 A1 Lautsprecher (3- Focusrite USB Audio) is back
```

- Die übrigen Eingänge und Busse spielen ohne Unterbrechung weiter. Fehlt ein Eingang, ist er auf seinen Bussen still;
  fehlt ein Bus, hört man ihn nicht, seine Eingänge laufen auf den anderen Bussen weiter.
- pult sucht das Gerät jede Sekunde unter dem Namen aus `--from`, `--to` oder dem Profil. Deshalb findet es das Gerät auch
  dann wieder, wenn Windows die Nummer im Namen ändert (`2- Focusrite` wird zu `3- Focusrite`).
- Kommt das Gerät mit einer anderen Abtastrate zurück als beim Start, meldet pult das einmal und wartet, bis die Rate
  wieder stimmt (oder pult neu startet). Ein
  Eingang muss mit derselben Kanalzahl zurückkommen, sonst hilft nur ein Neustart von pult.
- Auch ein Gerät, das ohne Fehlermeldung einfach keine Daten mehr liefert, gilt nach zwei Sekunden als weg.
- Beim Start müssen alle Geräte da sein; fehlt eines, startet pult nicht. Ausnahme: ein Bus mit Ersatzgerät, siehe unten.

**Ersatzgerät:** Steht im Profil am Bus ein `backup = "…"`, spielt der Bus dort weiter, solange sein Gerät weg ist:

```
0:41:07 A1 Lautsprecher (2- Focusrite USB Audio) is gone (…); the rest plays on, it is taken back when it returns
0:41:07 A1 Lautsprecher (2- Focusrite USB Audio): Lautsprecher (Realtek) plays instead until it is back
0:41:34 A1 Lautsprecher (3- Focusrite USB Audio) is back
```

- Ist das Gerät wieder da, spielt pult darauf erst drei Sekunden lang Stille. Läuft das ohne Fehler durch, blendet der Bus
  auf dem Ersatz aus und auf dem eigenen Gerät wieder ein. So springt er nicht hin und her, wenn das Gerät nach dem
  Ruhezustand noch einmal verschwindet. Beim Wechsel ist der Bus kurz still.
- Solange der Bus auf dem Ersatz spielt, steht es da: `ON BACKUP` am Bus im Fenster (in der Matrix `BACKUP`), „(backup for …)“ mit
  dem Namen des eigenen Geräts auf der Fernseite und in der Zeile des Busses bei `pult show`.
- Das Ersatzgerät darf eine andere Kanalzahl haben und unter Windows auch eine andere übliche Abtastrate, Windows rechnet
  dann um. Auf anderen Systemen muss das Gerät die Rate des Busses selbst anbieten.
- Das Ersatzgerät darf nicht das Gerät eines Busses sein, auch nicht das eigene unter einem anderen Namensteil,
  sonst meldet pult es beim Start und der Bus läuft ohne Ersatz.
- Fehlt das eigene Gerät schon beim Start, beginnt der Bus gleich auf dem Ersatz und wechselt später wie oben zurück. Er
  läuft dann mit der Abtastrate des Ersatzes: Kommt das eigene Gerät mit einer anderen, bleibt der Bus auf dem Ersatz und
  pult sagt es; nach einem Neustart der Route spielt er wieder auf dem eigenen. Fehlt auch der Ersatz, startet die Route
  nicht.
- Lautstärke, EQ und Limiter des Busses gelten auf dem Ersatz unverändert: vorher prüfen, ob er dort nicht zu laut ist.

### Mehr Eingänge mischen

Jedes `--from` ist ein Eingang, ein Gain in dB hängt mit `@` am Namen:

```
pult run --from "CABLE Output" --from "Analogue 1 + 2@-6" --to Focusrite
```

Damit kommen auch die Eingänge des Scarlett (Mikrofon, Gitarre) über die Boxen, um 6 dB leiser. Für das Abhören der eigenen Stimme ist der Direct-Monitor-Schalter des Scarlett schneller, weil er keine Latenz hat.

### Latenz und Aussetzer

`--latency-ms` legt fest, wie viel pult je Eingang puffert. Der Standard sind 40 ms; gemessen auf dem Entwicklungsrechner: eine Minute über VB-CABLE ohne Aussetzer und ohne Korrektur. Knackt es oder zählt `out` hoch, den Wert erhöhen (`--latency-ms 80`). Kleinere Werte machen Videos lippensynchroner; die Regelung greift dann schneller ein, und die Tonhöhe schwankt dabei etwas stärker (bei 20 ms höchstens rund 2 Cent, bei 10 ms rund 4).

`--input-latency-ms` setzt den Wert nur für den Eingang des `--from` davor, im Profil `latency_ms` am Eingang: das Mikrofon kurz, ein Programm lang. Zum Beispiel `--from "Mikrofon" --input-latency-ms 15 --from "CABLE Output" --to "Focusrite"`. Zwei Dinge dabei:

- Der Wert muss größer sein als die Blöcke, in denen die Geräte liefern und abholen, unter Windows meist 10 ms. Darunter setzt der Ton immer wieder aus.
- Zwei Eingänge mit verschiedenen Werten sind auf dem Bus gegeneinander versetzt, um den Unterschied der beiden. Für Eingänge, die dasselbe aufnehmen, also denselben Wert nehmen.

### Was man nicht tun sollte

`--from "CABLE Output" --to "CABLE Input"` ist eine Rückkopplung: Was ins Kabel geht, kommt sofort wieder heraus.

## 5. Profile: mehrere Ausgänge und Routing-Matrix

Ein Profil ist eine Textdatei im TOML-Format. Sie legt fest, welche Eingänge es gibt, welche Busse (je ein
Ausgangsgerät) und welcher Eingang auf welche Busse geht. Ein kommentiertes Beispiel liegt unter
[`examples/pult.toml`](../examples/pult.toml).

```toml
latency_ms = 40

[[bus]]
name = "A1"                # 1 bis 8 Zeichen: Buchstaben, Ziffern, - oder _
device = "Focusrite"       # eindeutiger Teil des Gerätenamens
backup = "Realtek"         # optional: Ersatzgerät, solange das Gerät weg ist (Abschnitt 4, Geräte ab- und anstecken)
label = "Boxen"            # optional: so nennt ihn das Fenster
gain_db = 0                # optional
mute = false               # optional
eq_on = true               # optional: false schaltet den EQ aus, die Bänder bleiben eingestellt
limit_on = true            # optional: false schaltet den Limiter aus
limit_db = -0.3            # optional: seine Decke, -20 bis 0
limit_lookahead_ms = 1     # optional: seine Vorschau, 0 bis 5; um so viel später verlässt der Ton den Bus
delay_ms = 0               # optional: Verzögerung des Busses, 0 bis 250 ms
mix = "stereo"             # optional: stereo, mono, left, right oder swap (Abschnitt „Mono und Seiten je Bus“)

[[bus.eq]]                 # optional: ein Band des EQ dieses Busses
band = 2                   # 1 bis 4
kind = "bell"              # optional: low, bell oder high
freq_hz = 500              # optional, 20 bis 20000
gain_db = 3                # optional, -24 bis 24
q = 0.7                    # optional, 0.1 bis 10: je höher, desto schmaler

[[bus]]
name = "A2"
device = "Kopfhörer"
gain_db = -6

[[input]]
device = "CABLE Output"
buses = ["A1", "A2"]       # die Matrix: auf welche Busse dieser Eingang geht
label = "Musik"            # optional: so nennt ihn das Fenster statt des Gerätenamens
latency_ms = 60            # optional: Puffer nur dieses Eingangs, sonst gilt der Wert oben (Abschnitt 4, Latenz)
gain_db = 0                # optional, -96 bis 24
pan = 0                    # optional, -1 links bis 1 rechts
gate = 0                   # optional, 0 (aus) bis 10: unter einem Pegel still
comp = 0                   # optional, 0 (aus) bis 10: gleichmäßiger und lauter
# gate_threshold_db = -40  # optional: Einzelwerte von Gate und Kompressor neben dem Regler (siehe unten)
mute = false               # optional
```

```
pult run --profile meinprofil.toml --log abend.csv
```

- **Busse:** Jeder Bus ist ein eigener Ausgang mit eigenem Takt. Zwei Busse dürfen nicht dasselbe Gerät benutzen. Alle
  Geräte dürfen verschiedene Abtastraten haben: Jeder Eingang wird auf die Rate des Busses umgerechnet, auf den er geht.
- **Matrix:** Ein Eingang auf mehreren Bussen bekommt je Bus einen eigenen Puffer mit eigenem Resampler, der dem Takt
  dieses Busses folgt. pult legt beim Start für jedes Paar aus Eingang und Bus einen Puffer an; nicht geroutete
  bleiben zu und kosten keine Rechenzeit. So lässt sich die Matrix später in der Oberfläche während des Laufs
  umschalten, ohne Neustart (mit `route` und `unroute`, siehe 7.). Gain,
  Mute und Pan gelten für alle seine Busse gemeinsam; der Bus-Gain wirkt auf die Summe.
- **Pan:** Bei Mono-Eingängen ein Panorama, bei Stereo-Eingängen eine Balance: in der Mitte beide Seiten voll, zur
  Seite hin wird die andere leiser. Wirkt nur auf Ausgänge mit mindestens zwei Kanälen.
- **Gate und Kompressor:** Jeder Eingang hat beides, mit je einem Regler von 0 (aus) bis 10, vor seinem Fader.
  Das **Gate** lässt nur durch, was lauter ist als eine Schwelle: bei 1 liegt sie bei -56 dB, bei 10 bei -20 dB. So bleibt
  ein Mikrofon zwischen den Wörtern still. Es öffnet in 1 ms, hält rund 150 bis 220 ms (je lauter es vorher war, desto länger) und schließt in 200 ms. Der **Kompressor** macht
  einen Eingang gleichmäßiger und insgesamt lauter: Je höher der Regler, desto tiefer die Schwelle (bis -30 dB), desto
  stärker das Verhältnis (bis 8:1) und desto mehr Pegel kommt danach dazu (bis 12 dB). Vollaussteuerung kommt dabei nie
  über Vollaussteuerung heraus. Beide messen den lautesten Kanal und regeln alle Kanäle gleich, das Stereobild bleibt.
  Gate und Kompressor laufen einmal je Eingang, mit dessen eigener Rate, bevor er auf die Busse verteilt wird: ein
  Eingang auf drei Bussen kostet sie einmal, nicht dreimal, und alle Busse bekommen denselben bearbeiteten Klang.
  Zum Einstellen der Schwelle: Das Eingangs-Meter zeigt in der Stellung PRE, was ankommt, vor Gate und Kompressor, an
  den Samples des Geräts und auch dann, wenn der Eingang auf keinen Bus geroutet ist; in der Stellung POST, was in den
  Mix geht. Im Fenster sitzen beide als kleine Regler **GATE** und **COMP** im Kanalzug.
- **Einzelwerte von Gate und Kompressor:** Wem der eine Regler nicht reicht, der stellt jeden Wert für sich:

  | Wert | Gate | Kompressor |
  |---|---|---|
  | Schwelle | `threshold` -80 bis 0 dB | `threshold` -60 bis 0 dB |
  | wie stark | `range` -80 (ganz zu) bis 0 dB | `ratio` 1 bis 20 |
  | Anstieg | `attack` 0,1 bis 100 ms | `attack` 0,1 bis 200 ms |
  | Halten | `hold` 0 bis 2000 ms, wirkt ab 25 | |
  | Abfall | `release` 5 bis 4000 ms | `release` 5 bis 4000 ms |
  | Pegel danach | | `makeup` 0 bis 24 dB |

  Zum Beispiel `gate 2 threshold -40` oder `comp 2 ratio 4`. Ab dann gelten für diesen Teil **eigene Werte**: die
  übrigen bleiben, wo der Regler sie hatte, und ein Teil, der aus war, geht damit an. Der nächste Dreh am Regler (auch
  `off`) ersetzt sie alle und meldet das (`replaces its own values`). Im Profil heißen sie `gate_threshold_db`,
  `gate_range_db`, `gate_attack_ms`, `gate_hold_ms`, `gate_release_ms`, `comp_threshold_db`, `comp_ratio`,
  `comp_attack_ms`, `comp_release_ms` und `comp_makeup_db`; was dort fehlt, kommt vom Regler, `save` schreibt alle. Eine
  Änderung im laufenden Ton gleitet, damit sie nicht knackt. Im Fenster klappt sie in der Ansicht **EQ** der Schalter
  **DYN** in der Zeile des Eingangs auf, auf der Fernbedienungsseite **Single values** in seinem Zug; an GATE und COMP
  steht dann `own` statt der Zahl. Steht der Regler schon auf 0, nehmen sie im Fenster ein Doppelklick auf ihn und auf
  der Seite **Back to the knobs** zurück.
- **Automixer:** Eingänge mit `automix = true` im Profil teilen sich eine Verstärkung, wie beim Automixer von Dan
  Dugan: Jedes dieser Mikrofone bekommt den Anteil an der gesamten Leistung, der seiner ist. Wer spricht, ist offen (um
  0 dB), die anderen sind weit unten; sprechen zwei, liegt jeder um -3 dB; ist es still, teilen sich alle gleich, und der
  Raum klingt wie durch ein einzelnes Mikrofon. Es gibt keine Schwelle und kein Klicken, die Verstärkungen gleiten mit den
  Pegeln. Gemessen wird in der Eingangsstufe nach Gate und Kompressor, gewirkt vor dem Fader; Eingänge ohne `automix`
  (Musik, Programme) bleiben unberührt. Während des Laufs: `automix 2 on|off`, `automix 2 weight 6` (Vorrang -12 bis 12 dB:
  ein Mikrofon mit 6 dB Gewicht zählt beim Teilen, als wäre es 6 dB lauter, etwa der Moderator gegen den Gast), im Profil
  `automix_weight_db = 6`, in Szenen `automix = true|false`, im Fenster der Schalter **AM** im Kanalzug, von außen
  `input/<n>/automix` und `input/<n>/automix/weight`, per MIDI `learn input/2/automix`.
- **Kanalzug:** Jeder Eingang hat vor Gate und Kompressor einen Kanalzug wie ein SSL-Pult, am Anfang neutral:
  `polarity = true` dreht die Polarität um (Knopf **Ø**, gegen die Auslöschung zweier Mikrofone an einer Quelle),
  `hpf_hz = 20..1000` ist ein Hochpass (20 = aus; 80 nimmt Trittschall und Rumpeln), `lpf_hz = 1000..20000` ein
  Tiefpass (20000 = aus), `delay_ms = 0..250` hält den Eingang zurück, um ihn mit einem anderen auszurichten (eine Änderung blendet in 20 ms
  über, ohne Sprung), und
  `width = 0..200` ist die Breite eines Stereo-Eingangs (0 = mono, 100 wie er kommt; ein Mono-Eingang übergeht sie).
  Während des Laufs `polarity 2 on`, `hpf 2 80`, `lpf 2 off`, `delay 3 12.5`, `width 1 mono`; im Fenster stehen
  **HPF**, **LPF** und **Ø** über GATE und COMP; von außen `input/<n>/polarity`, `/hpf`, `/lpf`, `/delay`, `/width`.
  Alles läuft in der Eingangsstufe, mit der Rate des Eingangs und ohne Allokation.
- **EQ und Limiter je Eingang:** Jeder Eingang hat denselben Equalizer mit vier Bändern wie ein Bus, am Anfang flach,
  und einen Limiter am Ende seiner Eingangsstufe, am Anfang aus. Der EQ sitzt hinter Gate und Kompressor; `eq_pre = true`
  setzt ihn davor, dann sieht der Kompressor den entzerrten Klang (die Reihenfolge, die große Pulte wählen lassen). Der
  Limiter eines Eingangs hat keine Vorschau: Ein Eingang, der später käme, läge nicht mehr auf den anderen. Im Profil
  `eq_on`, `eq_pre`, `limit_on`, `limit_db` am Eingang und `[[input.eq]]` wie `[[bus.eq]]`; während des Laufs dieselben
  Befehle wie am Bus mit einem Eingang als Ziel (`eq 2 off`, `eq 2 3 gain -4`, `limit 2 on`, `limit 2 -6`) und dazu
  `eq 2 pre|post`; von außen `input/<n>/eq`, `input/<n>/eq/<band>/<setting>`, `input/<n>/eq/pre`, `input/<n>/limit`
  und `input/<n>/limit/ceiling`. Im Fenster stehen die Eingänge im Tab **EQ** unter den Bussen, mit den Schaltern **EQ**
  und **PRE**, den Bändern, der Kurve und dem Limiter (im Kopf, wie weit er gerade zurückdreht).
- **Ducking:** Ein Eingang wird leiser, solange ein anderer klingt, etwa die Musik unter dem Mikrofon: `duck_by = 2`
  am Eingang nennt den Eingang, der ihn absenkt (Nummer wie in Szenen), `duck_db = 0..60` die Tiefe (12 dB, wenn nur
  `duck_by` steht), `duck_threshold_db = -70..0` den Pegel, ab dem abgesenkt wird, `duck_attack_ms`, `duck_hold_ms` und
  `duck_release_ms` die Zeiten. Während des Laufs `duck 1 by 2`, `duck 1 depth 18`, `duck 1 threshold -35`,
  `duck 1 attack|hold|release <ms>`, `duck 1 off`; von außen `input/<n>/duck` (Tiefe) und `input/<n>/duck/key`,
  `/threshold`, `/attack`, `/hold`, `/release`. Im Fenster steht der Ducker in der Ansicht EQ unter der Kurve jedes
  Eingangs: eine Taste je Eingang, der ihn absenken kann (NONE nimmt den Schlüssel weg), Regler für Tiefe, Schwelle,
  Attack, Hold und Release, und davor, wie viel er gerade wegnimmt. Der Pegel des Schlüssels wird in dessen Eingangsstufe nach Gate und
  Kompressor und vor seinem Fader gemessen, ein gemuteter Schlüssel senkt nichts ab, und zwei Eingänge können sich
  gegenseitig absenken. Fällt das Gerät des Schlüssels aus, gilt er nach 250 ms als still. Die Absenkung gleitet, nichts
  knackt.
- **Sidechain:** Gate und Kompressor eines Eingangs hören normalerweise auf den Ton, den sie bearbeiten. Der Sidechain
  ändert das auf zwei Arten. Mit einem Schlüssel (`sidechain_by = 2` am Eingang, `sidechain 1 by 2` im Lauf) hören beide
  auf einen anderen Eingang: ein Bass, dessen Gate nur mit der Bassdrum aufgeht, oder Musik, die ein Kompressor unter
  der Stimme zurücknimmt. Mit Filtern (`sidechain_hpf_hz = 20..10000`, `sidechain_lpf_hz = 100..20000`,
  `sidechain 1 hpf 4000`, `sidechain 1 lpf off`) hören sie nur einen Teil des eigenen Tons: hinter einem Hochpass pumpt
  der Kompressor nicht mehr mit dem Bass, und einer, der nur die Höhen hört, greift bei Zischlauten. Der Ton selbst geht
  nie durch diese Filter. `sidechain 1 off` nimmt den Schlüssel weg; von außen `input/<n>/sidechain/key`, `/hpf` und
  `/lpf`. Der Schlüssel kommt wie beim Ducking als Pegel, ein Wert je Block und höchstens einen Callback alt (ein so
  geöffnetes Gate geht bis zu einen Block später auf), gemessen hinter dem Kanalzug des Schlüssels und vor dessen Gate
  und Kompressor; zwei Eingänge können deshalb aufeinander hören, ohne sich zuzusperren. Ein gemuteter Schlüssel öffnet
  und drückt nichts, und fällt sein Gerät aus, gilt er nach 250 ms als still. Mit einem Schlüssel wirken die Filter
  nicht: von ihm gibt es nur den Pegel. Im Fenster steht der Sidechain in der Ansicht EQ unter der Kurve jedes
  Eingangs, über dem Ducker: SELF oder eine Taste je Eingang, daneben HPF und LPF.
- **De-Esser:** Ein Kompressor hinter einem Sidechain-Hochpass hört nur die Zischlaute, drückt bei ihnen aber den ganzen
  Ton. Der De-Esser eines Eingangs nimmt nur das Band der Zischlaute zurück: Der Ton wird an einer Frequenz geteilt
  (`deess_hz = 2000..12000` am Eingang, am Anfang 6000; `deess 1 freq 7000` im Lauf), der Teil darüber geht durch einen
  schnellen Kompressor (6:1), der Teil darunter bleibt, wie er ist. Die Schwelle (`deess_db = -60..0`, `deess 1 -30`)
  ist der Pegel dieses oberen Bandes, ab dem zurückgenommen wird; 0 dB ist aus (`deess 1 off`), und so steht er am
  Anfang. Von außen `input/<n>/deess/threshold` und `/freq`; im Zustand sagt `deess_reduction_db`, wie viel er seit dem
  letzten Zustand höchstens genommen hat. Er sitzt hinter dem Kompressor des Eingangs (der Zischlaute lauter macht) und
  vor dem Equalizer, wenn der hinter Gate und Kompressor steht, und verzögert nichts. Die Weiche ist dieselbe wie im
  Multiband-Kompressor (Linkwitz-Riley, vierte Ordnung): unter der Schwelle ändert sich nur die Phase, nicht der Pegel.
  Wer denselben Ton über zwei Eingänge mischt (zwei Mikrofone an einer Quelle) und nur einen davon de-esst, hört diese
  Phase als leichte Färbung um die Trennfrequenz. Ein- und Ausschalten blendet in 5 ms über, nichts knackt. Im Fenster
  steht er in der Ansicht EQ unter dem Sidechain: THR und HZ, davor wie viel er gerade nimmt.
- **EQ:** Jeder Bus hat einen Equalizer mit vier Bändern, hinter der Summe und vor seinem Fader. Am Anfang sind sie
  flach: Band 1 ein Kuhschwanz unten bei 100 Hz (`low`), Band 2 und 3 Glocken bei 500 und 2500 Hz (`bell`), Band 4 ein
  Kuhschwanz oben bei 8 kHz (`high`). Jedes Band lässt sich in Art, Frequenz, Gain und Breite (`q`) ändern; im Profil
  steht nur, was abweicht. `eq_on = false` schaltet alle Bänder aus, ohne ihre Einstellung zu verlieren. Hebt der EQ
  über Vollaussteuerung, fängt das der Limiter ab. Im Fenster liegen die Bänder auf dem
  Tab **EQ**, darunter je Bus die Kurve aller Bänder zusammen (20 Hz bis 20 kHz, ausgegraut bei ausgeschaltetem EQ); der Schalter **EQ** steht dort und im Kanalzug des Busses. Die Fernbedienung im Browser hat den Schalter
  und die Regler von Gate und Kompressor, die Bänder nicht.
- **Dynamischer EQ:** Ein Band mit einer Schwelle (`threshold_db = -60..0` unter `[[bus.eq]]` oder `[[input.eq]]`,
  `eq A1 2 threshold -30` im Lauf, 0 dB oder `eq A1 2 threshold off` nimmt sie weg) wirkt erst, wenn es in seinem
  eigenen Bereich laut genug ist: Unter der Schwelle ist das Band flach, darüber kommt sein Gain herein, und 12 dB über
  der Schwelle hat es ihn ganz. Ein Band mit -6 dB bei 3 kHz nimmt so nur die Stellen zurück, an denen eine Stimme dort
  scharf wird, und lässt sie sonst, wie sie ist; ein Band mit +4 dB hebt nur, was da ist, und kein Rauschen in den
  Pausen. Gehört wird vor dem Equalizer: eine Glocke hört durch einen Bandpass mit ihrer Frequenz und Breite, ein
  Kuhschwanz durch einen Tief- oder Hochpass an seiner Frequenz. Ein lauter Bass bringt ein Band bei 4 kHz deshalb nicht
  herein. Der Gain gleitet wie bei jeder anderen Änderung eines Bandes (rund 1 dB je Millisekunde), nichts springt;
  zurück geht er mit 150 ms. Ratio und Zeiten sind fest. Von außen `bus/<name>/eq/<band>/threshold` und
  `input/<n>/eq/<band>/threshold`, auch auf einem MIDI-Regler. Im Fenster steht in der Ansicht EQ unter jeder
  Kurve die Zeile DYNAMIC: ein Regler je Band für seine Schwelle (THR 1 bis 4, am oberen Ende `off`), davor, wie weit
  die dynamischen Bänder gerade drin sind (`band 3 +1.4 of +3.0 dB`). Hat ein Equalizer ein dynamisches Band, zeigt
  seine Kurve, was die Bänder in diesem Moment tun, und blass dahinter, was sie höchstens tun. Im Zustand steht dafür
  je Bus und Eingang `eq_now_db`, der Gain jedes Bandes in diesem Moment.
- **Limiter:** Jeder Bus hat hinter seinem Fader einen Limiter, von Anfang an eingeschaltet: Was den Bus verlässt, bleibt
  unter der Decke `limit_db` (Standard -0,3 dB, möglich -20 bis 0), für jedes Signal. Alle Kanäle werden gleich geregelt,
  das Stereobild bleibt. `limit_lookahead_ms` (Standard 1 ms, möglich 0 bis 5) ist die Vorschau: Er sieht eine Spitze
  so viel früher und dreht sanfter zurück, und um genau diese Zeit verlässt der Ton den Bus später. Mit 0 kommt keine
  Latenz dazu, eine Spitze trifft dann aber auf einen harten Sprung im Pegel. Unter der Decke ändert er nichts am Ton.
  `limit_on = false` schaltet ihn aus; dann begrenzt nur noch der Bus selbst hart auf Vollaussteuerung und zählt das als
  `clipped`. Szenen ändern den Limiter nicht. Im Fenster steht der Schalter **LIM** im Kanalzug des Busses, darunter unter
  dem Fader `LIM -2.5`, solange er zurückdreht; Decke und Vorschau (**CEIL**, **LOOK**) liegen auf dem Tab **EQ**. Die
  Fernbedienung im Browser hat den Schalter.
- **Regler im Fenster:** Ziehen dreht (mit Umschalt feiner), das Mausrad geht in Schritten, ein Doppelklick führt zurück
  zur Grundstellung. Frequenz und Breite eines Bandes gehen oktavweise.
- **Gemutet:** Ein gemuteter Eingang oder Bus spielt Stille, sein Puffer läuft aber weiter, damit er beim Einschalten
  ohne Versatz einsetzt. Umschalten geht auch während des Laufs (siehe 7.).
- **Mix-Minus (N-1):** Ein Bus für einen Anrufer bekommt alles außer dessen eigener Stimme: `minus = 2` am Bus nennt den
  Eingang des Anrufers (Nummer wie in Szenen). Dieser Eingang kann den Bus nie speisen: Das Profil lehnt `buses` und
  Szenen ab, die ihn dorthin legen, `route` ebenso, und die Matrix zeigt an der Kreuzung **N-1** statt eines Knopfs. Mehrere
  Anrufer: je ein Bus mit seinem `minus`.

  ```toml
  [[bus]]
  name = "Call"
  device = "CABLE Input"     # das Mikrofon, das Discord hört
  minus = 2                  # Discord ist Eingang 2

  [[input]]
  process = "Discord"
  buses = ["A1"]             # nie "Call"
  ```
- **Bus-Kompressor:** Jeder Bus hat auf seiner Summe einen Kompressor wie das SSL-Pult, nach dem EQ und vor Fader und
  Limiter: `comp = 0..10` am Bus (ein Regler wie am Eingang), `comp_mix = 0..100` mischt den trockenen Klang dazu
  (Parallelkompression: Druck ohne das Leben der Summe zu nehmen), `comp_hpf_hz = 20..500` filtert den Bass aus dem
  Steuersignal, damit er die Summe nicht pumpen lässt. Während des Laufs `comp A1 3`, `comp A1 mix 50`,
  `comp A1 hpf 120`; im Fenster in der Ansicht **EQ** (Spalte COMPRESSOR, mit der Reduktion im Kopf); von außen
  `bus/<name>/comp`, `bus/<name>/comp/mix`, `bus/<name>/comp/hpf`.
- **Mono und Seiten je Bus:** `mix` am Bus sagt, was er mit links und rechts macht: `stereo` lässt sie, wie sie sind,
  `mono` spielt (L+R)/2 auf beiden Seiten, `left` und `right` spielen eine Seite auf beiden, `swap` tauscht sie. Mono kann
  dadurch leiser werden: Was nur auf einer Seite liegt, kommt 6 dB leiser heraus, was auf beiden gleich ist, bleibt gleich
  laut. Die Stelle ist hinter EQ und Kompressoren und vor Fader und Limiter, und der Wechsel gleitet 20 ms, damit er nicht
  knackt. Während des Laufs `mix A1 mono`, im Fenster der Knopf **MONO** im Buszug und alle fünf in der Ansicht **EQ**
  oben beim Bus, von außen `bus/<name>/mix`. Ein Bus mit einem Kanal hat nichts zu mischen, bei mehr als zwei Kanälen
  betrifft es die ersten beiden.
- **Aufnahme je Bus:** `rec A1 on` nimmt auf, was der Bus spielt, `rec A1 off` beendet es, im Fenster der Knopf **REC** im
  Buszug. Solange aufgenommen wird, zeigt der Knopf rot die Länge und die Kopfzeile **REC**. Aufgenommen wird, was zum
  Gerät geht, also hinter Fader, Limiter und Verzögerung; ein stummer Bus ergibt Stille. Die Datei ist eine WAV-Datei mit
  24 Bit in der Rate des Busses, heißt nach Bus, Datum und Uhrzeit und liegt im Ordner `pult` in deiner Musik oder in
  `record_dir` (ganz oben im Profil, ein voller Pfad). Gibt es den Musikordner nicht oder ist der Ordner nicht beschreibbar,
  sagt pult das und nimmt nicht auf. Eine vorhandene Datei wird nie überschrieben. Zum Start müssen 2 GB frei sein, unter
  1 GB endet die Aufnahme von selbst mit einer Meldung in der Ansicht **Events**, und was da ist, bleibt. Ist eine Datei
  voll (4 GB, bei 48 kHz stereo gut 4 Stunden) oder kommt der Bus mit anderer Kanalzahl zurück, geht es in einer zweiten
  weiter (`… part 2.wav`). Kommt die Platte nicht nach, steht an der Stelle Stille, und pult nennt ihre Länge; der Ton
  selbst wartet nie auf die Platte. Solange der Bus kein Gerät hat, spielt er nichts, und die Aufnahme steht.
  **Jeden Eingang für sich:** `rec A1 tracks`, im Fenster ein Rechtsklick auf **REC**, schreibt statt der Summe jeden
  Eingang, der beim Start auf den Bus geht, in eine eigene Datei (`A1 <Datum> <Uhrzeit> <Eingang>.wav`), zum Nachbearbeiten.
  Die Dateien fangen gemeinsam an, laufen in der Rate des Busses und sind gleich lang, passen also in jedem Programm
  übereinander; ist ein Gerät zwischendurch weg, steht dort Stille. Aufgenommen wird jeder Eingang hinter seiner
  Eingangsstufe (Filter, Gate, Kompressor und so weiter) und vor Fader, Pan und Send, so dass sich die Mischung neu machen
  lässt. Ein stummer Eingang ist auch in seiner Datei still, ein Solo ändert nichts. Wer erst später auf den Bus geschaltet
  wird, ist nicht dabei. Ein Bus nimmt entweder die Summe oder die Eingänge auf; für beides zugleich nimmt man zwei Busse.
  Ist eine der Dateien voll, gehen alle gemeinsam in der nächsten weiter.
  Eine Aufnahme startet nur von Hand am PC: nicht beim Start, nicht aus Profil, Szene oder MIDI; die Seite auf dem Handy
  zeigt sie und kann sie beenden (`bus/<name>/rec`). Endet pult, wird die Datei sauber geschlossen, ohne Rückfrage. Wird pult
  hart beendet, auch beim Herunterfahren des PCs, ist sie trotzdem lesbar, es fehlt höchstens etwa die letzte halbe
  Sekunde.
- **Verzögerung je Bus:** `delay_ms = 0..250` hält einen Bus zurück, etwa wenn Lautsprecher und Kopfhörer dieselbe Mischung
  spielen, die Lautsprecher aber später ankommen (oder umgekehrt). Sie sitzt hinter dem Limiter, Meter und Loudness sehen
  also, was das Gerät spielt. Eine neue Verzögerung springt nicht, sie blendet in 5 ms über. Während des Laufs `delay A1 12`
  (`delay A1 off` für keine), von außen `bus/<name>/delay`, per MIDI lernbar, im Fenster die Spalte DELAY in der
  Ansicht EQ hinter dem Limiter. Die gesetzte Verzögerung steht im Zustand
  (`delay_ms`) und in `show`. Damit man sie nicht blind stellt, nennt `show` je Bus, was den Ton aufhält: `rings [1]
  20.1 ms` (was je Eingang im Ring vor dem Bus wartet), `bus 13.0 ms` (Vorschau des Limiters plus Verzögerung) und
  `device 23.4 ms` (was das Gerät als Weg vom Callback zum Ausgang meldet); im Zustand `rings`, `latency_ms` und
  `device_latency_ms`. Im Fenster steht die Summe unter dem Regler DELAY (`sum 91 ms`: der vollste Ring, der Bus und das Gerät; mit `+` hinter der Zahl, solange das Gerät seinen Teil noch nicht gemeldet hat), die Teile zeigt der Mauszeiger darauf. Der Unterschied der Summen zweier Busse ist ein erster Wert für die Verzögerung. Die Zahl des
  Geräts kommt vom Treiber, Wandler und Funkstrecken nennt er oft zu kurz: den Versatz zwischen zwei Ausgängen misst
  pult nicht selbst, er gehört am Ende von Hand bestimmt (Klatschen oder ein Klick, mit einem Mikrofon zwischen
  beiden aufgenommen).
- **Multiband-Kompressor:** Hinter dem Bus-Kompressor teilt jeder Bus seine Summe in drei Bänder, jedes mit eigenem
  Kompressor und einem Regler: `mb_low`, `mb_mid`, `mb_high = 0..10` am Bus (0 = aus). Ein lauter Bass drückt dann nicht
  mehr die Stimmen mit herunter, wie es ein Kompressor über die ganze Summe tut. `mb_low_hz = 60..1000` (Standard 200)
  und `mb_high_hz = 1000..10000` (Standard 2000) sind die Trennfrequenzen. Die Weichen sind Linkwitz-Riley vierter
  Ordnung, die Bänder ergeben zusammen wieder einen flachen Frequenzgang; stehen alle drei Regler auf 0, läuft er gar
  nicht mit. Während des Laufs `mb A1 low 4`, `mb A1 mid off`, `mb A1 split low 150`, `mb A1 split high 3000`; im
  Fenster in der Ansicht **EQ** die Spalte MULTIBAND (LOW, X LO, MID, X HI, HIGH, mit der größten Reduktion im Kopf);
  von außen `bus/<name>/mb/low|mid|high` und `bus/<name>/mb/xlow|xhigh`.
- **Loudness:** Jeder Bus wird nach EBU R128 / ITU-R BS.1770 gemessen (Momentary, Short-Term, Integrated, Range, True
  Peak), auf einem eigenen Thread. Unter dem Bus-Fader steht die Short-Term-Loudness (`-14.1 LUFS`), wenn weder Clipping
  noch der Limiter etwas zu melden haben; alle Werte stehen im Zustand (`docs/CONTROL.md`). Für Streaming-Plattformen
  zählt die Integrated Loudness, meist um -14 LUFS.
- **Monitor-Bus:** `monitor = true` an einem Bus macht ihn zum Abhör-Bus. Solo wirkt dann nur dort; ein Gesprächs- oder
  Stream-Bus hört weiter alle Quellen, auch während man auf dem Kopfhörer eine Quelle allein abhört. Ohne Monitor-Bus
  wirkt Solo wie bisher auf allen Bussen. Während des Laufs `monitor B1 on|off`, im Fenster der Schalter **MON** am Bus,
  von außen `bus/<name>/monitor`.
- **PFL/AFL:** Solo auf einem Monitor-Bus hört wahlweise nach dem Fader (AFL, der Standard: der solote Eingang klingt,
  wie Fader, Mute und Send ihn einstellen) oder davor (PFL): Dann ist ein soloter Eingang dort mit vollem Pegel zu
  hören, egal wie sein Fader steht, ob er gemutet ist, wie sein Send steht und ob er überhaupt auf den Monitor-Bus
  geroutet ist. So lässt sich eine Quelle prüfen, bevor sie auf Sendung geht. PFL wirkt nur auf Monitor-Bussen, nie auf
  einem Bus, der nach außen geht. `pfl = true` oben im Profil, während des Laufs `pfl on|off`, im Fenster der Schalter
  **SOLO PFL/AFL** in der Kopfzeile (sobald es einen Monitor-Bus gibt), von außen `pfl`.
- **Dim:** Jeder Bus hat einen Dim-Schalter, der ihn um seinen Dim-Pegel leiser macht (`dim_db = 0..60` am Bus, Standard
  20 dB), ohne den Fader zu bewegen: `dim A1 on|off`, `dim A1 12` setzt den Pegel, im Fenster der Schalter **DIM** neben
  MUTE, von außen `bus/<name>/dim` und `bus/<name>/dim/level`. Der Schalter selbst steht nicht im Profil, eine Route
  beginnt ungedimmt. Die Absenkung gleitet in 50 ms.
- **Talkback:** `talkback = true` macht einen Eingang zum Talkback-Mikrofon: Er ist auf seinen Bussen still, bis jemand
  spricht. `talk on` öffnet alle Talkback-Mikrofone und dimmt zugleich jeden Monitor-Bus um dessen Dim-Pegel, damit der
  Lautsprecher nicht ins Mikrofon zurückkommt; `talk off` beendet beides. Der eigene Mute des Mikrofons zählt weiter.
  Typisch: das Mikrofon nur auf den Kopfhörer-Bus der Musiker routen. Während des Laufs `talkback 3 on|off`, im Fenster
  trägt der Zug eines Talkback-Mikrofons den Knopf **TB** (an der Stelle von AM), von außen `input/<n>/talkback` und
  `talk`; `learn talk` legt ihn auf eine Taste des MIDI-Controllers.
- **Sends (Pegel je Kreuzung):** Jeder Bus bekommt von jedem Eingang einen eigenen Pegel, wie die Aux-Wege großer Pulte:
  `sends = [{ bus = "B1", gain_db = -6, pre = true }]` am Eingang, nur für die Busse, die vom Standard (0 dB, nach dem
  Fader) abweichen. Nach dem Fader (`post`) wirkt der Eingangs-Fader zusätzlich; vor dem Fader (`pre = true`) bleibt der
  Pegel, wenn der Fader sich bewegt. Mute und Solo wirken auf beide. Während des Laufs: `send 2 B1 -6`,
  `send 2 B1 pre`, im Fenster in der Matrix (Drehregler und **PRE** an jeder geschalteten Kreuzung), von außen über
  `send/<n>/<bus>` und `sendpre/<n>/<bus>`, per MIDI mit `learn send/2/B1`. Szenen setzen Sends genauso
  (`sends = [...]` in `[[scene.input]]`); was eine Szene nicht nennt, bleibt.

  Vorlage Kopfhörer gegen Gespräch: Das Mikrofon geht auf `A1` (Stream) und `B1` (eigener Kopfhörer). Auf `B1` vor dem
  Fader, etwas leiser, damit man sich hört, auch wenn man sich im Stream herunterzieht:

  ```toml
  [[input]]
  device = "Mikrofon"
  buses = ["A1", "B1"]
  sends = [{ bus = "B1", gain_db = -10, pre = true }]

  [[input]]
  process = "Discord"
  buses = ["A1", "B1"]
  sends = [{ bus = "A1", gain_db = -4 }]   # das Gespräch im Stream etwas unter der eigenen Stimme
  ```
- **VCA-Gruppen:** `[[vca]]` legt einen Fader über mehrere Eingänge und Busse, siehe unten.
- **Szenen:** `[[scene]]` benennt einen Zustand des Mischpults, siehe unten.
- **Ereignisse:** `[[event]]` sagt, was von selbst passiert, wenn ein Gerät oder Programm kommt oder geht, siehe unten.
- **Tippfehler:** Unbekannte Schlüssel, Werte außerhalb der Bereiche und Busse, die es nicht gibt, sind Fehler mit
  Zeilenangabe; pult startet dann nicht.

`--profile` lässt sich nicht mit `--from`, `--to`, `--latency-ms` oder `--input-latency-ms` kombinieren.

### VCA-Gruppen

Eine VCA ist ein Fader über mehrere Züge, ohne selbst Ton zu führen: Zieht man sie um 6 dB herunter, spielen alle ihre
Mitglieder 6 dB leiser, und ihre eigenen Fader bleiben stehen.

```toml
[[vca]]
name = "Band"
inputs = [1, 2]              # Nummern der Eingänge, wie in input/2/gain
buses = ["B1"]               # Namen der Busse; eine der beiden Listen reicht
gain_db = 0                  # optional, -96 bis 24
mute = false                 # optional
```

- **Pegel:** Ein Zug spielt mit seinem eigenen Fader plus der Summe seiner VCAs in dB; er darf in mehreren sein. Begrenzt
  wird erst die Summe, auf -96 bis 24 dB. Steht der eigene Fader oder eine der VCAs ganz unten (-96), bleibt der Zug
  still, egal was die anderen sagen.
- **Mute:** Eine stumme VCA macht ihre Mitglieder stumm, stellt aber deren eigenen Mute nicht um: Danach ist nur wieder
  zu hören, wer nicht selbst stumm ist. `show` nennt den Grund (`muted by vca Band`), und `unmute` sagt es dazu, wenn
  ein Zug wegen einer VCA still bleibt.
- **Sends:** Was nach dem Fader abgeht, geht mit; ein Send mit `pre = true` behält seinen Pegel. Ein Mute der VCA wirkt
  auf Sends wie der des Zugs selbst. Solo vor dem Fader (`pfl`) hört den Zug ohne seine VCAs, Dim zieht am Bus zusätzlich
  ab.
- **Fenster und Fernbedienung:** Jede VCA hat einen eigenen Zug mit Fader, Mute und **Safe** (siehe Recall-Safe bei den
  Szenen); im Fenster steht er links neben den Bussen, bei wenig Breite vor den Eingängen. **Spill** zeigt nur noch die
  Mitglieder dieser VCA, ein zweiter Klick wieder alle. Das ist reine Anzeige in genau diesem Fenster oder Browser-Tab, am
  Ton ändert es nichts. Schweigt ein Zug wegen einer VCA, steht ihr Name rot unter seinem Fader, in der Fernbedienung
  „Muted by VCA …“ unter seinem Namen, und beides am Mute-Knopf, wenn der Mauszeiger darauf steht.
- **Mitglieder** stehen im Profil und ändern sich im Lauf nicht. Eine VCA enthält keine anderen VCAs. Ein Eingang oder
  Bus, den es nicht gibt, ein doppelter Name und eine VCA ohne Mitglieder sind Fehler mit Zeilenangabe.

Bedient wird sie mit `vca band -6`, `vca band mute` und `vca band unmute` (Groß- und Kleinschreibung zählen nicht), von
außen und vom MIDI-Controller über `vca/Band/gain` und `vca/Band/mute`. `save` schreibt ihren Stand ins Profil.

### Szenen

Eine Szene ändert nur Werte und öffnet kein Gerät neu, also gibt es beim Wechsel keinen Aussetzer. Sie nennt nur, was
abweicht; alles andere bleibt, wie es gerade ist.

```toml
[[scene]]
name = "abend"
blend_ms = 500               # optional, wie lange der Wechsel dauert, höchstens 60000

[[scene.input]]
input = 2                    # der zweite [[input]], wie in input/2/gain
gain_db = -12                # außerdem pan, mute, gate, comp und buses = ["A1", "A2"]

[[scene.vca]]
vca = "Band"
gain_db = -6                 # außerdem mute

[[scene.bus]]
bus = "A1"
mute = false                 # außerdem gain_db, eq_on und mix

[[scene.bus.eq]]             # ein Band des EQ dieses Busses
band = 2
gain_db = 3                  # außerdem kind, freq_hz und q
```

Eine Szene kann auch eigene Werte von Gate und Kompressor bringen, mit denselben Schlüsseln wie ein Eingang
(`gate_threshold_db`, `comp_ratio` …). Was sie davon nicht nennt, kommt vom Regler, den die Szene nennt, sonst von den
Startwerten: So bringt sie immer dasselbe, egal was vorher eingestellt war. Eine Szene, die nur den Regler nennt, ersetzt
eigene Werte.

Gate, Kompressor und die Bänder des EQ gehen dabei in ihrer eigenen Zeit, nicht in der von `blend_ms`. Die Schlüssel eines
Busses (`gain_db`, `mute`, `eq_on`, `mix`) stehen vor seinem ersten `[[bus.eq]]` bzw. `[[scene.bus.eq]]`: Dahinter gehören sie in
TOML schon zum Band.

Gewechselt wird mit `scene abend` (Groß- und Kleinschreibung zählen nicht), im Fenster über das Menü **Scene** oder von
außen ([`CONTROL.md`](CONTROL.md)). Wer danach speichert, speichert die Werte der Szene als Stand des Profils; die Szenen
selbst und ihre Kommentare bleiben unberührt. Solo gehört nicht dazu.

**Recall-Safe:** `recall_safe = true` an einem Eingang, einem Bus oder einer VCA nimmt ihn von allen Szenen aus, etwa das
Mikrofon, das im Lauf von Hand geführt wird. Umschalten im Lauf geht mit `safe mikro on` und `safe mikro off`, bei einer VCA
mit `vca band safe on`; die Fernbedienung hat den Knopf **Safe** an jedem Zug, das Fenster an den VCAs und zeigt bei
geschützten Eingängen und Bussen `SAFE` unter dem Namen. Von Hand bleibt der Zug bedienbar. Die Szene sagt in ihrer Antwort, wen sie ausgelassen hat:

```
> scene abend
  scene abend over 500 ms
  left alone, recall safe: [2] Mikrofon
  recall safe, but still following vca Band: [2] Mikrofon
```

Die letzte Zeile ist wichtig: Geschützt sind die eigenen Einstellungen eines Zugs. Bewegt die Szene eine VCA, in der er
Mitglied ist, wird er trotzdem mit ihr lauter, leiser oder stumm. Soll auch das nicht sein, mach die VCA selbst
recall-safe.

### Ereignisse

Ein Ereignis tut etwas von selbst, ohne dass jemand davor sitzt: Das Mikrofon fällt aus, und pult wechselt zu einer Szene;
das Spiel startet, und die Musik wird leiser. Ohne `events_on = true` oben im Profil passiert nichts davon.

```toml
events_on = true             # oben im Profil, vor der ersten Tabelle; Standard false

[[event]]
when = "device_lost"         # oder device_back, program_start, program_end
of = 1                       # optional: Nummer des Eingangs oder Name eines Busses ("A1")
scene = "abend"              # entweder eine Szene ...

[[event]]
when = "program_start"
of = 2                       # ein Eingang mit process = "..."
target = "input/1"           # ... oder eine Einstellung eines Ziels: "input/1", "bus/A1", "vca/Band"
gain_db = -12                # entweder gain_db oder mute = true bzw. false
ramp_ms = 500                # optional, nur mit gain_db
```

- **Auslöser:** `device_lost` und `device_back` gelten für die Geräte von Eingängen und Bussen, `program_start` und
  `program_end` für Programme, die im Profil als Eingang stehen. Ohne `of` zählt jedes Gerät bzw. jedes Programm. Ein Bus,
  der auf seinem Ersatzgerät weiterspielt, hat sein eigenes Gerät verloren. Was beim Start der Route schon fehlt, löst
  nichts aus, erst sein Kommen.
- **Aktionen:** genau eine je Ereignis, und nur Szene, Mute oder Gain; mehrere Ereignisse mit demselben Auslöser laufen in
  der Reihenfolge des Profils. Alles andere, auch Speichern, Beenden und Programme starten, lehnt pult schon beim Laden ab.
- **Zurück geht nichts von selbst:** Soll der alte Stand wiederkommen, nennt ihn ein zweites Ereignis (`device_back`,
  `program_end`).
- **Wackelkontakt:** Die erste Änderung wirkt sofort. Kommt oder geht dasselbe Gerät danach innerhalb von 5 Sekunden wieder,
  wartet pult, bis es 5 Sekunden lang gleich bleibt, und handelt dann nur, wenn der Stand ein anderer ist als zuletzt.
- **Verlauf:** Jede Aktion steht mit ihrem Auslöser da: `event: [1] Mikrofon is gone -> scene abend over 500 ms`.
- **Schalter:** im Lauf `events on` und `events off`, im Fenster **AUTO** in der Kopfzeile (nur, wenn das Profil Ereignisse
  hat), von außen und vom MIDI-Controller `events`. Was geschah, solange sie aus waren, wird nicht nachgeholt. `save`
  schreibt die Stellung ins Profil.

## 6. Ton einzelner Programme

Statt eines Geräts kann ein Eingang der Ton eines laufenden Programms sein (Prozess-Loopback, ab Windows 10 Version
2004; Microsofts Doku nennt Build 20348, OBS nutzt dieselbe Aufnahme ab 2004, geprüft ist es hier nur auf Windows 11). So lässt sich etwa Musik getrennt vom Spiel regeln oder nur ein Programm auf einen zweiten Bus legen.

```
pult programs
pult run --from app:Spotify --from "CABLE Output" --to Focusrite
```

Im Profil steht dafür `process` statt `device`:

```toml
[[input]]
process = "Spotify"        # eindeutiger Teil des Programmnamens (Spotify.exe)
buses = ["A2"]
```

- `pult programs` listet die Namen aller laufenden Programme. Wie bei Geräten reicht ein eindeutiger Teil, Groß- und
  Kleinschreibung zählen nicht; passt der Teil auf mehrere Programme, lehnt pult ab und nennt sie.
- **Muster:** Mit `*` (beliebig viele Zeichen) oder `?` (genau ein Zeichen) ist der Name ein Muster für den ganzen
  Programmnamen, mit oder ohne `.exe`: `process = "discord*"` nimmt Discord, DiscordPTB oder DiscordCanary,
  `--from "app:*spotify*"` jedes Programm mit Spotify im Namen. In der Kommandozeile das Muster in Anführungszeichen
  setzen, sonst ersetzt die Shell den Stern.
- **Mehrere Treffer eines Musters:** pult nimmt das Programm, das der Eingang zuletzt hatte, solange es läuft; sonst
  das erste passende in alphabetischer Reihenfolge. Beendet sich ein Programm, sucht pult nach dem Muster neu: Ein neu
  gestartetes Programm, das passt, landet so von selbst wieder auf seinem Eingang.
- Mitgenommen wird das Programm samt seiner Unterprozesse; bei einem Browser also alle Tabs. Laufen mehrere getrennte
  Programme gleichen Namens, nimmt pult das erste.
- Windows liefert den Ton als Stereo in der Abtastrate des ersten Busses, auf den das Programm geht; welche Rate das
  Programm selbst nutzt, spielt keine Rolle.
- Spielt das Programm nichts, zeigt pult Stille (`-inf dB`), ohne Aussetzer.
- Beendet sich das Programm, meldet pult das wie ein abgestecktes Gerät; startet es wieder, wird es aufgenommen.
- **Doppelt hören vermeiden:** pult nimmt den Ton ab, das Programm spielt ihn aber weiter auf sein eigenes Ausgabegerät.
  Spielt es ins Kabel und geht `CABLE Output` ebenfalls über pult, kommt es doppelt. pult kann das Programm nicht selbst
  unhörbar machen; gib ihm in Windows ein Ausgabegerät, das du nicht hörst:
  1. Lass das Programm Ton spielen, dann steht es in der Liste.
  2. Öffne *Einstellungen > System > Sound > Lautstärkemixer*.
  3. Klapp unter *Apps* das Programm auf und wähle bei *Ausgabegerät* eines, an dem nichts hängt, etwa ein
     virtuelles Kabel, das pult nicht als Eingang nutzt.
  4. Zeigt der Eingang in pult danach keinen Pegel, starte das Programm neu.

  Schalte das Programm im Lautstärkemixer **nicht stumm**: dann bekommt auch pult nur Stille. Zurück geht es am selben
  Ort mit dem Ausgabegerät *Standard*. Im Fenster steht die Kurzfassung, wenn du mit der Maus auf `APP` unter dem Namen
  des Eingangs zeigst.

## 7. Während des Laufs regeln

Unter der Statuszeile steht eine Eingabezeile (`> `). Dort nimmt pult Befehle an, die Meldungen erscheinen darüber:

```
> gain A1 -6
  A1: gain -6.0 dB
> mute 2
  [2] Analogue 1 + 2 (2- Focusrite USB Audio): muted
> gain 1 -12 over 2000
  [1] CABLE Output (VB-Audio Virtual Cable): gain -12.0 dB over 2000 ms
> scene abend
  scene abend over 500 ms
> save abend.toml
  saved the current state to abend.toml
```

| Befehl | Wirkung |
|---|---|
| `gain <Ziel> <dB> [over <ms>]` | Gain eines Eingangs oder Busses setzen, -96 bis 24 dB, auf Wunsch in so vielen Millisekunden (höchstens 60000) |
| `mute <Ziel>`, `unmute <Ziel>` | stumm schalten, wieder einschalten; die Statuszeile zeigt dann `muted` |
| `solo <Eingang>`, `unsolo <Eingang>` | nur die Eingänge mit Solo hören, Solo wieder lösen. Es wird nicht gespeichert |
| `pan <Eingang> <-1..1> [over <ms>]` | Panorama (Mono-Eingang) bzw. Balance (Stereo-Eingang) |
| `gate <Eingang> <0..10>`, `comp <Eingang> <0..10>` | Gate bzw. Kompressor eines Eingangs einstellen (siehe 5.); `0` oder `off` schaltet aus |
| `gate <Eingang> threshold\|range\|attack\|hold\|release <Wert>`, `comp <Eingang> threshold\|ratio\|attack\|release\|makeup <Wert>` | ein Einzelwert neben dem Regler (siehe 5.), bis der Regler wieder gedreht wird |
| `eq <Bus> on`, `eq <Bus> off` | den EQ eines Busses ein- oder ausschalten; die Bänder bleiben eingestellt |
| `eq <Bus> <Band> gain <dB>`, `… freq <Hz>`, `… q <Breite>`, `… kind low\|bell\|high` | eine Einstellung eines der vier Bänder (siehe 5.), zum Beispiel `eq A1 2 gain 6` |
| `route <Eingang> <Bus>`, `unroute <Eingang> <Bus>` | einen Eingang zusätzlich auf einen Bus legen, von ihm nehmen; der letzte Bus eines Eingangs bleibt (dafür `mute`) |
| `vca <Name> <dB> [over <ms>]`, `vca <Name> mute`, `vca <Name> unmute` | Fader bzw. Mute einer VCA-Gruppe des Profils (siehe 5.) |
| `safe <Ziel> on`, `safe <Ziel> off`, `vca <Name> safe on` | recall-safe: Szenen lassen den Zug bzw. die VCA aus (siehe 5.) |
| `scene <Name>`, `scenes` | zu einer Szene des Profils wechseln (siehe 5.), die Szenen auflisten |
| `events on`, `events off` | die Ereignisse des Profils handeln lassen oder nicht (siehe 5.) |
| `limit <Bus> on`, `limit <Bus> off` | den Limiter eines Busses ein- oder ausschalten |
| `limit <Bus> <dB>`, `limit <Bus> look <ms>` | seine Decke (`limit A1 -3`) und seine Vorschau (`limit A1 look 2`, siehe 5.) |
| `delay <Bus> <ms>`, `delay <Bus> off` | die Verzögerung eines Busses, 0 bis 250 ms (an einem Eingang die des Kanalzugs) |
| `show` | alle Eingänge und Busse mit Gain, Pan, Gate, Kompressor, EQ, Limiter und Mute; der Limiter nur, wenn er vom Standard abweicht |
| `save <Datei>` | den aktuellen Stand als Profil schreiben, später mit `--profile` laden. Ein Profil mit denselben Bussen und Eingängen behält seine Kommentare und Reihenfolge, nur geänderte Werte werden ersetzt; jede andere Datei wird überschrieben |
| `help` | die Befehle |
| `quit`, Enter auf leerer Zeile, Strg+C | beenden |

- **Ziel:** ein Eingang über seine Nummer (`1`) oder einen eindeutigen Teil seines Namens oder Labels (`cable`), ein Bus
  über seinen Namen (`A1`) oder einen eindeutigen Teil seines Labels (`boxen`). Passt etwas auf mehreres, auch auf einen
  Eingang und einen Bus zugleich, lehnt pult ab und nennt die Treffer. Groß- und Kleinschreibung zählen nicht.
- **Bedienen:** Pfeil hoch und runter holen frühere Befehle zurück, Esc leert die Zeile.
- **Ohne Knacken:** Keine Änderung springt. Gain, Pan, Mute und Solo gleiten mindestens 5 ms, ein Eingang blendet beim
  Ein- und Ausrouten aus bzw. ein. Gate und Kompressor gehen beim Ausschalten in ihrer eigenen Zeit zurück. Ein Band des EQ
  gleitet im Gain, wandert in Frequenz und Breite und wechselt seine Art über die flache Stellung. Anzeigen und `show` nennen schon das Ziel, der Ton folgt in der angegebenen Zeit. Geht
  ein Eingang neu auf einen Bus (oder spielt er nach einem Aussetzer wieder), blendet er nach dem Füllen seines Puffers
  in 5 ms ein; rund 2 s später gleicht pult einmalig seinen
  Versatz aus, was bei einem größeren Versatz leise zu hören sein kann.
- **Von außen:** Andere Programme auf diesem Rechner können eine laufende Route lesen und steuern, siehe
  [`CONTROL.md`](CONTROL.md). Was sie ändern, steht als `remote: …` über der Eingabezeile.
- **Gespeichert** wird nur mit `save`; beim nächsten Start gilt wieder das Profil bzw. die Kommandozeile. Ein mit
  `--from`/`--to` gestarteter Lauf lässt sich so in ein Profil verwandeln.
- Läuft pult nicht in einer Konsole (Eingabe aus einer Datei oder Pipe), ist jede Zeile ein Befehl, eine leere beendet.

## 8. Von außen steuern: `pult <Befehl>`

Läuft eine Route (`pult run` oder das Fenster), wirken dieselben Wörter wie in der Eingabezeile auch aus jedem anderen
Terminal, aus Skripten und aus dem Editor:

```
pult mute mikro
pult gain A1 -6 over 500
pult scene abend
pult show
```

| Befehl | Wirkung |
|---|---|
| `pult gain`, `mute`, `unmute`, `solo`, `unsolo`, `pan`, `gate`, `comp`, `eq`, `limit`, `route`, `unroute`, `send`, `vca`, `safe`, `scene` | wie in der Eingabezeile (siehe 7.) |
| `pult scenes` | die Szenen, je eine Zeile |
| `pult show` | Eingänge, Busse, VCAs und Szenen; `pult show --json` den ganzen Zustand für Programme |
| `pult save` | in das Profil speichern, aus dem die Route kam; eine andere Datei geht von außen nicht |
| `pult open` | die Fernbedienung im Browser öffnen, `pult open --print` nennt nur den Link |
| `pult stop` | die Route beenden, wie Enter in ihr oder Beenden im Fenster; läuft keine, ist das kein Fehler |
| `pult start` | das Fenster starten, außer es läuft schon eine Route; `pult start --open` zeigt danach die Fernbedienung |

- **Nur in der Eingabezeile:** `polarity`, `hpf`, `lpf`, `delay`, `width`, `duck`, `sidechain`, `deess`, `mb`, `mix`, `rec`, `dim`, `talkback`, `talk`, `pfl`, `events`, `monitor` und `automix` nimmt `pult <Befehl>` nicht an.
- **Eingänge** findet pult über die Nummer, einen eindeutigen Teil des Namens oder des Labels. Anführungszeichen sind
  nicht nötig: `pult mute Analogue 1` und `pult mute "Analogue 1"` meinen dasselbe.
- **Ende:** 0 hat geklappt; 1 kein pult läuft oder es hat abgelehnt; 2 die Wörter passen nicht. Der Grund steht auf stderr.
- **Dauer:** Eine Änderung wirkt mit der nächsten Runde der Route, bei `pult run` nach höchstens 200 ms.
- **Sitzung:** pult merkt sich die Anmeldung in `%APPDATA%\pult\cli`, nur für deinen Benutzer lesbar, und löscht sie am
  Ende des Laufs.

### Die Fernbedienung im Browser

`pult open` zeigt eine kleine Seite: Pegel, Gain, Mute, VCA-Gruppen, Szenen und welche Route läuft, in Hell und Dunkel, auch schmal. Sie
ist eine Fernbedienung, kein zweites Pult; was angezeigt wird, kommt immer von pult. Der Link gilt einmal und 60 Sekunden,
die Anmeldung danach nur für diesen Tab, bis die Route endet. Nach dem Ende der Route verlangt die Seite einen neuen Link
(`pult open`). Sie hört nur auf `127.0.0.1` und lädt nichts von anderswo.

**Auf einem Touch-Gerät** zeigt jeder Kanalzug Pegel, Fader und Mute; Gate, Comp, EQ, LIM und Safe öffnet **More**.

- **Fader:** Waagerecht ziehen, von irgendwo auf der Bahn. Der Wert geht von dort weiter, wo er steht; Antippen ändert
  nichts, senkrecht wischen scrollt die Seite. Beim Ziehen hörst du die Änderung gleich, der letzte Wert gilt.
- **Verbindung weg:** Unten steht groß „Not connected“. Der Mischer bleibt, wie er ist, der Fader springt auf den Stand,
  den pult zuletzt gemeldet hat, und nichts wird später nachgeschickt. Nach der Rückkehr fasst du den Fader neu an.
- **Bildschirm:** Er bleibt an, solange die Seite zu sehen und verbunden ist, wenn der Browser das kann.
- **Vom Handy aus:** pult ist nicht im Netz erreichbar. Über USB: `adb reverse tcp:17619 tcp:17619`, dann den Link aus
  `pult open --print` innerhalb von 60 Sekunden im Browser des Handys öffnen.

### Aus dem Hub

In `hub-desktop` ist pult eine Kachel: Sie startet das Fenster mit dem zuletzt geöffneten Profil, zeigt die Fernbedienung,
zeigt, ob eine Route läuft, und beendet sie. Dafür müssen `pult.exe` und `pult-app.exe` nebeneinander liegen, wie
`pult.exe install` sie ablegt.

### Ein MIDI-Controller

Regler und Tasten eines Controllers steuern pult, gelernt auf dieselben Adressen wie überall:

```
pult learn input/1/gain
pult learn bus/A1/mute
pult learn scene/abend
```

Nach `pult learn` wartet pult bis zu 30 Sekunden auf die nächste Bewegung am Gerät und bindet sie; das geht auch als `learn …` in
der Eingabezeile von `pult run`. Eine Taste kann Mute, Solo, Matrix und Szenen schalten, auch die Schalter von EQ und Limiter (`bus/A1/eq`, `bus/A1/limit`), aber keinen Pegel setzen. Regler gehen auch auf Decke und Vorschau des Limiters (`bus/A1/limit/ceiling`, `bus/A1/limit/lookahead`). Solange eine
Route läuft, leuchten die gebundenen Tasten: Mute rot, Solo gelb, Matrix grün, Szenen gelb. Beim Beenden gehen sie aus.

| Befehl | Wirkung |
|---|---|
| `pult learn <Adresse>` | die nächste Bewegung bindet sie; ein Regler verlässt dabei seine alte Adresse |
| `pult unlearn <Adresse>` | die Bindung lösen |
| `pult midi` | das Gerät und was gebunden ist |
| `pult midi devices` | die MIDI-Anschlüsse dieses Rechners, auch ohne laufendes pult |
| `pult midi listen [Sekunden]` | zeigen, was die Anschlüsse senden; dafür darf kein pult sie offen halten |

- **Endlos-Regler und Fader:** Ein Endlos-Regler geht von dort weiter, wo der Wert gerade steht; auf dem APC Key 25 mk2 ist der ganze Weg gut eine langsame Umdrehung. Ein Fader oder Regler mit Anschlägen
  wirkt erst, wenn er den aktuellen Wert erreicht hat (`… waits until it reaches the value`): Ohne Motor stünde er nach einer
  Szene woanders, und die erste Berührung wäre ein Sprung in der Lautstärke. pult erkennt die Art an der ersten Bewegung; irrt es
  sich, ändert `relative = true` oder `false` in der Datei das.
- **Belegung:** `%APPDATA%\pult\midi.toml`. pult schreibt sie beim Lernen neu, Kommentare darin bleiben nicht. Eine Datei, die sich
  nicht lesen lässt, bleibt unberührt, und MIDI bleibt aus, bis sie repariert ist. `pult learn` und `pult midi` sagen das; was genau
  nicht stimmt, meldet das laufende pult beim Start.
- **Anschluss:** Ohne Belegung öffnet pult keinen MIDI-Anschluss. Ob ein anderes Programm ihn zugleich nutzen kann, hängt vom Treiber
  ab; ein zweites Programm, das dieselben Tasten beleuchtet, überschreibt aber die Farben von pult. Geräte lassen
  sich ab- und anstecken, pult findet sie nach wenigen Sekunden wieder und leuchtet neu. MIDI läuft nie in den Audio-Callbacks.
- **Farben** sind für die APC-Reihe hinterlegt (APC mini, die mk2-Geräte wie der APC Key 25 mk2); andere Geräte bekommen den Wert 127.

### In Neovim

Mit `my.nvim` gibt es dieselben Wörter als `:My pult` (`:My pult scene abend`), mit Vervollständigung von Befehlen, Szenen,
Eingängen und Bussen; einen Namen aus mehreren Wörtern vervollständigt es Wort für Wort. `pult` muss dafür im `PATH` liegen (der Installer trägt es ein, `-NoPath` lässt es aus, siehe README), oder `vim.g.pult_exe` nennt das Programm.

## 9. Beim Anmelden starten

**Options** im Fenster (in der Kopfzeile, ohne offenes Profil auf dem Startbildschirm) hat zwei Häkchen:

- **Start with Windows** (auf Linux und macOS **Start on login**): pult startet, sobald du dich anmeldest. Standard: aus.
  Dasselbe Häkchen steht im Tray-Menü.
- **Start in the background**: Dann läuft das zuletzt geöffnete Profil, und das Fenster bleibt im Tray. Ohne dieses Häkchen
  öffnet sich das Fenster. Es wirkt nur, solange das erste an ist.

Windows merkt sich das als Wert `pult` unter `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`: `"…\pult-app.exe" --tray`
für den Hintergrund, `"…\pult-app.exe"` für das offene Fenster. Was dort steht, gilt: pult liest es bei jedem Start. Ein
Update behält deine Wahl, eine Deinstallation nimmt den Wert mit.

## Fehlermeldungen

Aus einem Terminal gestartet, schreibt das Fenster seine Meldungen dorthin. Aus dem Startmenü oder mit der Anmeldung
gestartet, zeigt es unter Windows einen Fehler, der den Start beendet, in einem Meldungsfenster.

| Meldung | Ursache und Abhilfe |
|---|---|
| `no device matches "…"` | Name falsch geschrieben oder Gerät nicht angesteckt: `pult devices` |
| `"…" matches several devices: …` | einen längeren, eindeutigen Teil des Namens nehmen |
| `… came back at 44100 Hz instead of 48000 Hz` | ein verlorenes Gerät kam mit anderer Rate zurück: Rate zurückstellen oder pult neu starten |
| `… uses the sample format …` | das Gerät meldet im Shared Mode kein 32-Bit-Float; anderes Gerät oder Treiber |
| `… is there but does not open yet: …` | ein verlorenes Gerät ist wieder da, passt aber nicht (Abtastrate, Format); pult versucht es weiter |
| `… came back with … channels instead of …` | ein Eingang kam mit anderer Kanalzahl zurück; pult neu starten |
| `buses … both play on …` | zwei Busse eines Profils nennen dasselbe Ausgangsgerät |
| `… feeds bus "…", which is not defined` | im Profil fehlt ein `[[bus]]` mit diesem Namen, oder er ist anders geschrieben |
| `unknown field …` | Tippfehler im Profil; die Meldung nennt Zeile und erlaubte Schlüssel |
| `note: another pult run is active…`, `note: the pult window is open…` | beim Start: Ein anderer `pult run` oder das Fenster läuft schon. Der Lauf startet trotzdem; auf denselben Geräten hört man beide doppelt |
| `… waits until it reaches the value of …` | ein Fader wirkt erst, wenn er den aktuellen Wert erreicht hat, siehe „Ein MIDI-Controller“ |
| `no pult is running; …` | `pult <Befehl>` ohne laufende Route: erst `pult run` oder das Fenster starten |
| `note: no control interface: …` | die Steuerschnittstelle läuft nicht, meist weil ein anderer pult sie hat; der Ton läuft trotzdem |
| `not done: …` | ein Befehl während des Laufs passte nicht (Tippfehler, Wert außerhalb des Bereichs); nichts wurde geändert |
| `no running program matches "…"` | das Programm läuft nicht oder heißt anders: `pult programs` |
| `the window did not open: …` | die Grafikausgabe ließ sich nicht starten: Grafiktreiber aktualisieren; `pult run` läuft auch ohne Fenster |
| `capturing …: …` | Windows hat die Aufnahme des Programms abgelehnt (älter als Windows 10 2004, oder ein Windows 10, das sie erst ab Build 20348 kennt?) |

Exit-Codes: 0 fertig, 1 Fehler beim Öffnen oder im Lauf, 2 falscher Aufruf.
