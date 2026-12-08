# Iterazione 4, prova aggiuntiva: in REAPER, con il fuoco in un campo di testo (filtro della finestra
# Actions, che deve essere aperta), J scrive nel campo invece di caricare; Ctrl+T carica comunque.
# Stesse mappature di accept-iter4.ps1. Annulla il caricamento alla fine.
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
. "$PSScriptRoot\win.ps1"
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Field {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, P f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll")] static extern IntPtr SetFocus(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool f);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  public static IntPtr FirstEdit(IntPtr parent) {
    IntPtr hit = IntPtr.Zero;
    EnumChildWindows(parent, (h, l) => { var s = new StringBuilder(64); GetClassName(h, s, 64); if (s.ToString() == "Edit") { hit = h; return false; } return true; }, IntPtr.Zero);
    return hit;
  }
  public static void Focus(IntPtr h) { uint p; uint t = GetWindowThreadProcessId(h, out p); uint me = GetCurrentThreadId(); AttachThreadInput(me, t, true); SetFocus(h); AttachThreadInput(me, t, false); }
  public static string Text(IntPtr h) { var s = new StringBuilder(256); SendMessage(h, 0x000D, (IntPtr)256, s); return s.ToString(); }
  public static void Clear(IntPtr h) { SendMessage(h, 0x000C, IntPtr.Zero, new StringBuilder("")); }
}
"@
function Info { node "$root\tools\info.mjs" project_info | ConvertFrom-Json }

$rp = Get-Process reaper
$aw = [ThakWin]::Find([uint32]$rp.Id, "Actions")
if ($aw -eq 0) { throw "apri la finestra Actions di REAPER (?) prima della prova" }
$edit = [Field]::FirstEdit($aw)
[Field]::Clear($edit)
$i0 = Info
[ThakWin]::Focus($aw) | Out-Null
[Field]::Focus($edit)
Start-Sleep -Milliseconds 500 # il cambio di fuoco arriva al thread delle scorciatoie
[ThakWin]::Press(0x4A, $false, $false, $false) # J
Start-Sleep 1.5
$txt = [Field]::Text($edit); $i1 = Info
"J nel filtro Actions: testo '$txt', FX $($i0.fx)->$($i1.fx) -> " + $(if ($txt -eq "j" -and $i1.fx -eq $i0.fx) { "OK (scrive)" } else { "FALLITA" })
[ThakWin]::Press(0x54, $true, $false, $false)  # Ctrl+T
$t = [Diagnostics.Stopwatch]::StartNew(); do { Start-Sleep -Milliseconds 100; $i2 = Info } while ($i2.fx -eq $i1.fx -and $t.ElapsedMilliseconds -lt 5000)
"Ctrl+T nel filtro Actions: FX $($i1.fx)->$($i2.fx), undo '$($i2.next_undo)' -> " + $(if ($i2.fx -eq $i1.fx + 1) { "OK (carica)" } else { "FALLITA" })
[Field]::Clear($edit)
if ($i2.fx -gt $i1.fx) { node "$root\tools\info.mjs" run_action '{\"command_id\":40029}' | Out-Null }
$i3 = Info
"Dopo l'annullamento: tracce $($i3.tracks), FX $($i3.fx), undo '$($i3.next_undo)'"
