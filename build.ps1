param(
    [Parameter(Position = 0)]
    [string]$Task = "build",
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$TaskArgs = @()
)

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$isLinux = [bool]$IsLinux
$zigProject = Join-Path $root "zig"
$zigDir = Join-Path $root ".toolchain/zig"
$zigName = if ($isLinux) { "zig" } else { "zig.exe" }
$zig = Join-Path $zigDir $zigName

if (-not (Test-Path $zig)) {
    $onPath = Get-Command zig -ErrorAction SilentlyContinue
    if ($onPath) {
        $zig = $onPath.Source
    } else {
        throw "Zig not found. Expected $zig (or zig in PATH)."
    }
}
$env:PATH = (Split-Path $zig) + [System.IO.Path]::PathSeparator + $env:PATH

function Invoke-Zig([string[]]$ZigArgs, [string]$WorkDir) {
    Push-Location $WorkDir
    try {
        & $zig @ZigArgs
        if ($LASTEXITCODE -ne 0) { throw "zig $($ZigArgs -join ' ') failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

$bpcName = if ($isLinux) { "bpc" } else { "bpc.exe" }
$bpc = Join-Path $zigProject "zig-out/bin/$bpcName"
$shell = if ($PSVersionTable.PSEdition -eq "Core") { "pwsh" } else { "powershell" }

function Invoke-StrictCheck {
    $strictDirs = @(
        "examples",
        "zig/tests/regressions",
        "zig/tests/runtime",
        "zig/tests/fuzz/expressions"
    )
    $checked = 0
    $failed = 0
    foreach ($relative in $strictDirs) {
        $directory = Join-Path $root $relative
        if (-not (Test-Path -LiteralPath $directory)) { continue }
        Get-ChildItem -LiteralPath $directory -Recurse -File -Filter *.bplus | ForEach-Object {
            $checked++
            $output = & $bpc strict $_.FullName --format=human 2>&1
            if ($LASTEXITCODE -ne 0) {
                $failed++
                Write-Host "[FAIL] strict $($_.FullName)"
                $output | Select-Object -First 4 | ForEach-Object { Write-Host "       $_" }
            }
        }
    }
    Write-Host "Strict       $($checked - $failed)/$checked clean"
    if ($failed -gt 0) { throw "strict check failed" }

    $examples = Join-Path $root "examples"
    Get-ChildItem -LiteralPath $examples -Recurse -File -Filter *.bplus | ForEach-Object {
        & $bpc check $_.FullName | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Write-Host "[FAIL] check $($_.FullName)"
            throw "verified pipeline failed for $($_.FullName)"
        }
    }
    Write-Host "Verified     all examples pass HIR/THIR/BIR/MIR/x64"
}

function Invoke-E2E {
    & $shell -ExecutionPolicy Bypass -File (Join-Path $root "tests/e2e/run.ps1") -Target windows
    if ($LASTEXITCODE -ne 0) { throw "E2E (windows) failed" }
    & $shell -ExecutionPolicy Bypass -File (Join-Path $root "tests/e2e/run.ps1") -Target linux
    if ($LASTEXITCODE -ne 0) { throw "E2E (linux) failed" }
}

switch ($Task) {
    "build" {
        Invoke-Zig @("build") $zigProject
        Write-Host "OK: $bpc"
    }
    "test" {
        Invoke-Zig @("build") $zigProject
        Invoke-Zig @("build", "test") $zigProject
    }
    "strict" {
        Invoke-StrictCheck
    }
    "doctor" {
        & $bpc doctor
        if ($LASTEXITCODE -ne 0) { throw "doctor failed" }
    }
    "e2e" {
        Invoke-E2E
    }
    "check" {
        Invoke-Zig @("build") $zigProject
        Invoke-Zig @("build", "test") $zigProject
        & $bpc doctor
        if ($LASTEXITCODE -ne 0) { throw "doctor failed" }
        Invoke-StrictCheck
        Invoke-E2E
        Write-Host "ALL CHECKS PASSED"
    }
    "release" {
        Invoke-Zig @("build", "-Doptimize=ReleaseSafe") $zigProject
        Invoke-Zig @("build", "test", "-Doptimize=ReleaseSafe") $zigProject
        Write-Host "OK: $bpc (ReleaseSafe)"
    }
    "package" {
        & $shell -ExecutionPolicy Bypass -File (Join-Path $root "tools/package.ps1")
        if ($LASTEXITCODE -ne 0) { throw "package failed" }
    }
    "run" {
        if ($TaskArgs.Count -lt 1) { throw "Usage: build.ps1 run <file.bplus>" }
        & $bpc run (Join-Path $root $TaskArgs[0])
    }
    default {
        throw "Unknown task '$Task'. Use: build | test | strict | doctor | e2e | check | release | package | run <file>"
    }
}
