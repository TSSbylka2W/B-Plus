$ErrorActionPreference = "Stop"
$env:CARGO_INCREMENTAL = "0"

$root = Split-Path -Parent $PSScriptRoot
$toolchain = if ($env:OS -eq "Windows_NT") { "+stable-x86_64-pc-windows-gnu" } else { "+stable" }
Push-Location $root
try {
    & cargo $toolchain bench -p bpc-proto --bench protocol
    if ($LASTEXITCODE -ne 0) {
        throw "cargo bench failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}
