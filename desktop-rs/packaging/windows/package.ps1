param([Parameter(Mandatory=$true)][string]$MpvDll)
$ErrorActionPreference = 'Stop'
$dll = (Resolve-Path -LiteralPath $MpvDll).Path
Push-Location "$PSScriptRoot/../.."
try {
    cargo build --workspace --release --locked --features mpv
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
    $dest = 'target/package'
    New-Item -ItemType Directory -Force "$dest/extractors" | Out-Null
    Copy-Item target/release/np-cli.exe,target/release/np-ui.exe $dest
    Copy-Item extractors/youtube.js "$dest/extractors/"
    Copy-Item -LiteralPath $dll -Destination "$dest/libmpv-2.dll"
} finally { Pop-Location }
