# Thak Skin — schermata della finestra di REAPER SENZA portarla in primo piano (PrintWindow).
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File skin\tools\prove\cattura.ps1 <uscita.png>
# Prima chiude i dialoghi di ReaScript aperti (errori, console) e ne scrive il testo del titolo:
# gli errori WALTER compaiono nella console, leggerla prima di guardare la schermata.
param([Parameter(Mandatory = $true)][string]$out, [string]$titolo = "- REAPER v")
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class ThakShot {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] static extern bool EnumWindows(P f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static List<string> CloseDialogs(string part) {
    var r = new List<string>();
    EnumWindows((h, l) => { var sb = new StringBuilder(256); GetWindowText(h, sb, 256); var t = sb.ToString();
      if (IsWindowVisible(h) && t.Contains(part)) { PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero); r.Add(t); } return true; }, IntPtr.Zero);
    return r;
  }
  // la finestra principale visibile (MainWindowHandle a volte punta a una finestra nascosta)
  public static IntPtr FindMain(string part) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { var sb = new StringBuilder(256); GetWindowText(h, sb, 256);
      if (found == IntPtr.Zero && IsWindowVisible(h) && sb.ToString().Contains(part)) found = h; return true; }, IntPtr.Zero);
    return found;
  }
}
"@
[ThakShot]::CloseDialogs("ReaScript") | ForEach-Object { "chiuso dialogo: $_" }
Start-Sleep -Milliseconds 300
$p = Get-Process reaper -ErrorAction Stop | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
$h = [ThakShot]::FindMain($titolo)
if ($h -eq [IntPtr]::Zero) { $h = $p.MainWindowHandle }
$r = New-Object ThakShot+R; [ThakShot]::GetWindowRect($h, [ref]$r) | Out-Null
$w = $r.Rt - $r.L; $hh = $r.B - $r.T
$bmp = New-Object System.Drawing.Bitmap $w, $hh
$g = [System.Drawing.Graphics]::FromImage($bmp)
$dc = $g.GetHdc(); [ThakShot]::PrintWindow($h, $dc, 2) | Out-Null; $g.ReleaseHdc($dc)
$bmp.Save($out); "$out ($w x $hh)"
