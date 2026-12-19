param(
    [string]$Filter = "",
    [int]$Runs = 3,
    [switch]$NoRust
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$bpc = Join-Path $root "zig/zig-out/bin/bpc.exe"
if (-not (Test-Path $bpc)) {
    throw "bpc not found: $bpc`nBuild it first: cd zig; zig build"
}

$build = Join-Path $PSScriptRoot "build"
New-Item -ItemType Directory -Force $build | Out-Null

function Invoke-Timed([string]$exe, [int]$runs) {
    $best = [double]::MaxValue
    $output = ""
    for ($i = 0; $i -lt $runs; $i++) {
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $output = (& $exe 2>&1 | Out-String).Trim()
        $sw.Stop()
        if ($sw.Elapsed.TotalMilliseconds -lt $best) {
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
    $bpcExe = Join-Path $build "$name.exe"
    $obj = Join-Path $build "$name.obj"

    Write-Host "[build] $name (B+)"
    & $bpc mir $src.FullName -o $obj | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "bpc mir failed for $name" }
    & $bpc link $obj -o $bpcExe | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "bpc link failed for $name" }

    $bpcTime, $bpcOut = Invoke-Timed $bpcExe $Runs

    $rustTime = $null
    $rustOut = $null
    $ratio = $null

    if (-not $NoRust) {
        $rs = Join-Path $PSScriptRoot "rust/$name.rs"
        if (Test-Path $rs) {
            $rsExe = Join-Path $build "${name}_rs.exe"
            Write-Host "[build] $name (Rust)"
            & rustc -O $rs -o $rsExe 2>&1 | Out-Null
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
        BplusMs   = [math]::Round($bpcTime, 1)
        RustMs    = if ($null -ne $rustTime) { [math]::Round($rustTime, 1) } else { "-" }
        Ratio     = if ($null -ne $ratio) { [math]::Round($ratio, 2) } else { "-" }
        Output    = $bpcOut
        Status    = $status
    }
}

$rows | Format-Table -AutoSize

Write-Host ""
Write-Host "Ratio = B+ time / Rust time (lower is better, < 1.00 beats Rust)."
Write-Host "Best of $Runs run(s), process startup included."

$mismatch = $rows | Where-Object { $_.Status -ne "ok" }
if ($mismatch) {
    Write-Host ""
    Write-Host "FAILURES:"
    $mismatch | Format-Table -AutoSize
    exit 1
}
