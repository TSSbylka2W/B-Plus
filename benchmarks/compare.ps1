param(
    [string]$Filter = "",
    [int]$Runs = 15,
    [int]$Warmup = 100,
    [int]$Cpu = -1,
    [string]$Bpc = "",
    [switch]$NoRust,
    [string]$OutFile = ""
)
$env:CARGO_INCREMENTAL = "0"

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
if ($env:BPC_BENCH_BUILD) {
    $build = $env:BPC_BENCH_BUILD
} elseif (Test-Path "R:\") {
    $build = "R:\tmp\bpc-bench-build"
} else {
    $build = Join-Path $bench "build"
}
New-Item -ItemType Directory -Force $build | Out-Null

$logicalCpus = [Environment]::ProcessorCount
$cpuIndex = if ($Cpu -ge 0) { $Cpu } else { $logicalCpus - 1 }
if ($cpuIndex -ge $logicalCpus) { throw "Cpu $cpuIndex is outside 0..$($logicalCpus - 1)" }
$affinityMask = [IntPtr]([int64]1 -shl $cpuIndex)

$metadata = @{
    arena_tree = @{ Unit = "node allocs"; Units = 2000000.0; Bytes = 48000000.0; Note = "4 rounds x 500000 node allocations over a single 16000576-byte free-list arena (24-byte node slots + generation stamps); 1 allocation, 0 reallocations" }
    astar_grid = @{ Unit = "queries"; Units = 200.0; Bytes = 1449232.0; Note = "200 A* queries on a 128x128 i64 weight grid inside a single 1449232-byte arena (weights, g, closed, heap, stats); 1 allocation" }
    chacha20 = @{ Unit = "blocks"; Units = 400000.0; Bytes = 25600000.0; Note = "400000 ChaCha20 blocks x 64-byte state" }
    collatz = @{ Unit = "starts"; Units = 999999.0; Bytes = 0.0; Note = "Collatz chains for n = 1..999999 (compute only)" }
    conv2d_stencil = @{ Unit = "cells"; Units = 25563136.0; Bytes = 2045050880.0; Note = "1024 iterations x 158 x 158 stencil cells x (9 reads + 1 write) x 8 B" }
    fib = @{ Unit = "call"; Units = 1.0; Bytes = 0.0; Note = "one iterative fib(32) call" }
    field_stream = @{ Unit = "iterations"; Units = 3000000.0; Bytes = 768000000.0; Note = "3000000 iterations updating a 32-lane i64 plane (32 reads + 32 writes x 8 B) plus branch/bucket pipeline; stack-only, 0 allocations" }
    hash_probe = @{ Unit = "queries"; Units = 250000.0; Bytes = 40000000.0; Note = "250000 binary searches x 20 probes x 8-byte read" }
    http_json_serde = @{ Unit = "requests"; Units = 50000.0; Bytes = 65536.0; Note = "50000 JSON build/validate/parse and HTTP response cycles inside a single 65536-byte arena (fixed byte buffers, zero heap strings); 1 allocation" }
    json_scan = @{ Unit = "iterations"; Units = 2500000.0; Bytes = 120000000.0; Note = "2500000 iterations x (32-byte scan_eq + 16-byte shuffle_lut)" }
    loop_sum = @{ Unit = "iterations"; Units = 20000000.0; Bytes = 0.0; Note = "20000000 iterations of sum += (i*i) % 97 (compute only)" }
    lz_compress = @{ Unit = "input bytes"; Units = 1048576.0; Bytes = 1048576.0; Note = "4 rounds x 262144-byte LZ77 input over a single 4718592-byte arena (input, heads, prev, out); 1 allocation" }
    matmul = @{ Unit = "FMAs"; Units = 262144.0; Bytes = 98304.0; Note = "64^3 multiply-adds; dataset = 3 matrices x 64^2 x 8 B" }
    matmul_large = @{ Unit = "FMAs"; Units = 134217728.0; Bytes = 6291456.0; Note = "512^3 multiply-adds; dataset = 3 matrices x 512^2 x 8 B" }
    mixed_pipeline = @{ Unit = "rounds"; Units = 20000.0; Bytes = 1024.0; Note = "20000 rounds of 1024-byte LCG fill, parsing state machine, 64-element sort and reduction over stack buffers; 0 allocations" }
    mpmc_pipeline = @{ Unit = "items"; Units = 200000.0; Bytes = 1600000.0; Note = "200000 sequential transform pipeline items (two hash stages per item) on a single thread; 0 allocations" }
    nbody = @{ Unit = "pairs"; Units = 48000.0; Bytes = 640000.0; Note = "4000 steps x 12 ordered pairs; state = 5 f64 arrays x 4 particles x 8 B per step" }
    neuro_tokens = @{ Unit = "tokens"; Units = 100.0; Bytes = 1310976.0; Note = "100 tokens x 3 spike ticks x 10240 blocks x 16 i64 words over a single 1310976-byte i64 arena (163840 region words + 32 scratch slots); 2% mask updates; 1 allocation" }
    parallel_reduce = @{ Unit = "iterations"; Units = 16000000.0; Bytes = 0.0; Note = "8 x 2000000 sequential LCG reduction iterations (single thread, compute only); 0 allocations" }
    raytrace_bvh = @{ Unit = "rays"; Units = 60000.0; Bytes = 2164488.0; Note = "60000 rays against an 8192-triangle BVH inside a single 2164488-byte arena (vertices, centroids, order, 80-byte nodes, stack); 1 allocation" }
    regex_dfa = @{ Unit = "input bytes"; Units = 8388608.0; Bytes = 8388608.0; Note = "8388608 input bytes scanned by a parsed regex NFA/DFA built inside a single 10518272-byte arena; 1 allocation" }
    sha256_blocks = @{ Unit = "blocks"; Units = 65536.0; Bytes = 4194304.0; Note = "65536 SHA-256 compression calls on 64-byte blocks" }
    sieve = @{ Unit = "integers"; Units = 50000.0; Bytes = 400008.0; Note = "sieve up to 50000 over a 50001-entry i64 array" }
    simd_hashmap = @{ Unit = "operations"; Units = 3733334.0; Bytes = 18874368.0; Note = "1M inserts, 2M lookups, 333334 removals and 200k insert/lookup pairs over 16-byte-group ctrl and table buffers (2 MiB + 16 MiB)" }
    sobel_blur_simd = @{ Unit = "pixels"; Units = 1048576.0; Bytes = 12829440.0; Note = "Sobel over 1024x1024 pixels after horizontal/vertical blur; single 12829440-byte arena (3 x 4276480-byte 1028x2080 byte-pair buffers); 1 allocation" }
    sort = @{ Unit = "elements"; Units = 4000.0; Bytes = 32000.0; Note = "insertion sort of 4000 i64 values on stack arrays (0 allocations)" }
    branch_heavy = @{ Unit = "elements"; Units = 200000000.0; Bytes = 0.0; Note = "200000000 xorshift64 samples driving unpredictable even/odd branches with wrapping multiply-add and rotate-xor; both sides run the identical streaming loop with seed and count from argv and black_box on input/output" }
    branchless_filter = @{ Unit = "elements"; Units = 200000000.0; Bytes = 0.0; Note = "200000000 xorshift64 samples filtered with x > 500000 and summed; both sides run the identical streaming loop with seed and count from argv and black_box on input/output" }
    byte_scan = @{ Unit = "bytes"; Units = 209715200.0; Bytes = 0.0; Note = "200 passes x 1048576-byte buffer scanned for Z; both sides allocate one 1 MiB buffer (1 allocation, 0 reallocations) and perform identical passes" }
    const_modulo = @{ Unit = "iterations"; Units = 200000000.0; Bytes = 0.0; Note = "200000000 iterations of acc += i % 1000007 with runtime argv count and black_box on input/output" }
    sum_xorshift = @{ Unit = "elements"; Units = 200000000.0; Bytes = 0.0; Note = "200000000 xorshift64 samples reduced modulo 1000000 and summed; both sides stream the identical sequence without heap buffers (0 allocations)" }
    varint_decode = @{ Unit = "values"; Units = 1000000.0; Bytes = 3000000.0; Note = "1000000 3-byte varints decoded from a single 3000000-byte payload buffer; 1 allocation" }
    xorshift_chain = @{ Unit = "iterations"; Units = 200000000.0; Bytes = 0.0; Note = "200000000 xorshift64 state updates with runtime argv seed/count and black_box on input/output" }
    work_stealing_queue = @{ Unit = "tasks"; Units = 512.0; Bytes = 0.0; Note = "512 tasks with cost-scaled sequential compute loops (single thread); 0 allocations" }
}

if (-not $Bpc) {
    $hostIsWindows = -not [bool]$IsLinux
    $candidate = if ($hostIsWindows) { "bpc.exe" } else { "bpc" }
    $ramRelease = Join-Path "R:\bpc-target\release" $candidate
    $ramDebug = Join-Path "R:\bpc-target\debug" $candidate
    $release = Join-Path $root "target/release/$candidate"
    $debug = Join-Path $root "target/debug/$candidate"
    $Bpc = if (Test-Path $ramRelease) { $ramRelease } elseif (Test-Path $ramDebug) { $ramDebug } elseif (Test-Path $release) { $release } else { $debug }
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

function Invoke-Sample([string]$exe, [int]$runs, [int]$warmup, $pinMask) {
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
        if ($null -ne $pinMask) {
            try { $process.ProcessorAffinity = $pinMask } catch { }
        }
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
    $peakMax = 0.0
    foreach ($memory in $memories) { if ($memory -gt $peakMax) { $peakMax = $memory } }
    return [pscustomobject]@{
        AvgMs = $sum / $samples.Count
        MedianMs = Median $samples
        MinMs = $sorted[0]
        MaxMs = $sorted[$sorted.Count - 1]
        PeakMb = $peakMax
        Output = $output
        Code = $code
    }
}

$names = Get-ChildItem $bench -Filter *.bplus | Where-Object { $_.BaseName -notlike '*_cuda*' -and $_.BaseName -notlike '*_part*' } | ForEach-Object { $_.BaseName } | Sort-Object
if ($Filter) { $names = $names | Where-Object { $_ -like "*$Filter*" } }
if (-not $names) { throw "no benchmarks matched '$Filter'" }

$results = [ordered]@{}
$mismatches = @()
$gpuInfo = [ordered]@{
    Available = $false
    Device = "-"
    MinMs = $null
    AvgMs = $null
    TokPerSec = $null
    Checksum = "-"
    Expected = "4097375674"
    Verified = $false
    Reason = "GPU benchmark helper not found"
}

foreach ($name in $names) {
    Write-Host "[build] $name (B-Plus)"
    $bpcExe = Join-Path $build "${name}_bpc.exe"
    & $Bpc run --release (Join-Path $bench "$name.bplus") -o $bpcExe | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "bpc failed for $name" }

    $meta = $metadata[$name]
    $threads = if ($meta -and $meta.Threads) { [int]$meta.Threads } else { 1 }
    $pinMask = if ($threads -gt 1) { $null } else { $affinityMask }
    $entry = [ordered]@{}
    $entry["bplus"] = Invoke-Sample $bpcExe $Runs $Warmup $pinMask
    if ($entry["bplus"].Code -ne 0) { throw "B-Plus binary failed for $name" }

    if ($name -eq "neuro_tokens") {
        $helper = Join-Path $bench "neuro_tokens_cuda.bplus"
        if (Test-Path $helper) {
            Write-Host "[gpu] neuro_tokens (nvcuda)"
            $gpuRuns = [Math]::Max($Runs, 1)
            $previousErrorAction = $ErrorActionPreference
            $ErrorActionPreference = "Continue"
            $gpuText = (& $Bpc gpu-bench $helper --runs $gpuRuns 2>&1 | Out-String)
            $gpuExit = $LASTEXITCODE
            $ErrorActionPreference = $previousErrorAction
            if ($gpuText -match "gpu-bench: device NVIDIA (.+)") {
                $gpuInfo.Device = $Matches[1].Trim()
            }
            if ($gpuText -match "gpu-bench: unavailable \((.+)\)") {
                $gpuInfo.Reason = $Matches[1].Trim()
            } elseif ($gpuText -match "gpu-bench: checksum (\d+) expected (\d+) (\w+)") {
                $gpuInfo.Checksum = $Matches[1]
                $gpuInfo.Expected = $Matches[2]
                $gpuInfo.Verified = ($Matches[3] -eq "verified")
                if ($gpuText -match "gpu-bench: min_ms ([0-9.]+) avg_ms ([0-9.]+) tokens (\d+) tok/s ([0-9.]+)") {
                    $gpuInfo.MinMs = [double]::Parse($Matches[1], [cultureinfo]::InvariantCulture)
                    $gpuInfo.AvgMs = [double]::Parse($Matches[2], [cultureinfo]::InvariantCulture)
                    $gpuInfo.TokPerSec = [double]::Parse($Matches[4], [cultureinfo]::InvariantCulture)
                    $gpuInfo.Available = ($gpuExit -eq 0) -and $gpuInfo.Verified
                } else {
                    $gpuInfo.Reason = "GPU kernel produced no timing line"
                }
            } else {
                $gpuInfo.Reason = ($gpuText.Trim() -replace "`r?`n", " | ")
            }
            if (-not $gpuInfo.Available -and $gpuInfo.Verified) {
                $gpuInfo.Reason = "bpc gpu-bench exited with code $gpuExit"
            }
            if (-not $gpuInfo.Available -and -not $gpuInfo.Verified -and $gpuInfo.Checksum -ne "-") {
                $gpuInfo.Reason = "checksum mismatch (got $($gpuInfo.Checksum), expected $($gpuInfo.Expected))"
            }
        }
    }

    if ($rustc) {
        $rs = Join-Path $bench "rust/$name.rs"
        if (Test-Path $rs) {
            Write-Host "[build] $name (Rust)"
            $rsExe = Join-Path $build "${name}_rs.exe"
            & $rustc -C opt-level=3 -C target-cpu=native $rs -o $rsExe 2>&1 | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "rustc failed for $name" }
            $entry["rust"] = Invoke-Sample $rsExe $Runs $Warmup $pinMask
            if ($entry["rust"].Code -ne 0) { throw "Rust binary failed for $name" }
            if ($entry["rust"].Output -ne $entry["bplus"].Output) {
                $mismatches += "$name/rust"
            }
        }
    }
    $results[$name] = $entry
}

$cpuInfo = Get-CimInstance Win32_Processor | Select-Object -First 1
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
W "Generated: $((Get-Date).ToString('yyyy-MM-dd HH:mm'))"
W "Compiler: ``$bpcVer``"
W "$Warmup warm-up run(s) discarded, $Runs measured run(s) per cell."
W "Time is wall-clock of the whole process in milliseconds (startup and output included)."
W "Peak RSS is the maximum peak working set of the process in MiB observed over the measured runs."
W ""
W "## Environment"
W ""
W "| Item | Value |"
W "|------|-------|"
W "| CPU | $($cpuInfo.Name.Trim()) |"
W "| Cores / threads | $($cpuInfo.NumberOfCores) / $($cpuInfo.NumberOfLogicalProcessors) |"
W "| RAM | $ramGb GB |"
W "| OS | $($os.Caption) $($os.Version) |"
W "| B-Plus compiler | ``$bpcVer``, ``bpc run --release`` |"
W "| B-Plus backend | $backendLabel |"
W "| Affinity | all benchmarks are single-threaded and pinned to logical CPU $cpuIndex ($logicalCpus available) |"
W "| LLVM probe | ``$llvmLine`` |"
W "| Rust | ``$rsVer``, ``rustc -C opt-level=3 -C target-cpu=native`` |"
W ""
W "## Summary"
W ""
W "Lower is better. ``-`` means no implementation for that benchmark."
W ""
W "| Benchmark | Output | B-Plus min (ms) | B-Plus median (ms) | B-Plus peak RSS (MiB) | Rust min (ms) | Rust median (ms) | Rust peak RSS (MiB) | Time ratio | Memory ratio |"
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
W "Memory ratio = B-Plus peak RSS / Rust peak RSS (below 1.00 means B-Plus uses less memory)."
W ""
W "## Token throughput"
W ""
W "``tok/s = 100 * 1000 / min_ms`` using the whole-process minimum wall time for the CPU columns and the CUDA-event minimum kernel time for the GPU columns."
W ""
W "| Benchmark | B-Plus min (ms) | B-Plus tok/s | Rust min (ms) | Rust tok/s | GPU min (ms) | GPU tok/s | GPU checksum |"
W "|-----------|----------------:|-------------:|--------------:|-----------:|-------------:|----------:|--------------|"
foreach ($name in $names) {
    $meta = $metadata[$name]
    if ($meta -and $meta.Unit -eq "tokens") {
        $b = $results[$name]["bplus"]
        $bTok = if ($b.MinMs -gt 0) { $meta.Units * 1000.0 / $b.MinMs } else { 0.0 }
        $row = "| ``$name`` | $(Fmt $b.MinMs 'N2') | $(Fmt $bTok 'N2') |"
        if ($results[$name].Contains("rust")) {
            $r = $results[$name]["rust"]
            $rTok = if ($r.MinMs -gt 0) { $meta.Units * 1000.0 / $r.MinMs } else { 0.0 }
            $row += " $(Fmt $r.MinMs 'N2') | $(Fmt $rTok 'N2') |"
        } else {
            $row += " - | - |"
        }
        if ($gpuInfo.Available -and $null -ne $gpuInfo.MinMs -and $null -ne $gpuInfo.TokPerSec) {
            $gpuCheck = if ($gpuInfo.Verified) { "$($gpuInfo.Checksum) (verified)" } else { "$($gpuInfo.Checksum) (unverified)" }
            $row += " $(Fmt $gpuInfo.MinMs 'N3') | $(Fmt $gpuInfo.TokPerSec 'N2') | ``$gpuCheck`` |"
        } else {
            $row += " unavailable | unavailable | ``$($gpuInfo.Checksum)`` ($($gpuInfo.Reason)) |"
        }
        W $row
    }
}
W ""
W "## GPU execution"
W ""
if ($gpuInfo.Available) {
    W "GPU kernel: NVIDIA $($gpuInfo.Device), CUDA-event min $((Fmt $gpuInfo.MinMs 'N3')) ms, average $((Fmt $gpuInfo.AvgMs 'N3')) ms over the measured launches."
    W "GPU checksum: ``$($gpuInfo.Checksum)`` (expected ``$($gpuInfo.Expected)``, verified)."
} else {
    W "GPU execution: **unavailable** ($($gpuInfo.Reason))."
    W "The NVIDIA PTX kernel was not run; no GPU tok/s value is reported."
}
W ""
W "## Latency and throughput"
W ""
W "ns/unit and MB/s are computed from the median wall time of the whole process (startup included). Bytes are the logical workload bytes defined in the metadata table below, not hardware memory bandwidth. ``-`` means no Rust implementation or no meaningful byte-stream denominator."
W ""
W "| Benchmark | Unit | Units | Bytes | B-Plus ns/unit | Rust ns/unit | B-Plus MB/s | Rust MB/s |"
W "|-----------|------|------:|------:|---------------:|-------------:|------------:|-----------:|"
foreach ($name in $names) {
    $meta = $metadata[$name]
    if (-not $meta) {
        $meta = @{ Unit = "run"; Units = 1.0; Bytes = 0.0; Note = "metadata not defined" }
    }
    $b = $results[$name]["bplus"]
    $bNs = if ($meta.Units -gt 0) { $b.MedianMs * 1000000.0 / $meta.Units } else { 0.0 }
    $bMb = if ($meta.Bytes -gt 0 -and $b.MedianMs -gt 0) { $meta.Bytes / ($b.MedianMs * 1000.0) } else { $null }
    $row = "| ``$name`` | $($meta.Unit) | $(Fmt $meta.Units 'N0') | $(Fmt $meta.Bytes 'N0') | $(Fmt $bNs 'N2') |"
    if ($results[$name].Contains("rust")) {
        $r = $results[$name]["rust"]
        $rNs = if ($meta.Units -gt 0) { $r.MedianMs * 1000000.0 / $meta.Units } else { 0.0 }
        $rMb = if ($meta.Bytes -gt 0 -and $r.MedianMs -gt 0) { $meta.Bytes / ($r.MedianMs * 1000.0) } else { $null }
        $bMbText = if ($null -ne $bMb) { Fmt $bMb 'N2' } else { "-" }
        $rMbText = if ($null -ne $rMb) { Fmt $rMb 'N2' } else { "-" }
        $row += " $(Fmt $rNs 'N2') | $bMbText | $rMbText |"
    } else {
        $bMbText = if ($null -ne $bMb) { Fmt $bMb 'N2' } else { "-" }
        $row += " - | $bMbText | - |"
    }
    W $row
}
W ""
W "## Workload metadata"
W ""
W "| Benchmark | Unit | Units | Bytes | Workload definition |"
W "|-----------|------|------:|------:|---------------------|"
foreach ($name in $names) {
    $meta = $metadata[$name]
    if (-not $meta) {
        $meta = @{ Unit = "run"; Units = 1.0; Bytes = 0.0; Note = "metadata not defined" }
    }
    W "| ``$name`` | $($meta.Unit) | $(Fmt $meta.Units 'N0') | $(Fmt $meta.Bytes 'N0') | $($meta.Note) |"
}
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
W "- Rust programs are built with ``rustc -C opt-level=3 -C target-cpu=native``. Both sides implement the same"
W "  workload and must print the same single-integer checksum."
W "- ``neuro_tokens`` runs 100 tokens through 3 ticks of 10240 blocks (16 i64"
W "  words each) over one 1310976-byte i64 arena (163840 region words + 32"
W "  scratch slots), 1 allocation and 0 reallocations on both sides. Both"
W "  implementations use the identical 32-lane max/Galois additive reductions,"
W "  saturating mask updates and deterministic block mixing."
W "- ``field_stream`` updates a 32-element i64 plane, then folds a branch/bucket"
W "  pipeline in the same loop. Both sides use stack arrays (``[32]i64``),"
W "  identical arithmetic and zero heap allocations."
W "- ``mpmc_pipeline``, ``parallel_reduce`` and ``work_stealing_queue`` are"
W "  deterministic single-thread sequential loops on both sides (identical"
W "  iteration counts, arithmetic and checksums, zero heap allocations)."
W "- ``conv2d_stencil`` runs a 3x3 Gaussian stencil over a 160x160 flat ``i64``"
W "  grid for 1024 iterations with ping-pong buffers; ``lz_compress`` is an LZ77"
W "  hash-chain encoder (32K buckets, chain depth 12, max match 32) over a"
W "  256 KiB buffer; ``simd_hashmap`` is a SwissTable-style map using 16-byte"
W "  groups and ``scan_eq`` for control-byte and empty-slot probing."
W "- ``arena_tree`` builds, traverses, prunes (every 7th node) and refills a"
W "  500k-node binary tree four times on a single 16000576-byte free-list arena"
W "  (O(1) free-list, generational handles, 24-byte node slots, 500k generation"
W "  stamps). Both sides perform exactly 1 allocation and 0 reallocations."
W "- ``http_json_serde`` builds a small JSON object, validates/parses it, wraps"
W "  it in an HTTP response and inspects status, header and body, all inside a"
W "  single 65536-byte arena with fixed byte buffers (no heap strings, 1"
W "  allocation and 0 reallocations on both sides)."
W "- ``regex_dfa`` parses a regular expression with a recursive-descent"
W "  parser, builds a Thompson NFA, converts it to a DFA by subset"
W "  construction and scans an 8 MiB deterministic input inside a single"
W "  10518272-byte arena; its Rust mirror performs the same parser/NFA/DFA"
W "  construction and byte scan with the same arena layout."
W "- ``raytrace_bvh`` traces 60000 rays against an 8192-triangle terrain"
W "  BVH using exact integer fixed-point geometry (no floating point), so"
W "  the B-Plus and Rust programs produce bit-identical checksums."
W "- ``sobel_blur_simd`` runs a separable 3x3 box blur and Sobel Gx/Gy on"
W "  a padded 2048x1024 image stored as byte pairs in a single 12829440-byte"
W "  arena (3 x 4276480-byte buffers); both sides use identical byte-indexed"
W "  reads/writes and scalar loops that LLVM may auto-vectorize."
W "- ``astar_grid`` runs 200 A* queries with a binary min-heap, lazy"
W "  deletion and a Manhattan heuristic on a 128x128 weighted grid with"
W "  deterministic obstacles."
W "- ``sha256_blocks`` compresses 65536 deterministic 64-byte blocks with"
W "  standard SHA-256; it is the explicit substitute for an AVX2 Base64"
W "  benchmark, because B-Plus's current vector operations cannot express"
W "  the Base64 ``VPSHUFB`` lookup honestly."
W "- Every benchmark pair implements the identical algorithm, input size,"
W "  iteration count, memory access pattern and checksum. Buffer benchmarks"
W "  perform exactly 1 allocation and 0 reallocations per side; compute-only"
W "  benchmarks perform 0 allocations on both sides. Staged or asymmetric"
W "  workloads are forbidden and the runner exits 2 on any checksum mismatch."
W "- ``simd_hashmap`` performs 1M inserts, 2M lookups and 333334 removals"
W "  on a 16-byte-group control array plus a 16 MiB table using ``scan_eq``"
W "  and bit-mask probing."
W "- Peak working set is read from the process handle after exit via"
W "  ``GetProcessMemoryInfo``; it includes runtime startup overhead and is rounded"
W "  only for display."
W "- Process startup (a few ms) is inside every timing and is significant for"
W "  the fastest cells (``fib``)."
W "- The release MIR pipeline also runs product-lattice branch folding"
W "  (intervals x congruences x KnownBits), closed-form polynomial loop"
W "  reduction, 4-lane monoid loop splitting, and polyhedral loop"
W "  fusion/tiling/interchange/skew where dependence analysis proves legality."
W "- ``matmul_large`` multiplies two 512x512 flat ``i64`` matrices through"
W "  ``mem_read_i64``/``mem_write_i64`` calls. The older 1D loop tiler"
W "  (``opt_tiling.rs``) remains test-only: an interleaved A/B run on the same"
W "  compiler measured it about 8% slower on this benchmark (median 63.76 ms ON"
W "  versus 58.94 ms OFF). The active polyhedral pass handles 2D/3D loops over"
W "  direct array loads/stores and does not transform this call-based body."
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
