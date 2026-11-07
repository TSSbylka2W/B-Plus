# Builds and checks B+ from a clean checkout using the bundled Zig toolchain.
# Usage:
#   powershell -ExecutionPolicy Bypass -File build.ps1            # build compiler
#   powershell -ExecutionPolicy Bypass -File build.ps1 test       # build + unit tests
#   powershell -ExecutionPolicy Bypass -File build.ps1 check      # build + tests + doctor + E2E
#   powershell -ExecutionPolicy Bypass -File build.ps1 run examples\hello.b+
param(
    [Parameter(Position = 0)]
    [string]$Task = "build"
)

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$zigDir = Join-Path $root ".toolchain\zig"
$zig = Join-Path $zigDir "zig.exe"

if (-not (Test-Path $zig)) {
    $onPath = Get-Command zig -ErrorAction SilentlyContinue
    if ($onPath) {
        $zig = $onPath.Source
    } else {
        throw "Zig not found. Expected $zig (or `zig` in PATH)."
    }
}
$env:PATH = (Split-Path $zig) + ";" + $env:PATH

function Invoke-Zig([string[]]$ZigArgs, [string]$WorkDir) {
    Push-Location $WorkDir
    try {
        & $zig @ZigArgs
        if ($LASTEXITCODE -ne 0) { throw "zig $($ZigArgs -join ' ') failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

$zigProject = Join-Path $root "zig"
$bpc = Join-Path $zigProject "zig-out\bin\bpc.exe"

switch ($Task) {
    "build" {
        Invoke-Zig @("build") $zigProject
        Write-Host "OK: $bpc"
    }
    "test" {
        Invoke-Zig @("build") $zigProject
        Invoke-Zig @("build", "test") $zigProject
    }
    "doctor" {
        & $bpc doctor
        if ($LASTEXITCODE -ne 0) { throw "doctor failed" }
    }
    "e2e" {
        & powershell -ExecutionPolicy Bypass -File (Join-Path $root "tests\e2e\run.ps1")
        if ($LASTEXITCODE -ne 0) { throw "E2E failed" }
        & powershell -ExecutionPolicy Bypass -File (Join-Path $root "tests\e2e\run.ps1") -Target linux
        if ($LASTEXITCODE -ne 0) { throw "E2E (linux) failed" }
    }
    "check" {
        Invoke-Zig @("build") $zigProject
        Invoke-Zig @("build", "test") $zigProject
        & $bpc doctor
        if ($LASTEXITCODE -ne 0) { throw "doctor failed" }
        & powershell -ExecutionPolicy Bypass -File (Join-Path $root "tests\e2e\run.ps1")
        if ($LASTEXITCODE -ne 0) { throw "E2E failed" }
        & powershell -ExecutionPolicy Bypass -File (Join-Path $root "tests\e2e\run.ps1") -Target linux
        if ($LASTEXITCODE -ne 0) { throw "E2E (linux) failed" }
        Write-Host "ALL CHECKS PASSED"
    }
    "run" {
        if ($args.Count -lt 1) { throw "Usage: build.ps1 run <file.b+>" }
        & $bpc run (Join-Path $root $args[0])
    }
    default {
        throw "Unknown task '$Task'. Use: build | test | doctor | e2e | check | run <file>"
    }
}
