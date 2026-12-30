param([Parameter(Mandatory=$true)][string]$MpvDll,[switch]$Portable,[switch]$Built,[switch]$Pgo)
$ErrorActionPreference = 'Stop'
if (!(Test-Path -LiteralPath $MpvDll -PathType Leaf)) { throw "Falta libmpv-2.dll x64 en $MpvDll" }
$dll = (Resolve-Path -LiteralPath $MpvDll).Path
Push-Location "$PSScriptRoot/../.."
try {
    if ($Pgo) {
        bash packaging/pgo.sh
        if ($LASTEXITCODE -ne 0) { throw "PGO build failed" }
    } elseif (!$Built) {
        cargo build --workspace --release --locked --features mpv
        if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
    }
    $dest = 'target/package'
    New-Item -ItemType Directory -Force "$dest/extractors" | Out-Null
    $bin = 'target/release'
    if (!$Pgo -and !$Built -and $env:CARGO_TARGET_DIR) {
        $bin = Join-Path $env:CARGO_TARGET_DIR 'release'
    }
    Copy-Item "$bin/np-cli.exe","$bin/np-ui.exe",LICENSE,README.md,THIRD_PARTY.md $dest
    New-Item -ItemType Directory -Force "$dest/docs" | Out-Null
    Copy-Item docs/*.md "$dest/docs/"
    Copy-Item extractors/youtube.js "$dest/extractors/"
    Copy-Item -LiteralPath $dll -Destination "$dest/libmpv-2.dll"
    if ($Portable) { New-Item -ItemType File -Force "$dest/portable" | Out-Null }
    Add-Type -Name Loader -Namespace NewPipe -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("kernel32.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode, SetLastError=true)]
public static extern IntPtr LoadLibraryExW(string file, IntPtr reserved, uint flags);
[System.Runtime.InteropServices.DllImport("kernel32.dll")]
public static extern bool FreeLibrary(IntPtr module);
'@
    $h=[NewPipe.Loader]::LoadLibraryExW((Resolve-Path "$dest/libmpv-2.dll").Path,[IntPtr]::Zero,0x1100)
    if ($h -eq [IntPtr]::Zero) {
        $code=[Runtime.InteropServices.Marshal]::GetLastWin32Error()
        throw "No se pudo cargar libmpv-2.dll (Win32 $code). Verificá la arquitectura x64 y las dependencias. La DLL usada en CI requiere vulkan-1.dll x64 del controlador gráfico. Otras distribuciones pueden requerir Visual C++ Redistributable x64."
    }
    [void][NewPipe.Loader]::FreeLibrary($h)
} finally { Pop-Location }
