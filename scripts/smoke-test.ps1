param(
    [string]$Executable = 'src-tauri\target\release\filesense.exe',
    [int]$TimeoutSeconds = 120
)
$ErrorActionPreference = 'Stop'
$root = (Split-Path -Parent $PSScriptRoot)
$exe = (Resolve-Path -LiteralPath (Join-Path $root $Executable)).Path
if (!$exe.StartsWith($root + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
    throw 'The executable must be inside the project.'
}
$dir = Join-Path $root ('.tools\smoke-' + [guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $dir | Out-Null
$env:FILESENSE_SMOKE_DIR = $dir
$env:TEMP = Join-Path $root '.tools\tmp'
$env:TMP = $env:TEMP
New-Item -ItemType Directory -Force $env:TEMP | Out-Null
$process = Start-Process -FilePath $exe -ArgumentList '--filesense-smoke-test' -WindowStyle Hidden -PassThru
if (!$process.WaitForExit($TimeoutSeconds * 1000)) {
    Stop-Process -Id $process.Id -ErrorAction SilentlyContinue
    throw "Smoke test timed out. Inspect $dir"
}
$report = Join-Path $dir 'smoke-ok.txt'
if ($process.ExitCode -ne 0 -or !(Test-Path -LiteralPath $report)) {
    throw "Smoke test failed with exit code $($process.ExitCode). Inspect $dir"
}
Get-Content -LiteralPath $report

