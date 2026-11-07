param(
    [string]$Version = "0.14.1"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$zigDir = Join-Path $root ".toolchain\zig"
$zigExe = Join-Path $zigDir "zig.exe"

if (Test-Path -LiteralPath $zigExe) {
    $current = & $zigExe version
    Write-Host "Zig already installed: $current ($zigExe)"
    exit 0
}

$candidates = @(
    "https://ziglang.org/download/$Version/zig-windows-x86_64-$Version.zip",
    "https://ziglang.org/download/$Version/zig-x86_64-windows-$Version.zip"
)

$tempDir = Join-Path ([IO.Path]::GetTempPath()) ("bpc-zig-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tempDir -Force | Out-Null
$archive = Join-Path $tempDir "zig.zip"

try {
    $downloaded = $false
    foreach ($url in $candidates) {
        try {
            Write-Host "downloading $url"
            Invoke-WebRequest -Uri $url -OutFile $archive -TimeoutSec 600 -UseBasicParsing
            if ((Get-Item -LiteralPath $archive).Length -gt 1MB) {
                $downloaded = $true
                break
            }
        } catch {
            Write-Host "  failed: $($_.Exception.Message)"
        }
    }
    if (-not $downloaded) { throw "cannot download Zig $Version" }

    $extract = Join-Path $tempDir "extract"
    Expand-Archive -LiteralPath $archive -DestinationPath $extract -Force
    $inner = Get-ChildItem -LiteralPath $extract -Directory | Select-Object -First 1
    New-Item -ItemType Directory -Path $zigDir -Force | Out-Null
    Get-ChildItem -LiteralPath $inner.FullName -Force | Move-Item -Destination $zigDir -Force

    if (-not (Test-Path -LiteralPath $zigExe)) { throw "zig.exe not found after extraction" }
    $installed = & $zigExe version
    Write-Host "Zig installed: $installed ($zigExe)"
} finally {
    Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue
}
