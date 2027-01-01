param(
    [string]$Bpc = "C:\B-Plus\target\debug\bpc.exe"
)
$env:CARGO_INCREMENTAL = "0"

$ErrorActionPreference = "Continue"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$errors = Join-Path $root "errors"
$fixed = Join-Path $root "fixed"

Write-Host "=== Strict diagnostics (expected to fail) ==="
Get-ChildItem $errors -Filter *.bplus | Sort-Object Name | ForEach-Object {
    Write-Host ""
    Write-Host ("--- " + $_.Name)
    & $Bpc strict $_.FullName 2>&1 | ForEach-Object { Write-Host $_ }
}

Write-Host ""
Write-Host "=== Fixed programs (expected to pass) ==="
Get-ChildItem $fixed -Filter *.bplus | Sort-Object Name | ForEach-Object {
    Write-Host ""
    Write-Host ("--- " + $_.Name)
    & $Bpc strict $_.FullName 2>&1 | ForEach-Object { Write-Host $_ }
}

Write-Host ""
Write-Host "=== Happy path run ==="
& $Bpc run (Join-Path $fixed "fixed_total.bplus") 2>&1 | ForEach-Object { Write-Host $_ }
