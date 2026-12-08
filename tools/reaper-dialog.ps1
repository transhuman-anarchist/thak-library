# Legge o preme un pulsante di un dialogo di REAPER (es. "ReaScript task control", "ReaScript Error").
# Uso: tools\reaper-dialog.ps1 -Title "ReaScript Error"                  (stampa i testi)
#      tools\reaper-dialog.ps1 -Title "ReaScript task control" -Button "New instance"
param([Parameter(Mandatory)][string]$Title, [string]$Button)
. "$PSScriptRoot\win.ps1"
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Dlg {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, P f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static string Texts(IntPtr dlg) { string a = "";
    EnumChildWindows(dlg, (h, l) => { var s = new StringBuilder(2048); SendMessage(h, 0x000D, (IntPtr)2048, s); a += "[" + s + "]"; return true; }, IntPtr.Zero); return a; }
  public static bool Click(IntPtr dlg, string text) { IntPtr hit = IntPtr.Zero;
    EnumChildWindows(dlg, (h, l) => { var s = new StringBuilder(256); SendMessage(h, 0x000D, (IntPtr)256, s); if (s.ToString() == text) hit = h; return true; }, IntPtr.Zero);
    if (hit != IntPtr.Zero) SendMessage(hit, 0x00F5, IntPtr.Zero, IntPtr.Zero); return hit != IntPtr.Zero; }
}
"@
$h = [ThakWin]::Find([uint32](Get-Process reaper).Id, $Title)
if ($h -eq [IntPtr]::Zero) { "nessun dialogo '$Title'"; exit 1 }
[Dlg]::Texts($h)
if ($Button) { "premuto '$Button': " + [Dlg]::Click($h, $Button) }
