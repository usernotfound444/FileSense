$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$env:CARGO_HOME = Join-Path $root '.tools\cargo'
$env:RUSTUP_HOME = Join-Path $root '.tools\rustup'
$env:PATH = (Join-Path $env:CARGO_HOME 'bin') + ';' + $env:PATH
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
$self = Join-Path $root '.tools\mingw64\bin'
if (!(Test-Path (Join-Path $self 'gcc.exe'))) {
    $self = Join-Path $env:RUSTUP_HOME 'toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained'
}
$env:PATH = $self + ';' + $env:PATH
$linker = Join-Path $self 'gcc.exe'
if (!(Test-Path $linker)) { $linker = Join-Path $self 'x86_64-w64-mingw32-gcc.exe' }
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $linker
$env:CC_x86_64_pc_windows_gnu = $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER
Set-Location $root

