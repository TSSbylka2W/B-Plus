param(
    [string]$Branch = "prod/p0-build",
    [string]$Message = "sync: update from local workspace",
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
& (Join-Path $root "tools\sync.ps1") -Task push -Branch $Branch -Message $Message -DryRun:$DryRun
exit $LASTEXITCODE
