param(
    [string]$Branch = "prod/p0-build",
    [string]$Message = "sync: update from local workspace",
    [switch]$SkipMain,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot

Write-Host "Dual push: vibecodersru/B-Plus + bylka2W/b-plus"
Write-Host "Branch: $Branch"

& (Join-Path $root "tools\sync.ps1") -Task push -Branch $Branch -Message $Message -DryRun:$DryRun
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if (-not $DryRun -and -not $SkipMain -and $Branch -ne "main") {
    Write-Host "Dual push: syncing main in both projects"
    & (Join-Path $root "tools\sync.ps1") -Task push -Branch main -Message $Message
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

if (-not $DryRun) {
    & (Join-Path $root "tools\sync.ps1") -Task verify -Branch $Branch
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    if (-not $SkipMain -and $Branch -ne "main") {
        & (Join-Path $root "tools\sync.ps1") -Task verify -Branch main
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
}

exit 0
