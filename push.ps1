param(
    [string]$Branch = "prod/p0-build",
    [string]$Message = "sync: update from local workspace",
    [switch]$SkipMain,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$sync = Join-Path $root "tools\sync.ps1"

Write-Host "Dual push: vibecodersru/B-Plus + bylka2W/b-plus"
Write-Host "Branch: $Branch"

& $sync -Task push -Branch $Branch -Message $Message -DryRun:$DryRun
if (-not $?) { exit 1 }

if (-not $DryRun -and -not $SkipMain -and $Branch -ne "main") {
    Write-Host "Dual push: syncing main in both projects"
    & $sync -Task push -Branch main -Message $Message
    if (-not $?) { exit 1 }
}

if (-not $DryRun) {
    & $sync -Task verify -Branch $Branch
    if (-not $?) { exit 1 }
    if (-not $SkipMain -and $Branch -ne "main") {
        & $sync -Task verify -Branch main
        if (-not $?) { exit 1 }
    }
}

Write-Host "Dual push complete: both projects identical"
exit 0
