param(
    [string]$Filter = "",
    [int]$Runs = 5,
    [int]$Warmup = 1,
    [switch]$NoPython,
    [switch]$NoRust,
    [string]$OutFile = ""
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

function Fmt([double]$v, [string]$spec) {
    return [string]::Format([cultureinfo]::InvariantCulture, "{0:$spec}", $v)
}

$root = Split-Path -Parent $PSScriptRoot
$bench = $PSScriptRoot
$build = Join-Path $bench "build"
New-Item -ItemType Directory -Force $build | Out-Null

$bpc = Join-Path $root "zig/zig-out/bin/bpc.exe"
if (-not (Test-Path $bpc)) { throw "bpc not found: $bpc (run: cd zig; zig build)" }

$zig = Join-Path $root ".toolchain/zig/zig.exe"
if (-not (Test-Path $zig)) {
    $onPath = Get-Command zig -ErrorAction SilentlyContinue
    if (-not $onPath) { throw "Zig not found: expected $zig, or zig in PATH" }
    $zig = $onPath.Source
}

$python = $null
if (-not $NoPython) {
    $candidates = @(
        (Join-Path $env:TEMP "bplus-tools/python/python.exe"),
        (Join-Path $env:LOCALAPPDATA "Programs/Python/Python312/python.exe"),
        (Join-Path $env:LOCALAPPDATA "Programs/Python/Python311/python.exe"),
        "C:\Python312\python.exe",
        "C:\Python311\python.exe"
    )
    foreach ($c in $candidates) { if (Test-Path $c) { $python = $c; break } }
    if (-not $python) {
        $onPath = Get-Command python -ErrorAction SilentlyContinue
        if ($onPath) { $python = $onPath.Source }
    }
}

$rustc = $null
if (-not $NoRust) {
    $cargoBin = Join-Path $env:USERPROFILE ".cargo/bin/rustc.exe"
    $onPath = Get-Command rustc -ErrorAction SilentlyContinue
    if ($onPath) { $rustc = $onPath.Source }
    elseif (Test-Path $cargoBin) { $rustc = $cargoBin }
}

# Times one program: `warmup` discarded runs, then `runs` measured ones.
# Returns avg/min/max in milliseconds plus the program output.
function Invoke-Timed([string]$exe, [string[]]$argv, [int]$runs, [int]$warmup) {
    $output = ""
    for ($i = 0; $i -lt $warmup; $i++) {
        $output = (& $exe @argv 2>&1 | Out-String).Trim()
    }
    $samples = @()
    for ($i = 0; $i -lt $runs; $i++) {
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $output = (& $exe @argv 2>&1 | Out-String).Trim()
        $sw.Stop()
        $samples += $sw.Elapsed.TotalMilliseconds
    }
    $m = $samples | Measure-Object -Average -Minimum -Maximum
    return [pscustomobject]@{
        Avg = $m.Average
        Min = $m.Minimum
        Max = $m.Maximum
        Output = $output
        Code = $LASTEXITCODE
    }
}

function Build-All([string]$name) {
    $exes = @{}

    Write-Host "[build] $name (B+)"
    $obj = Join-Path $build "$name-bplus.obj"
    $exe = Join-Path $build "$name-bplus.exe"
    & $bpc mir (Join-Path $bench "$name.bplus") -o $obj | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "bpc mir failed for $name" }
    & $bpc link $obj -o $exe | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "bpc link failed for $name" }
    $exes["bplus"] = @{ Exe = $exe; Argv = @() }

    $cSrc = Join-Path $bench "c/$name.c"
    if (Test-Path $cSrc) {
        Write-Host "[build] $name (C, zig cc)"
        $exe = Join-Path $build "$name-c.exe"
        & $zig cc -O3 -o $exe $cSrc
        if ($LASTEXITCODE -ne 0) { throw "zig cc failed for $name" }
        $exes["c"] = @{ Exe = $exe; Argv = @() }
    }

    $cppSrc = Join-Path $bench "cpp/$name.cpp"
    if (Test-Path $cppSrc) {
        Write-Host "[build] $name (C++, zig c++)"
        $exe = Join-Path $build "$name-cpp.exe"
        & $zig c++ -O3 -std=c++17 -o $exe $cppSrc
        if ($LASTEXITCODE -ne 0) { throw "zig c++ failed for $name" }
        $exes["cpp"] = @{ Exe = $exe; Argv = @() }
    }

    $zigSrc = Join-Path $bench "zig/$name.zig"
    if (Test-Path $zigSrc) {
        Write-Host "[build] $name (Zig)"
        $exe = Join-Path $build "$name-zig.exe"
        & $zig build-exe $zigSrc -O ReleaseFast "-femit-bin=$exe" `
            --cache-dir (Join-Path $build "zig-cache") `
            --global-cache-dir (Join-Path $build "zig-global-cache")
        if ($LASTEXITCODE -ne 0) { throw "zig build-exe failed for $name" }
        $exes["zig"] = @{ Exe = $exe; Argv = @() }
    }

    $rs = Join-Path $bench "rust/$name.rs"
    if ($rustc -and (Test-Path $rs)) {
        Write-Host "[build] $name (Rust)"
        $exe = Join-Path $build "$name-rs.exe"
        & $rustc -O $rs -o $exe 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Write-Host "  rustc failed, skipping Rust for $name"
        } else {
            $exes["rust"] = @{ Exe = $exe; Argv = @() }
        }
    }

    $py = Join-Path $bench "python/$name.py"
    if ($python -and (Test-Path $py)) {
        $exes["python"] = @{ Exe = $python; Argv = @($py) }
    }

    return $exes
}

$langs = @("bplus", "c", "cpp", "zig", "rust", "python")
$labels = @{ bplus = "B+"; c = "C"; cpp = "C++"; zig = "Zig"; rust = "Rust"; python = "Python" }

$names = Get-ChildItem $bench -Filter *.bplus | ForEach-Object { $_.BaseName } | Sort-Object
if ($Filter) { $names = $names | Where-Object { $_ -like "*$Filter*" } }
if (-not $names) { throw "no benchmarks matched '$Filter'" }

$results = [ordered]@{}
$mismatches = @()

foreach ($name in $names) {
    Write-Host ""
    Write-Host "== $name"
    $exes = Build-All $name
    $results[$name] = [ordered]@{}
    $reference = $null
    foreach ($lang in $langs) {
        if (-not $exes.ContainsKey($lang)) { continue }
        $entry = $exes[$lang]
        $t = Invoke-Timed $entry.Exe $entry.Argv $Runs $Warmup
        if ($t.Code -ne 0) { throw "$lang failed for $name (exit $($t.Code))" }
        if ($null -eq $reference) {
            $reference = $t.Output
            $ref_lang = $lang
        }
        $match = ($t.Output -eq $reference)
        if (-not $match) { $mismatches += "$name/$lang" }
        $results[$name][$lang] = [pscustomobject]@{
            Avg = $t.Avg
            Min = $t.Min
            Max = $t.Max
            Output = $t.Output
            Match = $match
        }
        Write-Host ("  {0,-7} avg {1,9} ms  min {2,9}  max {3,9}  out={4}{5}" -f `
            $labels[$lang], (Fmt $t.Avg "N1"), (Fmt $t.Min "N1"), (Fmt $t.Max "N1"), $t.Output, `
            $(if ($match) { "" } else { "  MISMATCH vs $($labels[$ref_lang])" }))    }
}

# ---------------------------------------------------------------- report
$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1)
$os = Get-CimInstance Win32_OperatingSystem
$ramGb = [math]::Round($os.TotalVisibleMemorySize / 1MB, 1)
$zigVer = (& $zig version)
$bpcVer = (& $bpc --version)
$pyVer = if ($python) { (& $python --version 2>&1) } else { "not installed" }
$rsVer = if ($rustc) { (& $rustc --version 2>&1) } else { "not installed" }

$sb = [System.Text.StringBuilder]::new()
function W([string]$s) { [void]$sb.AppendLine($s) }

W "# B+ benchmark results"
W ""
W "Generated: $((Get-Date).ToString('yyyy-MM-dd HH:mm'))  "
W "Compiler: ``$bpcVer``  "
W "$Warmup warm-up run(s) discarded, $Runs measured run(s) per cell.  "
W "Wall-clock of the whole process (startup and printing included), milliseconds."
W ""
W "## Environment"
W ""
W "| Item | Value |"
W "|------|-------|"
W "| CPU | $($cpu.Name.Trim()) |"
W "| Cores / threads | $($cpu.NumberOfCores) / $($cpu.NumberOfLogicalProcessors) |"
W "| RAM | $ramGb GB |"
W "| OS | $($os.Caption) $($os.Version) |"
W "| B+ | ``$bpcVer`` (no optimization flags: 0.2.2 has none) |"
W "| C | ``zig cc -O3`` / ``$zigVer`` |"
W "| C++ | ``zig c++ -O3 -std=c++17`` / ``$zigVer`` |"
W "| Zig | ``$zigVer``, ``-O ReleaseFast`` |"
W "| Rust | ``$rsVer``, ``-O`` |"
W "| Python | ``$pyVer``, CPython |"
W ""
W "C and C++ use the bundled Zig toolchain (LLVM) because no gcc/clang/MSVC is"
W "installed on the machine. Both are still compiled with full ``-O3``, so they are"
W "not handicapped; the numbers are simply LLVM -O3. Python is CPython without"
W "PyPy, that is the honest baseline for the language."
W ""
W "## Summary"
W ""
W "Average time in milliseconds, lower is better. ``-`` means the language has no"
W "implementation of that benchmark."
W ""
$header = "| Benchmark |"
$sep = "|-----------|"
foreach ($lang in $langs) { $header += " $($labels[$lang]) |"; $sep += "------:|" }
W $header
W $sep
foreach ($name in $names) {
    $row = "| ``$name`` |"
    foreach ($lang in $langs) {
        if (-not $results[$name].Contains($lang)) { $row += " - |"; continue }
        $cell = Fmt $results[$name][$lang].Avg "N1"
        if (-not $results[$name][$lang].Match) { $cell += " (!)" }
        $row += " $cell |"
    }
    W $row
}
W ""
W "## Relative to C"
W ""
W "``Nx`` = average time divided by the C average (``1.00x`` = as fast as C,"
W "``10.00x`` = ten times slower). ``-`` means no implementation or no C baseline."
W ""
W "| Benchmark | B+ | C++ | Zig | Rust | Python |"
W "|-----------|---:|----:|----:|-----:|-------:|"
foreach ($name in $names) {
    if (-not $results[$name].Contains("c")) { continue }
    $base = $results[$name]["c"].Avg
    $cells = @()
    foreach ($lang in $langs) {
        if ($lang -eq "c") { continue }
        if ($results[$name].Contains($lang)) {
            $cells += ((Fmt ($results[$name][$lang].Avg / $base) "N2") + "x")
        } else { $cells += "-" }
    }
    W "| ``$name`` | $($cells -join ' | ') |"
}
W ""
foreach ($name in $names) {
    W "## ``$name``"
    W ""
    $out = ""
    foreach ($lang in $langs) {
        if ($results[$name].Contains($lang)) { $out = $results[$name][$lang].Output; break }
    }
    W "Output (all languages): ``$out``"
    W ""
    W "| Language | Average (ms) | Min (ms) | Max (ms) | Spread |"
    W "|----------|-------------:|---------:|---------:|-------:|"
    foreach ($lang in $langs) {
        if (-not $results[$name].Contains($lang)) { continue }
        $r = $results[$name][$lang]
        $spread = if ($r.Min -gt 0) { (Fmt (($r.Max - $r.Min) / $r.Min * 100.0) "N1") + "%" } else { "-" }
        $flag = if (-not $r.Match) { " (!)" } else { "" }
        W ("| {0}{1} | {2} | {3} | {4} | {5} |" -f $labels[$lang], $flag, (Fmt $r.Avg "N1"), (Fmt $r.Min "N1"), (Fmt $r.Max "N1"), $spread)
    }
    W ""
}
W "## Notes and caveats"
W ""
W "- ``Spread`` is ``(max - min) / min`` over the measured runs. Large spreads mean"
W "  the machine was noisy during that measurement, not that the language is"
W "  unstable; re-run before trusting a difference smaller than the spread."
W "- Every benchmark prints a single integer checksum. The runner compares the"
W "  printed output of all languages and flags ``(!)`` when they disagree. A row"
W "  with ``(!)`` is not a valid comparison and must be fixed first."
W "- B+ bounds-checks every array access through a runtime call"
W "  (``bpc_bounds_check``). That is deliberate and is part of the measured cost."
W "- B+ has no optimizer in 0.2.2: no inlining, no loop transformations, no"
W "  constant folding across statements. C, C++, Zig and Rust above all have"
W "  LLVM -O3; the gap is mostly that, plus the bounds checks."
W "- Registry and console output are not part of the timed region of interest, but"
W "  they are inside the measured process lifetime; that matters only for the"
W "  fastest cells (``fib``), where startup dominates."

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
