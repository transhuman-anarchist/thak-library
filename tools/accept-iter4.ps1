# Accettazione dell'iterazione 4: "con un editor di testo in primo piano, i tasti mappati scrivono
# normalmente; in REAPER caricano". Più R4: una combinazione usata sia da REAPER sia da Thak Library.
#
# Prerequisiti: Thak Library avviata con queste mappature (vista Mappatura o DB):
#   J         -> plugin ReaEQ
#   Ctrl+T    -> plugin ReaComp      (in REAPER Ctrl+T = "Track: Insert new track": prova R4)
#   Alt+K     -> azione 40001        (Track: Insert new track)
# REAPER aperto su un progetto di prova, con il ponte collegato. Lo script annulla tutto alla fine.
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
. "$PSScriptRoot\win.ps1"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

function Info { node "$root\tools\info.mjs" project_info | ConvertFrom-Json }
function Bridge($cmd, $json) { node "$root\tools\info.mjs" $cmd $json | ConvertFrom-Json }
function WaitFor([scriptblock]$cond, [int]$ms = 6000) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.ElapsedMilliseconds -lt $ms) { $i = Info; if (& $cond $i) { return $i }; Start-Sleep -Milliseconds 100 }
  return Info
}
$results = @()
function Check($name, $ok, $detail) {
  $script:results += [pscustomobject]@{ prova = $name; esito = $(if ($ok) { "OK" } else { "FALLITA" }); dettaglio = $detail }
}
$KEY_J = 0x4A; $KEY_T = 0x54; $KEY_K = 0x4B

$i0 = Info
"Progetto iniziale: $($i0.tracks) tracce, $($i0.fx) FX, undo: $($i0.next_undo)"

# ------------------------------------------------------------ 1. editor di testo in primo piano
$hadNotepad = @(Get-Process notepad -ErrorAction SilentlyContinue).Count -gt 0
$np = Start-Process notepad -PassThru
Start-Sleep 2
$npProc = Get-Process notepad | Sort-Object StartTime -Descending | Select-Object -First 1
$npWin = $npProc.MainWindowHandle
if ($npWin -eq 0) { $npWin = [ThakWin]::Find([uint32]$npProc.Id, "Notepad") }
if ($npWin -eq 0) { $npWin = [ThakWin]::Find([uint32]$npProc.Id, "Blocco note") }
$focused = [ThakWin]::Focus([IntPtr]$npWin)
"Notepad in primo piano: $focused (finestra $npWin)"
Start-Sleep -Milliseconds 400
# Notepad di Windows 11 riapre le schede della sessione precedente: si parte da un documento vuoto
[ThakWin]::Press(0x41, $true, $false, $false); [ThakWin]::Press(0x2E, $false, $false, $false) # Ctrl+A, Canc
1..3 | ForEach-Object { [ThakWin]::Press($KEY_J, $false, $false, $false) }
[ThakWin]::Press($KEY_K, $false, $true, $false)   # Alt+K
[ThakWin]::Press(0x1B, $false, $false, $false) # Esc: chiude un eventuale menu aperto da Alt
Start-Sleep -Milliseconds 300
$el = [Windows.Automation.AutomationElement]::FromHandle([IntPtr]$npWin)
$doc = $el.FindFirst([Windows.Automation.TreeScope]::Descendants,
  (New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Document)))
if (-not $doc) {
  $doc = $el.FindFirst([Windows.Automation.TreeScope]::Descendants,
    (New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Edit)))
}
$text = $doc.GetCurrentPattern([Windows.Automation.TextPattern]::Pattern).DocumentRange.GetText(100)
Check "Editor: J scrive 'j' (3 volte)" ($text.Trim() -eq "jjj") "testo nel documento: '$($text.Trim())'"
[ThakWin]::Press($KEY_T, $true, $false, $false)    # Ctrl+T: in Notepad apre una scheda
Start-Sleep 1.5
$i1 = Info
Check "Editor: nessun caricamento in REAPER" ($i1.tracks -eq $i0.tracks -and $i1.fx -eq $i0.fx -and $i1.next_undo -eq $i0.next_undo) "tracce $($i1.tracks), FX $($i1.fx), undo '$($i1.next_undo)'"
# pulizia: chiude la scheda vuota aperta da Ctrl+T, svuota l'altra, chiude il Notepad aperto dallo script
[ThakWin]::Press(0x57, $true, $false, $false); Start-Sleep -Milliseconds 300 # Ctrl+W
[ThakWin]::Press(0x41, $true, $false, $false); [ThakWin]::Press(0x2E, $false, $false, $false) # Ctrl+A, Canc
Start-Sleep -Milliseconds 300
if (-not $hadNotepad) { Stop-Process -Id $npProc.Id -ErrorAction SilentlyContinue }

# ------------------------------------------------------------ 2. REAPER in primo piano
$rp = Get-Process reaper
$rw = [ThakWin]::Find([uint32]$rp.Id, "REAPER v")
$focused = [ThakWin]::Focus([IntPtr]$rw)
"REAPER in primo piano: $focused"
Start-Sleep -Milliseconds 600 # il thread delle scorciatoie registra al cambio di finestra

$t = [Diagnostics.Stopwatch]::StartNew()
[ThakWin]::Press($KEY_J, $false, $false, $false)
$i2 = WaitFor { param($i) $i.fx -gt $i0.fx }
Check "REAPER: J carica ReaEQ" ($i2.fx -eq $i0.fx + 1 -and $i2.next_undo -eq "Thak Library: aggiungi ReaEQ") "FX $($i0.fx)->$($i2.fx), undo '$($i2.next_undo)', $($t.ElapsedMilliseconds) ms"

$t.Restart()
[ThakWin]::Press($KEY_T, $true, $false, $false)
$i3 = WaitFor { param($i) $i.fx -gt $i2.fx }
Start-Sleep 1 # un'eventuale azione di REAPER arriverebbe comunque
$i3 = Info
Check "R4: Ctrl+T (anche di REAPER) carica ReaComp" ($i3.fx -eq $i2.fx + 1 -and $i3.next_undo -eq "Thak Library: aggiungi ReaComp") "FX $($i2.fx)->$($i3.fx), undo '$($i3.next_undo)'"
Check "R4: l'azione di REAPER (Insert new track) non parte" ($i3.tracks -eq $i2.tracks) "tracce $($i2.tracks)->$($i3.tracks)"

[ThakWin]::Press($KEY_K, $false, $true, $false)
$i4 = WaitFor { param($i) $i.tracks -gt $i3.tracks }
Check "REAPER: Alt+K lancia l'azione 40001" ($i4.tracks -eq $i3.tracks + 1) "tracce $($i3.tracks)->$($i4.tracks), undo '$($i4.next_undo)'"

# ------------------------------------------------------------ 3. annulla tutto con Ctrl+Z in REAPER
[ThakWin]::Focus([IntPtr]$rw) | Out-Null
1..3 | ForEach-Object { [ThakWin]::Press(0x5A, $true, $false, $false); Start-Sleep -Milliseconds 300 }
$i5 = WaitFor { param($i) $i.next_undo -eq $i0.next_undo } 3000
Check "Ctrl+Z riporta il progetto allo stato iniziale" ($i5.tracks -eq $i0.tracks -and $i5.fx -eq $i0.fx -and $i5.next_undo -eq $i0.next_undo) "tracce $($i5.tracks), FX $($i5.fx), undo '$($i5.next_undo)'"

$results | Format-Table -AutoSize -Wrap
if ($results.esito -contains "FALLITA") { exit 1 }
