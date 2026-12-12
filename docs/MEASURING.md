# Messen unter Windows

So misst Michel Startzeit, CPU-Zeit und Private Bytes der ausgelieferten App, mit **demselben
Verfahren** wie die Messungen in `CHANGELOG.md` („Welle 3", „Spiel-Last des Haustiers"): Prozessbaum
über 60 s, CPU-Zeit als Delta, Renderer getrennt, Werte zwei-/dreimal messen und den Median nennen.
Damit bleiben alte und neue Zahlen vergleichbar.

Alles läuft in einer **erhöhten PowerShell** auf dem Rechner, auf dem gespielt wird. Vor jedem Lauf:
`node --version` und den Build-Hash notieren (`sha256sum %OUT%\lol-companion.exe`), sonst sind zwei
Zahlenreihen nicht zuzuordnen.

## 0. Vorbereitung

```powershell
$OUT = "$env:USERPROFILE\Desktop\Companion\%OUT%"     # oder wo %OUT% liegt
$App = "$OUT\lol-companion.exe"
(Get-FileHash $App -Algorithm SHA256).Hash            # im Bericht nennen
```

Die App aus `%OUT%` starten, **nicht** aus `target\` — nur die Release-Exe trägt den Build, den
Michel später ausliefert.

## 1. Startzeit bis zum ersten Frame

Zwei Größen, beide nennen:

**a) Prozessstart bis Fenster sichtbar** (grob, per Stopwatch):

```powershell
$sw = [Diagnostics.Stopwatch]::StartNew()
Start-Process $App
while (-not (Get-Process lol-companion -ErrorAction SilentlyContinue |
             Where-Object MainWindowHandle -ne 0)) { Start-Sleep -Milliseconds 5 }
$sw.Elapsed.TotalMilliseconds
```

Drei Läufe, Median. Zwischen den Läufen die App beenden (Tray → Beenden) und 5 s warten.

**b) Bis zum ersten gezeichneten Frame** (fein, aus der App): die App loggt ihren Boot; im
Entwicklerlauf steht `dev: build done` bzw. beim Release der Boot-Eintrag im Log/ETW-Trace. Wenn
kein Log vorliegt, gilt (a) als Zahl und (b) wird als „nicht gemessen" gemeldet — nichts erfinden.

## 2. Leerlauf: CPU-Zeit und Private Bytes

60 s im Dashboard, ohne Spiel, ohne Client:

```powershell
# Only this run counts: the app's PID and its descendants. A stale Companion
# from an earlier start would otherwise inflate every number.
$root = (Get-Process lol-companion -ErrorAction Stop |
         Sort-Object StartTime -Descending | Select-Object -First 1).Id
function Tree-Ids([int]$rootId) {
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
  $ids = @($rootId); $frontier = @($rootId)
  while ($frontier.Count -gt 0) {
    $frontier = @($all | Where-Object { $frontier -contains $_.ParentProcessId } |
                  ForEach-Object { $_.ProcessId } | Where-Object { $ids -notcontains $_ })
    $ids += $frontier
  }
  $ids
}
function Sample-Tree {
  $procs = Get-Process -Id (Tree-Ids $root) -ErrorAction SilentlyContinue
  $cpu = ($procs | Measure-Object CPU -Sum).Sum
  $priv = ($procs | ForEach-Object { $_.PrivateMemorySize64 } | Measure-Object -Sum).Sum
  [pscustomobject]@{ CpuSeconds = [math]::Round($cpu,2); PrivateMB = [math]::Round($priv/1MB,1); Count = $procs.Count }
}
$a = Sample-Tree
Start-Sleep -Seconds 60
$b = Sample-Tree
"CPU pro Sekunde: {0:N2} ms" -f ((($b.CpuSeconds - $a.CpuSeconds) / 60) * 1000)
"Private Bytes:   {0:N1} MB (Delta {1:N1} MB)" -f $b.PrivateMB, ($b.PrivateMB - $a.PrivateMB)
```

Der Overlay-Prozess ist ein Kind des Hauptprozesses (die App startet dieselbe
Exe mit dem `overlay`-Subkommando), die `msedgewebview2`-Prozesse ebenso — die
PID-Kette erfasst beide, ohne fremde Instanzen.

`Get-Process ... CPU` ist die **Summe über alle Threads seit Prozessstart** — deshalb die Differenz
über 60 s, nie der Absolutwert. Die Zahl im Bericht ist `ms CPU pro Sekunde`, wie in den alten
Einträgen (z. B. „375,26 ms CPU/s" → „76,69 ms CPU/s").

## 3. Im Spiel: dieselbe Messung, laufende Partie

1. Eine Partie starten (Übungsmodus oder Custom Game reicht), Live-Tab offen.
2. Während des Spiels die Messung aus Schritt 2 ausführen (60 s, dieselben Namen).
3. Zusätzlich den Renderer getrennt: das 60-s-CPU-Delta **nur** der `msedgewebview2`-Prozesse aus
   `Tree-Ids $root` (dieselbe PID-Kette wie in Schritt 2), wie in „Spiel-Last des Haustiers"
   (Renderer 289,02 → 39,48 ms CPU/s); `Get-Process -Name msedgewebview2` allein würde Teams,
   Widgets und jede andere App mitzählen.

   ```powershell
   $renderers = Tree-Ids $root | Where-Object {
     (Get-Process -Id $_ -ErrorAction SilentlyContinue).ProcessName -eq "msedgewebview2"
   }
   ```
4. GPU-Auslastung, wenn ein Vergleich zu früher nötig ist:

```powershell
Get-Counter '\GPU Engine(*)\Utilization Percentage' -SampleInterval 1 -MaxSamples 10 |
  ForEach-Object { $_.CounterSamples | Where-Object CookedValue -gt 0.5 }
```

5. Frametimes p99 nur mit PresentMon (wie früher), sonst weglassen.

Dreimal messen, Median nennen, die drei Einzelwerte in eine Zeile schreiben (`76,69/76,62/75,9`).

## 4. Was gemeldet wird

| Größe | Einheit | Woher |
|---|---|---|
| Start bis Fenster | ms (Median aus 3) | Schritt 1a |
| CPU Leerlauf | ms CPU/s (60-s-Delta) | Schritt 2 |
| CPU im Spiel (Prozessbaum) | ms CPU/s | Schritt 3 |
| CPU im Spiel (Renderer allein) | ms CPU/s | Schritt 3.3 |
| Private Bytes Leerlauf / im Spiel | MB (Delta und Absolutwert) | Schritt 2/3 |
| GPU-Auslastung (optional) | % | Schritt 3.4 |

## 5. Fallstricke

- **WebView2-Kinder:** `msedgewebview2` startet mehrere Prozesse; die Summe über die Kinder aus
  `Tree-Ids $root` ist der Renderer-Anteil (nicht über alle WebView2-Prozesse der Maschine). Nach dem ersten Start 10 s warten, sonst fehlen Prozesse im ersten Sample.
- **Overlay an/aus:** der Overlay-Prozess (dieselbe Exe, `overlay`-Subkommando) läuft nur mit dem Overlay-Schalter; beide Zustände
  getrennt messen und im Bericht sagen, welcher gemessen wurde.
- **Sitzung gesperrt/entsperrt:** die alten Zahlen entstanden bei gesperrter Sitzung; wer entsperrt
  misst, schreibt es dazu.
- **Netzwerk:** Provider-Abrufe im Hintergrund verfälschen die CPU-Zeit; für Vergleichsmessungen
  den Live-Tab im Dashboard lassen (kein Champ Select, keine Empfehlungsabrufe).
- **Nichts aufrunden, nichts schätzen:** fehlt eine Zahl, steht „nicht gemessen" im Bericht.

## 6. Automatisch: `scripts/perf/desktop.mjs`

Für Vergleiche zwischen zwei Builds misst ein Skript dieselben Größen ohne Handarbeit, an einer
beliebigen Exe und neben einer laufenden Companion-Instanz:

```powershell
node scripts/perf/desktop.mjs --exe <pfad\lol-companion.exe> --label <name> [--runs 5] [--idle 30] [--cycles 5]
node scripts/perf/summary.mjs <label-a> <label-b>      # Mediane je Label: kalt einzeln, warm als Median
```

- **Isolation:** jeder Lauf bekommt ein eigenes `COMPANION_DATA_DIR` (Lauf 1 kalt mit leerem
  Profil, die weiteren warm auf demselben). Mit gesetztem `COMPANION_DATA_DIR` hängen Mutex und
  Show-Pipe der Einzelinstanz einen Hash des Ordners an, die laufende Nutzer-Instanz bleibt also
  unberührt. Das Overlay ist aus (`COMPANION_OVERLAY=off`), weil seine Pipe nur am Nutzer hängt.
- **Netz:** ein eigener Zähl-Proxy (`scripts/perf/count-proxy.mjs`) sieht den Verkehr von Backend
  (`HTTPS_PROXY`) und WebView (`--proxy-server`), getrennt nach Phase (`boot`, `idle`, `interact`)
  und Host. Die WebView-Antworten stehen zusätzlich je Host und Typ aus CDP im Datensatz.
- **Zeiten:** `cdp` (WebView-Browserprozess erreichbar), `nav`, `ready` (Ladebildschirm bekommt
  `fade-out`, gemessen per MutationObserver), `settled` (3 s ohne Netzverkehr), Tabwechsel als
  Klick → `.active` → zwei Frames, also mit Frame-Raster (2 × 16,7 ms bei 60 Hz).
- **Leerlauf:** CPU-ms/s und Private Bytes über `--idle` Sekunden aus dem Prozessbaum
  (`scripts/perf/proc-tree.ps1`), aufgeteilt nach Rolle (`main`, `renderer`, `gpu-process`, ...).
  Das Haustier läuft zufällig: Lauf- und Ruhephasen unterscheiden sich um das Vierfache, darum
  Median über mehrere Läufe.
- **Ausgabe:** eine JSON-Zeile je Lauf in `.scratch/perf-hillclimb/ledger.jsonl`. Beendet wird die
  App über den eigenen Schließen-Knopf; nur wenn sie nach 10 s noch läuft, beendet das Skript
  genau ihren Prozessbaum.
