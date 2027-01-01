$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$zip = "$env:RUNNER_TEMP\blood.zip"
curl.exe -fLsS --retry 3 https://github.com/anomalyco/blood/releases/download/v0.0.29/blood-0.0.29-windows-x86_64.zip -o $zip
if ((Get-FileHash $zip).Hash -ne 'd171ec135ccffc0ef69a218c25bcb349578775ad614adc26799cbc832d1388bb') { throw 'Blood checksum' }
$root = "$env:RUNNER_TEMP\toolchain"
7z x $zip "-o$root" -bd | Out-Null
$blood = (Get-ChildItem $root -Recurse -Filter blood.exe | Select-Object -First 1).FullName
$llvm = 'C:\Program Files\LLVM\bin'
$env:PATH = "$llvm;$env:PATH;$env:UCRT\bin"
$env:BLOOD_CPU = 'generic'
$env:BLOOD_CC = "$llvm\clang.exe"
$env:LIB = "$PWD\imports;$env:LIB"
mkdir imports, profiles, dist | Out-Null
python windows/target.py
& $blood --version
clang --version
llvm-profdata --version
foreach ($name in 'sqlite3','gtk-3','gdk-3','gdk_pixbuf-2.0','gobject-2.0','glib-2.0','cairo') {
    $dll = Get-ChildItem "$env:UCRT\bin\lib$name-*.dll" | Select-Object -First 1
    if (!$dll) { throw "Missing $name" }
    $exports = dumpbin /nologo /exports $dll.FullName | ForEach-Object {
        if ($_ -match '^\s+\d+\s+\w+\s+\w+\s+(\w+)$') { $Matches[1] }
    }
    if (!$exports) { throw "No exports for $name" }
    @("LIBRARY $($dll.Name)", "EXPORTS") + $exports | Set-Content imports\$name.def -Encoding ascii
    lib.exe /nologo /machine:x64 /def:imports\$name.def /out:imports\$name.lib
}
& $blood check
$flags = 'build','npb.main','--release','--opt','3','--lto','thin'
& $blood @flags --pgo generate -o train.exe
$env:LLVM_PROFILE_FILE = "$PWD\profiles\volt-%p.profraw"
$env:NP_DB = "$env:RUNNER_TEMP\training.db"
function Test-VoltTube($exe) {
    & $exe --help
    & $exe history
    & $exe subscriptions
    Write-Host "Testing GTK lifecycle in $exe"
    $env:NP_GTK_SMOKE_TEST = '1'
    try {
        $p = Start-Process $exe -ArgumentList gui -PassThru -NoNewWindow
        if (!$p.WaitForExit(45000)) {
            $p.Kill()
            throw "GTK did not map and close within 45s ($exe)"
        }
        if ($p.ExitCode -ne 0) { throw "GTK exited with code $($p.ExitCode) ($exe)" }
        if (($p.ExitTime - $p.StartTime).TotalMilliseconds -lt 1800) { throw "GTK exited before smoke timer ($exe)" }
    } finally { Remove-Item Env:NP_GTK_SMOKE_TEST }
}
Test-VoltTube .\train.exe
$raw = @(Get-ChildItem profiles\*.profraw | Where-Object Length -gt 0 | ForEach-Object FullName)
if ($raw.Count -lt 4) { throw 'Incomplete PGO training' }
llvm-profdata merge -o volt.profdata @raw
llvm-profdata show volt.profdata
& $blood @flags --pgo "use=$PWD\volt.profdata" -o dist\VoltTube.exe
Copy-Item "$env:UCRT\bin\*.dll" dist
if (!(Test-Path dist\libmpv-2.dll)) { throw 'Missing mpv runtime' }
New-Item -ItemType Directory -Path dist\share,dist\lib | Out-Null
Copy-Item "$env:UCRT\share\glib-2.0" dist\share\glib-2.0 -Recurse -Force
Copy-Item "$env:UCRT\share\licenses" dist\licenses -Recurse
Copy-Item "$env:UCRT\lib\gdk-pixbuf-2.0" dist\lib\gdk-pixbuf-2.0 -Recurse -Force
Copy-Item ..\LICENSE,README.md dist
New-Item dist\portable -ItemType File
$env:PATH = $env:PATH.Replace(";$env:UCRT\bin",'')
Test-VoltTube .\dist\VoltTube.exe
7z a -tzip VoltTube-Blood-Windows-x64-PGO.zip .\dist\* -mx=5 -bd | Out-Null
