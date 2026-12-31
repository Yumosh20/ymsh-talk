Add-Type @'
using System; using System.Runtime.InteropServices;
public class W{[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();
[DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern IntPtr FindWindowW(string c,string t);
[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);
[DllImport("user32.dll")]public static extern bool SetWindowPos(IntPtr h,IntPtr a,int x,int y,int cx,int cy,uint f);
public struct R{public int L,T,Rg,B;}}
'@
[W]::SetProcessDPIAware() | Out-Null
$exe = Join-Path (Split-Path $PSScriptRoot) 'yumoshTalk.exe'
function Start-Talk { $script:app = Start-Process $exe -PassThru; Start-Sleep 6; $script:h = [W]::FindWindowW([NullString]::Value, 'Yumosh Talk') }
function Get-Stelle { $r = New-Object W+R; [W]::GetWindowRect($h, [ref]$r) | Out-Null; "$($r.L),$($r.T)" }
Get-Process yumoshTalk -EA SilentlyContinue | Stop-Process -Confirm:$false; Start-Sleep 1
Start-Talk
[W]::SetWindowPos($h, [IntPtr]::Zero, 420, 90, 0, 0, 0x15) | Out-Null
Start-Sleep 1; "gesetzt: $(Get-Stelle)"
Stop-Process -Id $app.Id -Confirm:$false; Start-Sleep 1
Start-Talk; "nach Neustart: $(Get-Stelle)"
Stop-Process -Id $app.Id -Confirm:$false
Get-Content "$env:APPDATA\yumosh Talk\fenster.json"
