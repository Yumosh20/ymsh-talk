# Baut Yumosh Talk und legt die fertige EXE in diesen Ordner.
$clang = "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT.LLVM_Microsoft.Winget.Source_8wekyb3d8bbwe\mingw64\bin"
$env:PATH = "$env:USERPROFILE\.cargo\bin;$clang;$env:PATH"
Set-Location $PSScriptRoot
# Header und Bibliotheken von Visual Studio bereitstellen.
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
cmd /c "`"$vs\VC\Auxiliary\Build\vcvars64.bat`" >nul && set" | ForEach-Object {
    if ($_ -match '^(INCLUDE|LIB|LIBPATH)=(.*)$') { Set-Item "env:$($Matches[1])" $Matches[2] }
}
# Clang stammt aus WinLibs und kennt die MSVC-Header nicht von selbst.
$inc = ($env:INCLUDE -split ';' | Where-Object { $_ } | ForEach-Object { "-isystem`"$($_ -replace '\\','/')`"" }) -join ' '
$env:BINDGEN_EXTRA_CLANG_ARGS = "--target=x86_64-pc-windows-msvc $inc"
"Header-Ordner: $(($env:INCLUDE -split ';' | Where-Object { $_ }).Count)"
if ($args -contains 'test') { cargo test --release; exit $LASTEXITCODE }
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Copy-Item "$(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'C:\yb' })\release\yumoshTalk.exe" $PSScriptRoot -Force



if ($args -contains 'nur') { exit 0 }  # nur bauen, ohne Modul
