param(
    [string]$Filter = "",
    [int]$Runs = 7,
    [string]$Bpc = "",
    [switch]$NoRust
)
$env:CARGO_INCREMENTAL = "0"

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
if (-not $Bpc) {
    $hostIsWindows = -not [bool]$IsLinux
    $candidate = if ($hostIsWindows) { "bpc.exe" } else { "bpc" }
    $Bpc = Join-Path $root "target/debug/$candidate"
}
if (-not (Test-Path $Bpc)) {
    throw "bpc not found: $Bpc`nBuild it first: cargo build -p bpc-cli"
}

$build = Join-Path $PSScriptRoot "build"
New-Item -ItemType Directory -Force $build | Out-Null

function Invoke-Timed([string]$exe, [int]$runs) {
    $best = [double]::MaxValue
    $output = ""
    for ($i = 0; $i -lt ($runs + 1); $i++) {
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $output = (& $exe 2>&1 | Out-String).Trim()
        $sw.Stop()
        if ($i -gt 0 -and $sw.Elapsed.TotalMilliseconds -lt $best) {
            $best = $sw.Elapsed.TotalMilliseconds
        }
    }
    return @($best, $output)
}

$bplusSources = Get-ChildItem -Path $PSScriptRoot -Filter *.bplus | Sort-Object Name
if ($Filter) {
    $bplusSources = $bplusSources | Where-Object { $_.BaseName -like "*$Filter*" }
}
if ($bplusSources.Count -eq 0) {
    throw "no benchmarks matched filter '$Filter'"
}

$rows = @()

foreach ($src in $bplusSources) {
    $name = $src.BaseName
    $bpcExe = Join-Path $build "${name}_bpc.exe"

    Write-Host "[build] $name (B-Plus)"
    & $Bpc run --release $src.FullName -o $bpcExe | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "bpc failed for $name" }

    $bpcTime, $bpcOut = Invoke-Timed $bpcExe $Runs

    $rustTime = $null
    $rustOut = $null
    $ratio = $null

    if (-not $NoRust) {
        $rs = Join-Path $PSScriptRoot "rust/$name.rs"
        if (Test-Path $rs) {
            $rsExe = Join-Path $build "${name}_rs.exe"
            Write-Host "[build] $name (Rust)"
            & rustc -C opt-level=3 -C target-cpu=native $rs -o $rsExe 2>&1 | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "rustc failed for $name" }
            $rustTime, $rustOut = Invoke-Timed $rsExe $Runs
            if ($rustTime -gt 0) { $ratio = $bpcTime / $rustTime }
        }
    }

    $status = "ok"
    if ($null -ne $rustOut -and $bpcOut -ne $rustOut) {
        $status = "OUTPUT MISMATCH (rust: $rustOut)"
    }

    $rows += [pscustomobject]@{
        Benchmark = $name
        BplusMs   = [math]::Round($bpcTime, 2)
        RustMs    = if ($null -ne $rustTime) { [math]::Round($rustTime, 2) } else { "-" }
        Ratio     = if ($null -ne $ratio) { [math]::Round($ratio, 2) } else { "-" }
        Output    = $bpcOut
        Status    = $status
    }
}

$rows | Format-Table -AutoSize

Write-Host ""
Write-Host "Ratio = B-Plus time / Rust time (lower is better, < 1.00 beats Rust)."
Write-Host "Best of $Runs run(s), process startup included."
Write-Host "Note: Rust sources use the same algorithm as the B-Plus sources."

$mismatch = $rows | Where-Object { $_.Status -ne "ok" }
if ($mismatch) {
    Write-Host ""
    Write-Host "FAILURES:"
    $mismatch | Format-Table -AutoSize
    exit 1
}
