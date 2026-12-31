param([int]$frost = -1, [string]$datei = "overlay.png")
# Takes one picture of the recording overlay over whatever is behind it and saves it to test\overlay.png.
# Nothing is copied or typed; the settings are restored afterwards.
$root = Split-Path $PSScriptRoot
$exe = Join-Path $root 'yumoshTalk.exe'
$cfg = "$env:APPDATA\yumosh Talk\einstellungen-v2.json"
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public class W{[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();
[DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern IntPtr FindWindowW(string c,string t);
[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);
public struct R{public int L,T,Rg,B;}
[DllImport("user32.dll")]public static extern bool GetClientRect(IntPtr h,out R r);
public delegate bool E(IntPtr h,IntPtr p);
[DllImport("user32.dll")]public static extern bool EnumChildWindows(IntPtr h,E e,IntPtr p);
[DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern int GetClassNameW(IntPtr h,System.Text.StringBuilder s,int n);
public static string Kinder(IntPtr h){var o="";R w;GetWindowRect(h,out w);R c;GetClientRect(h,out c);o+="window "+w.L+","+w.T+" "+(w.Rg-w.L)+"x"+(w.B-w.T)+" client "+c.Rg+"x"+c.B+"\n";
EnumChildWindows(h,(k,p)=>{R r;GetWindowRect(k,out r);var n=new System.Text.StringBuilder(99);GetClassNameW(k,n,99);o+=n+" "+(r.L-w.L)+","+(r.T-w.T)+" "+(r.Rg-r.L)+"x"+(r.B-r.T)+"\n";return true;},IntPtr.Zero);return o;}}
'@
[W]::SetProcessDPIAware() | Out-Null
Get-Process yumoshTalk -ErrorAction SilentlyContinue | Stop-Process -Confirm:$false
Start-Sleep 1
$orig = Get-Content $cfg -Raw
$c = $orig | ConvertFrom-Json; $c.copy = $false; $c.insert = $false
if ($frost -ge 0) { $c | Add-Member frost $frost -Force; $c | Add-Member theme glas -Force }
$c | ConvertTo-Json | Set-Content $cfg
try {
  $app = Start-Process $exe -ArgumentList '--hidden' -PassThru
  Start-Sleep 9
  & $exe --toggle; Start-Sleep -Milliseconds 1500
  $h = [W]::FindWindowW([NullString]::Value, 'Yumosh Talk Overlay')
  $r = New-Object W+R; [W]::GetWindowRect($h, [ref]$r) | Out-Null
  [W]::Kinder($h)
  $b = New-Object Drawing.Bitmap (($r.Rg - $r.L + 40), ($r.B - $r.T + 32))
  [Drawing.Graphics]::FromImage($b).CopyFromScreen($r.L - 20, $r.T - 16, 0, 0, $b.Size)
  $b.Save((Join-Path $root "test\$datei"))
  & $exe --toggle; Start-Sleep 5
  Stop-Process -Id $app.Id -Confirm:$false
} finally {
  Set-Content $cfg $orig -NoNewline
}
"Fenster $($r.Rg - $r.L)x$($r.B - $r.T)"
