param(
    [string]$Destination = "b-plus-clone",
    [ValidateSet("A", "B")]
    [string]$Project = "A",
    [string]$Branch = "prod/p0-build"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
& (Join-Path $root "tools\sync.ps1") -Task clone -Destination $Destination -Project $Project -Branch $Branch
exit $LASTEXITCODE
