param(
    [ValidateSet("host", "windows", "linux")]
    [string]$Target = "host",
    [string]$OutputDir = "dist"
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$isLinux = [bool]$IsLinux
$zigProject = Join-Path $root "zig"

$versionSource = Get-Content (Join-Path $zigProject "src/compiler/version.zig") -Raw
if ($versionSource -notmatch 'string\s*=\s*"([^"]+)"') {
    throw "cannot read version from src/compiler/version.zig"
}
$version = $Matches[1]

$platform = if ($Target -eq "host") {
    if ($isLinux) { "linux" } else { "windows" }
} else {
    $Target
}

$zigName = if ($isLinux) { "zig" } else { "zig.exe" }
$zig = Join-Path $root ".toolchain/zig/$zigName"
if (-not (Test-Path $zig)) {
    $onPath = Get-Command zig -ErrorAction SilentlyContinue
    if (-not $onPath) { throw "Zig not found. Expected $zig (or zig in PATH)." }
    $zig = $onPath.Source
}

$stageName = "bpc-$version-$platform-x64"
$dist = Join-Path $root $OutputDir
$stage = Join-Path $dist $stageName
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $stage | Out-Null

$zigArgs = @("build", "-Doptimize=ReleaseSafe", "--prefix", $stage)
if ($Target -ne "host") {
    $triple = if ($Target -eq "windows") { "x86_64-windows-gnu" } else { "x86_64-linux-gnu" }
    $zigArgs += @("-Dtarget=$triple")
}

Push-Location $zigProject
try {
    & $zig @zigArgs
    if ($LASTEXITCODE -ne 0) { throw "zig build failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}

$binaryName = if ($platform -eq "windows") { "bpc.exe" } else { "bpc" }
$binary = Join-Path $stage "bin/$binaryName"
if (-not (Test-Path $binary)) { throw "packaged binary not found: $binary" }

foreach ($file in @("README.md", "LICENSE", "CHANGELOG.md")) {
    Copy-Item (Join-Path $root $file) (Join-Path $stage $file)
}

foreach ($dir in @("docs", "AGENTS")) {
    Copy-Item (Join-Path $root $dir) (Join-Path $stage $dir) -Recurse
}

$releasesSource = Join-Path $root "releases"
$releasesDest = Join-Path $stage "releases"
New-Item -ItemType Directory -Force -Path $releasesDest | Out-Null
Get-ChildItem -LiteralPath $releasesSource -Recurse -File -Filter *.md | ForEach-Object {
    $relative = $_.FullName.Substring($releasesSource.Length).TrimStart('\', '/')
    $destination = Join-Path $releasesDest $relative
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $destination) | Out-Null
    Copy-Item $_.FullName $destination
}

$examplesSource = Join-Path $root "examples"
$examplesDest = Join-Path $stage "examples"
New-Item -ItemType Directory -Force -Path $examplesDest | Out-Null
Get-ChildItem -LiteralPath $examplesSource -Recurse -File | Where-Object {
    $_.Extension -eq ".bplus" -or $_.Name -eq "README.md"
} | ForEach-Object {
    $relative = $_.FullName.Substring($examplesSource.Length).TrimStart('\', '/')
    $destination = Join-Path $examplesDest $relative
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $destination) | Out-Null
    Copy-Item $_.FullName $destination
}

$zip = Join-Path $dist "$stageName.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip -Force
Remove-Item $stage -Recurse -Force

Write-Host "Package: $zip"
Write-Host "Version: $version"
Write-Host "Platform: $platform"
