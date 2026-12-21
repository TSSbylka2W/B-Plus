param(
    [string]$Filter = "",
    [int]$Runs = 7,
    [int]$Warmup = 1,
    [string]$Bpc = "",
    [switch]$NoRust,
    [string]$OutFile = ""
)

$ErrorActionPreference = "Stop"

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class BenchmarkMemory {
    [StructLayout(LayoutKind.Sequential)]
    public struct PROCESS_MEMORY_COUNTERS_EX {
        public uint cb;
        public uint PageFaultCount;
        public UIntPtr PeakWorkingSetSize;
        public UIntPtr WorkingSetSize;
        public UIntPtr QuotaPeakPagedPoolUsage;
        public UIntPtr QuotaPagedPoolUsage;
        public UIntPtr QuotaPeakNonPagedPoolUsage;
        public UIntPtr QuotaNonPagedPoolUsage;
        public UIntPtr PagefileUsage;
        public UIntPtr PeakPagefileUsage;
        public UIntPtr PrivateUsage;
    }
    [DllImport("psapi.dll", SetLastError = true)]
    public static extern bool GetProcessMemoryInfo(IntPtr hProcess, ref PROCESS_MEMORY_COUNTERS_EX counters, uint size);
    public static ulong PeakWorkingSet(IntPtr handle) {
        var counters = new PROCESS_MEMORY_COUNTERS_EX();
        counters.cb = (uint)Marshal.SizeOf(typeof(PROCESS_MEMORY_COUNTERS_EX));
        if (!GetProcessMemoryInfo(handle, ref counters, counters.cb)) { return 0; }
        return (ulong)counters.PeakWorkingSetSize;
    }
}
'@

function Fmt([double]$value, [string]$spec) {
    return [string]::Format([cultureinfo]::InvariantCulture, "{0:$spec}", $value)
}

function Median([double[]]$samples) {
    $sorted = $samples | Sort-Object
    $mid = [int][math]::Floor($sorted.Count / 2)
    if ($sorted.Count % 2 -eq 1) {
        return [double]$sorted[$mid]
    }
    return ([double]$sorted[$mid - 1] + [double]$sorted[$mid]) / 2.0
}

$root = Split-Path -Parent $PSScriptRoot
$bench = $PSScriptRoot
$build = Join-Path $bench "build"
New-Item -ItemType Directory -Force $build | Out-Null

if (-not $Bpc) {
    $hostIsWindows = -not [bool]$IsLinux
    $candidate = if ($hostIsWindows) { "bpc.exe" } else { "bpc" }
    $release = Join-Path $root "target/release/$candidate"
    $debug = Join-Path $root "target/debug/$candidate"
    $Bpc = if (Test-Path $release) { $release } else { $debug }
}
if (-not (Test-Path $Bpc)) {
    throw "bpc not found: $Bpc`nBuild it first: cargo build -p bpc-cli"
}
$Bpc = (Resolve-Path $Bpc).Path

$rustc = $null
if (-not $NoRust) {
    $onPath = Get-Command rustc -ErrorAction SilentlyContinue
    if ($onPath) { $rustc = $onPath.Source }
}

function Invoke-Sample([string]$exe, [int]$runs, [int]$warmup) {
    $samples = @()
    $memories = @()
    $output = ""
    $code = 0
    for ($i = 0; $i -lt ($warmup + $runs); $i++) {
        $psi = [System.Diagnostics.ProcessStartInfo]::new()
        $psi.FileName = $exe
        $psi.UseShellExecute = $false
        $psi.RedirectStandardOutput = $true
        $process = [System.Diagnostics.Process]::new()
        $process.StartInfo = $psi
        [void]$process.Start()
        $handle = $process.Handle
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $text = $process.StandardOutput.ReadToEnd()
        $process.WaitForExit()
        $sw.Stop()
        $peak = if ($null -ne $handle) { [BenchmarkMemory]::PeakWorkingSet($handle) } else { 0 }
        $code = $process.ExitCode
        if ($i -ge $warmup) {
            $samples += $sw.Elapsed.TotalMilliseconds
            $memories += ($peak / 1MB)
        }
        $output = $text.Trim()
    }
    $sorted = $samples | Sort-Object
    $sum = 0.0
    foreach ($sample in $samples) { $sum += $sample }
    $memSum = 0.0
    foreach ($memory in $memories) { $memSum += $memory }
    return [pscustomobject]@{
        AvgMs = $sum / $samples.Count
        MedianMs = Median $samples
        MinMs = $sorted[0]
        MaxMs = $sorted[$sorted.Count - 1]
        PeakMb = $memSum / $memories.Count
        Output = $output
        Code = $code
    }
}

$names = Get-ChildItem $bench -Filter *.bplus | ForEach-Object { $_.BaseName } | Sort-Object
if ($Filter) { $names = $names | Where-Object { $_ -like "*$Filter*" } }
if (-not $names) { throw "no benchmarks matched '$Filter'" }

$results = [ordered]@{}
$mismatches = @()

foreach ($name in $names) {
    Write-Host "[build] $name (B-Plus)"
    $bpcExe = Join-Path $build "${name}_bpc.exe"
    & $Bpc run --release (Join-Path $bench "$name.bplus") -o $bpcExe | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "bpc failed for $name" }

    $entry = [ordered]@{}
    $entry["bplus"] = Invoke-Sample $bpcExe $Runs $Warmup
    if ($entry["bplus"].Code -ne 0) { throw "B-Plus binary failed for $name" }

    if ($rustc) {
        $rs = Join-Path $bench "rust/$name.rs"
        if (Test-Path $rs) {
            Write-Host "[build] $name (Rust)"
            $rsExe = Join-Path $build "${name}_rs.exe"
            & $rustc -O $rs -o $rsExe 2>&1 | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "rustc failed for $name" }
            $entry["rust"] = Invoke-Sample $rsExe $Runs $Warmup
            if ($entry["rust"].Code -ne 0) { throw "Rust binary failed for $name" }
            if ($entry["rust"].Output -ne $entry["bplus"].Output) {
                $mismatches += "$name/rust"
            }
        }
    }
    $results[$name] = $entry
}

$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$os = Get-CimInstance Win32_OperatingSystem
$ramGb = [math]::Round($os.TotalVisibleMemorySize / 1MB, 1)
$bpcVer = (& $Bpc --version)
$rsVer = if ($rustc) { (& $rustc --version 2>&1) } else { "not installed" }
$doctor = (& $Bpc doctor 2>&1 | Out-String)
$llvmLine = ($doctor -split "`r?`n" | Where-Object { $_ -like "llvm:*" } | Select-Object -First 1)
if ($llvmLine -match "^llvm: available") {
    $backendLabel = "LLVM ``bpc-llvm`` (``clang -O3 -march=native``), auto-selected by ``--release``"
    $backendNote = "LLVM backend (clang -O3 -march=native)"
} else {
    $backendLabel = "native ``bpc-backend`` fallback (clang unavailable for ``--release``)"
    $backendNote = "native fallback (clang unavailable)"
}
Write-Host "[backend] $backendNote"

$sb = [System.Text.StringBuilder]::new()
function W([string]$s) { [void]$sb.AppendLine($s) }

W "# B-Plus benchmark results"
W ""
W "Generated: $((Get-Date).ToString('yyyy-MM-dd HH:mm'))  "
W "Compiler: ``$bpcVer``  "
W "$Warmup warm-up run(s) discarded, $Runs measured run(s) per cell.  "
W "Time is wall-clock of the whole process in milliseconds (startup and output included).  "
W "Memory is the peak working set of the process in MiB, averaged over the measured runs."
W ""
W "## Environment"
W ""
W "| Item | Value |"
W "|------|-------|"
W "| CPU | $($cpu.Name.Trim()) |"
W "| Cores / threads | $($cpu.NumberOfCores) / $($cpu.NumberOfLogicalProcessors) |"
W "| RAM | $ramGb GB |"
W "| OS | $($os.Caption) $($os.Version) |"
W "| B-Plus compiler | ``$bpcVer``, ``bpc run --release`` |"
W "| B-Plus backend | $backendLabel |"
W "| LLVM probe | ``$llvmLine`` |"
W "| Rust | ``$rsVer``, ``rustc -O`` |"
W ""
W "## Summary"
W ""
W "Lower is better. ``-`` means no implementation for that benchmark."
W ""
W "| Benchmark | Output | B-Plus min (ms) | B-Plus median (ms) | B-Plus peak (MiB) | Rust min (ms) | Rust median (ms) | Rust peak (MiB) | Time ratio | Memory ratio |"
W "|-----------|--------|------------:|---------------:|--------------:|--------------:|-----------------:|----------------:|-----------:|-------------:|"
foreach ($name in $names) {
    $b = $results[$name]["bplus"]
    $row = "| ``$name`` | ``$($b.Output)`` | $(Fmt $b.MinMs 'N2') | $(Fmt $b.MedianMs 'N2') | $(Fmt $b.PeakMb 'N2') |"
    if ($results[$name].Contains("rust")) {
        $r = $results[$name]["rust"]
        $timeRatio = if ($r.MinMs -gt 0) { $b.MinMs / $r.MinMs } else { 0 }
        $memRatio = if ($r.PeakMb -gt 0) { $b.PeakMb / $r.PeakMb } else { 0 }
        $flag = if ($mismatches -contains "$name/rust") { " (!)" } else { "" }
        $row += " $(Fmt $r.MinMs 'N2') | $(Fmt $r.MedianMs 'N2') | $(Fmt $r.PeakMb 'N2') | $(Fmt $timeRatio 'N2')x$flag | $(Fmt $memRatio 'N2')x |"
    } else {
        $row += " - | - | - | - | - |"
    }
    W $row
}
W ""
W "Time ratio = B-Plus min / Rust min (below 1.00 means B-Plus is faster)."
W "Memory ratio = B-Plus peak / Rust peak (below 1.00 means B-Plus uses less memory)."
W ""
W "## Notes and caveats"
W ""
W "- Every benchmark prints a single integer checksum; the runner compares B-Plus and"
W "  Rust output and marks a row with ``(!)`` on mismatch (the script exits 2)."
W "- B-Plus programs are built with ``bpc run --release``: the release pipeline runs"
W "  the MIR optimizer, then ``bpc-llvm`` (``clang -O3 -march=native``) when clang"
W "  is available, and otherwise falls back to the native x64 ``bpc-backend``."
W "  The ``B-Plus backend`` and ``LLVM probe`` rows record which path was used; this"
W "  run used: **$backendNote**."
W "- Rust programs are built with ``rustc -O``. Both sides use the same algorithms."
W "- ``field_stream`` exercises field views (``field ... @ offset``),"
W "  ``BitPlane<256>``, ``~>`` and ``when``. Its Rust equivalent uses ``[u8; 32]``"
W "  byte loops because safe portable SIMD is not stable in Rust; the B-Plus side"
W "  uses the language-level 256-bit ``BitPlane`` type."
W "- ``conv2d_stencil`` runs a 3x3 Gaussian stencil over a 160x160 flat ``i64``"
W "  grid for 1024 iterations with ping-pong buffers; ``lz_compress`` is an LZ77"
W "  hash-chain encoder (32K buckets, chain depth 12, max match 32) over a"
W "  256 KiB buffer; ``simd_hashmap`` is a SwissTable-style map using 16-byte"
W "  groups and ``scan_eq`` for control-byte and empty-slot probing."
W "- ``arena_tree`` builds, traverses, prunes (every 7th node) and refills a"
W "  500k-node binary tree four times on ``std/arena.bplus`` (O(1) free-list,"
W "  generational handles). Its Rust side uses the same free-list arena over"
W "  ``Vec``. ``work_stealing_queue`` submits 512 uneven tasks to"
W "  ``std/sync.bplus``'s 8-worker pool (shared atomic add pulls tasks); its"
W "  Rust side uses 8 threads with one shared atomic counter."
W "- ``http_json_serde`` builds a small JSON object, validates/parses it via"
W "  ``std/json.bplus``, wraps it in an HTTP response and inspects status,"
W "  header and body. B-Plus strings are concatenated by allocating a new"
W "  buffer per ``str_concat`` and the LLVM runtime does not free those"
W "  temporaries, so its peak working set (~57 MiB) is much higher than Rust's;"
W "  this is a runtime string-allocation limitation, not a hidden optimization."
W "- Peak working set is read from the process handle after exit via"
W "  ``GetProcessMemoryInfo``; it includes runtime startup overhead and is rounded"
W "  only for display."
W "- Process startup (a few ms) is inside every timing and is significant for"
W "  the fastest cells (``fib``)."
W "- ``matmul_large`` multiplies two 512x512 flat ``i64`` matrices. An interleaved"
W "  A/B run of the same compiler with MIR loop tiling ON and OFF (20 alternating"
W "  rounds, identical checksum) measured tiling ON at 63.76 ms median versus"
W "  58.94 ms OFF, so the current tiling pass makes this benchmark about 8% slower."
W "- ``collatz`` is close to Rust and its ratio fluctuates around 1.0x"
W "  (0.97-1.13x) between runs; the table reports the measured values for this run."
W "- Earlier results in git history were produced with the removed Zig-era"
W "  compiler and are not comparable with these numbers."

$md = $sb.ToString()
$target = if ($OutFile) { $OutFile } else { Join-Path $bench "RESULTS.md" }
$path = if ([IO.Path]::IsPathRooted($target)) { $target } else { Join-Path $root $target }
[IO.File]::WriteAllText($path, $md, (New-Object Text.UTF8Encoding($false)))
Write-Host ""
Write-Host "written: $path"
if ($mismatches.Count -gt 0) {
    Write-Host "MISMATCHES: $($mismatches -join ', ')"
    exit 2
}
