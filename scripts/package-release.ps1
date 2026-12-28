param([string]$Target = '')
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $version = (Get-Content package.json -Raw | ConvertFrom-Json).version
    $targetArgs = @()
    $targetDir = 'src-tauri/target'
    if ($env:CARGO_TARGET_DIR) { $targetDir = $env:CARGO_TARGET_DIR }
    if ($Target) { $targetArgs = @('--target', $Target); $targetDir = Join-Path $targetDir $Target }
    $out = Join-Path $root 'release-assets'
    New-Item -ItemType Directory -Force -Path $out | Out-Null
    & npm run tauri -- build --ci @targetArgs
    if ($LASTEXITCODE -ne 0) { throw 'Standard build failed' }
    $installer = Join-Path $targetDir "release/bundle/nsis/FileSense_${version}_x64-setup.exe"
    if (!(Test-Path -LiteralPath $installer)) { throw 'Standard installer was not produced' }
    Copy-Item -LiteralPath $installer -Destination (Join-Path $out "FileSense_${version}_x64-setup.exe")
    & npm run tauri -- bundle --ci --config src-tauri/tauri.offline.conf.json @targetArgs
    if ($LASTEXITCODE -ne 0) { throw 'Offline bundle failed' }
    if (!(Test-Path -LiteralPath $installer)) { throw 'Offline installer was not produced' }
    Copy-Item -LiteralPath $installer -Destination (Join-Path $out "FileSense_${version}_x64-offline-setup.exe")
    $lines = foreach ($name in @("FileSense_${version}_x64-setup.exe","FileSense_${version}_x64-offline-setup.exe")) {
        $hash = (Get-FileHash -LiteralPath (Join-Path $out $name) -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $name"
    }
    [IO.File]::WriteAllText((Join-Path $out 'SHA256SUMS.txt'), ($lines -join "`n") + "`n", [Text.UTF8Encoding]::new($false))
    Get-ChildItem -LiteralPath $out -File | Select-Object Name, Length
} finally { Pop-Location }
