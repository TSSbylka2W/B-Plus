param(
    [string]$Version = "0.14.1",
    [ValidateSet("auto", "official", "pypi")]
    [string]$Source = "auto"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$zigDir = Join-Path $root (Join-Path ".toolchain" "zig")
$zigExe = Join-Path $zigDir "zig.exe"

if (Test-Path -LiteralPath $zigExe) {
    $current = & $zigExe version
    Write-Host "Zig already installed: $current ($zigExe)"
    exit 0
}

function Install-FromArchive([string]$archive, [string]$workDir, [string]$label) {
    $extract = Join-Path $workDir "extract"
    $expandable = $archive
    if ([IO.Path]::GetExtension($archive) -ne ".zip") {
        $expandable = Join-Path $workDir "archive.zip"
        Copy-Item -LiteralPath $archive -Destination $expandable -Force
    }
    Expand-Archive -LiteralPath $expandable -DestinationPath $extract -Force

    $inner = Get-ChildItem -LiteralPath $extract -Directory | Select-Object -First 1
    $source = $inner.FullName
    # The PyPI wheel keeps zig.exe in a nested "ziglang" directory.
    $nested = Join-Path $inner.FullName "ziglang"
    if (Test-Path -LiteralPath (Join-Path $nested "zig.exe")) {
        $source = $nested
    }

    New-Item -ItemType Directory -Path $zigDir -Force | Out-Null
    Get-ChildItem -LiteralPath $source -Force | Move-Item -Destination $zigDir -Force
    if (-not (Test-Path -LiteralPath $zigExe)) { throw "zig.exe not found after extracting $label" }
    $installed = & $zigExe version
    Write-Host "Zig installed from $label`: $installed ($zigExe)"
}

function Install-Official([string]$workDir) {
    $candidates = @(
        "https://ziglang.org/download/$Version/zig-windows-x86_64-$Version.zip",
        "https://ziglang.org/download/$Version/zig-x86_64-windows-$Version.zip"
    )
    $archive = Join-Path $workDir "zig.zip"
    foreach ($url in $candidates) {
        try {
            Write-Host "downloading $url"
            Invoke-WebRequest -Uri $url -OutFile $archive -TimeoutSec 600 -UseBasicParsing
            if ((Get-Item -LiteralPath $archive).Length -gt 1MB) {
                Install-FromArchive $archive $workDir "ziglang.org"
                return $true
            }
        } catch {
            Write-Host "  failed: $($_.Exception.Message)"
        }
    }
    return $false
}

function Install-PyPI([string]$workDir) {
    # Some networks stall on large downloads from ziglang.org; the `ziglang`
    # wheel on PyPI ships the very same toolchain and is served by a CDN.
    $metaUrl = "https://pypi.org/pypi/ziglang/$Version/json"
    Write-Host "downloading $metaUrl"
    $meta = Invoke-RestMethod -Uri $metaUrl -TimeoutSec 120

    $tag = if ([Environment]::Is64BitProcess) { "win_amd64" } else { "win32" }
    $file = $meta.urls | Where-Object { $_.filename -like "*-$tag.whl" } | Select-Object -First 1
    if (-not $file) { throw "no PyPI wheel for ziglang $Version ($tag)" }

    $archive = Join-Path $workDir "ziglang.whl"
    Write-Host "downloading $($file.url)"
    Invoke-WebRequest -Uri $file.url -OutFile $archive -TimeoutSec 1200 -UseBasicParsing

    $actual = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    $expected = $file.digests.sha256
    if ($expected -and $actual -ne $expected) {
        throw "sha256 mismatch for $($file.filename): expected $expected, got $actual"
    }
    Write-Host "sha256 verified: $actual"
    Install-FromArchive $archive $workDir "PyPI ziglang wheel"
}

$tempDir = Join-Path ([IO.Path]::GetTempPath()) ("bpc-zig-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tempDir -Force | Out-Null

try {
    $installed = $false
    if ($Source -eq "official" -or $Source -eq "auto") {
        $installed = Install-Official $tempDir
    }
    if (-not $installed) {
        if ($Source -eq "official") { throw "cannot download Zig $Version from ziglang.org" }
        Write-Host "ziglang.org unavailable, falling back to PyPI"
        Install-PyPI $tempDir
    }
} finally {
    Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue
}
