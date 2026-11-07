# Regenerates zig/src/runtime/minrt.obj from minrt.c.
# Usage: powershell -ExecutionPolicy Bypass -File tools/build_runtime.ps1 [-Zig <path-to-zig.exe>]
param(
    [string]$Zig = "zig"
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$src  = Join-Path $root "zig\src\runtime\minrt.c"
$out  = Join-Path $root "zig\src\runtime\minrt.obj"

if (-not (Test-Path $src)) { throw "minrt.c not found: $src" }

& $Zig cc -target x86_64-windows-gnu -O2 -fno-stack-protector -c $src -o $out
if ($LASTEXITCODE -ne 0) { throw "zig cc failed with exit code $LASTEXITCODE" }

Write-Host "runtime object written: $out"
