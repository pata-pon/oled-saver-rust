# Builds the release artifacts:
#   dist\oled-saver-<version>-windows-x64-portable.zip   (portable folder)
#   dist\OledSaver-Setup-<version>.exe                   (per-user Inno Setup installer)
# Usage:  powershell -ExecutionPolicy Bypass -File tools\package.ps1 [-SkipBuild]
param(
    [switch]$SkipBuild,
    [string]$InnoSetup = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$cargoToml = Get-Content (Join-Path $root 'Cargo.toml') -Raw
$version = ([regex]::Match($cargoToml, '(?m)^version\s*=\s*"([^"]+)"')).Groups[1].Value
if (-not $version) { throw 'Could not read workspace version from Cargo.toml' }

$exe = Join-Path $root 'target\release\oled-saver.exe'
if (-not $SkipBuild) {
    Push-Location $root
    try {
        & cargo build --release --workspace
        if ($LASTEXITCODE -ne 0) { throw 'cargo build --release failed' }
    } finally { Pop-Location }
}
if (-not (Test-Path $exe)) { throw "Missing release binary: $exe" }

$dist = Join-Path $root 'dist'
$stage = Join-Path $root 'package\portable'
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $stage, (Join-Path $stage 'tools'), (Join-Path $stage 'licenses'), $dist | Out-Null

Copy-Item $exe (Join-Path $stage 'oled-saver.exe')
Copy-Item (Join-Path $root 'README.md') $stage
Copy-Item (Join-Path $root 'LICENSE') $stage
Copy-Item (Join-Path $root 'THIRD-PARTY-NOTICES.md') $stage
Copy-Item (Join-Path $root 'tools\PresentMon.exe') (Join-Path $stage 'tools')
Copy-Item (Join-Path $root 'tools\PresentMon-README.txt') (Join-Path $stage 'tools')

$licenses = @{
    'OLED-Saver-LICENSE.txt' = 'LICENSE'
    'Inter-OFL.txt'          = 'assets\fonts\inter\OFL.txt'
    'Comfortaa-OFL.txt'      = 'assets\fonts\comfortaa\OFL.txt'
    'Fredoka-OFL.txt'        = 'assets\fonts\fredoka\OFL.txt'
    'Lucide-LICENSE.txt'     = 'assets\icon-packs\lucide\LICENSE'
    'Tabler-LICENSE.txt'     = 'assets\icon-packs\tabler\LICENSE'
    'Phosphor-LICENSE.txt'   = 'assets\icon-packs\phosphor\LICENSE'
    'Iconoir-LICENSE.txt'    = 'assets\icon-packs\iconoir\LICENSE'
    'PresentMon-LICENSE.txt' = 'tools\PresentMon-LICENSE.txt'
}
foreach ($name in $licenses.Keys) {
    Copy-Item (Join-Path $root $licenses[$name]) (Join-Path $stage "licenses\$name")
}

# Portable zip (bsdtar writes standard forward-slash zip entries).
$zip = Join-Path $dist "oled-saver-$version-windows-x64-portable.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Push-Location $stage
try {
    & tar.exe -a -c -f $zip *
    if ($LASTEXITCODE -ne 0) { throw 'tar.exe failed to create portable zip' }
} finally { Pop-Location }

# Installer.
$iss = Join-Path $root 'packaging\oled-saver.iss'
$setup = Join-Path $dist "OledSaver-Setup-$version.exe"
if (Test-Path $InnoSetup) {
    & $InnoSetup "/Q" $iss
    if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed ($LASTEXITCODE)" }
} else {
    Write-Warning "Inno Setup not found at $InnoSetup; skipping installer. Use -InnoSetup <path>."
}

Get-ChildItem $dist | ForEach-Object { '{0}: {1:N0} bytes' -f $_.Name, $_.Length }
