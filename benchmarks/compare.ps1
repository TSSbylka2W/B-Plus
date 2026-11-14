param(
    [string]$Filter = "",
    [int]$Runs = 5,
    [switch]$NoPython,
    [switch]$NoRust,
    [string]$OutFile = ""
)
function Fmt1([double]$v) { return [string]::Format([cultureinfo]::InvariantCulture, "{0:N1}", $v) }
function Fmt2([double]$v) { return [string]::Format([cultureinfo]::InvariantCulture, "{0:N2}", $v) }

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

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
    $onPath = Get-Command rustc -ErrorAction SilentlyContinue
    if ($onPath) { $rustc = $onPath.Source }
    elseif (Test-Path (Join-Path $env:USERPROFILE ".cargo/bin/rustc.exe")) {
        $rustc = Join-Path $env:USERPROFILE ".cargo/bin/rustc.exe"
    }
}

function Invoke-Timed([string]$exe, [string[]]$argv, [int]$runs) {
    $samples = @()
    $output = ""
    for ($i = 0; $i -lt $runs; $i++) {
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $output = (& $exe @argv 2>&1 | Out-String).Trim()
        $sw.Stop()
        $samples += $sw.Elapsed.TotalMilliseconds
    }
    $sorted = $samples | Sort-Object
    $best = $sorted[0]
    $median = $sorted[[int][math]::Floor($sorted.Count / 2)]
    return [pscustomobject]@{ Best = $best; Median = $median; Output = $output; Code = $LASTEXITCODE }
}

function Build-All([string]$name) {
    $exes = @{}

    Write-Host "[build] $name (B+)"
    $obj = Join-Path $build "$name-bplus.obj"
    $exe = Join-Path $build "$name-bplus.exe"
    & $bpc mir (Join-Path $bench "$name.b+") -o $obj | Out-Null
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
        & $zig build-exe $zigSrc -O ReleaseFast "-femit-bin=$exe" --cache-dir (Join-Path $build "zig-cache") --global-cache-dir (Join-Path $build "zig-global-cache")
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

$names = Get-ChildItem $bench -Filter *.b+ | ForEach-Object { $_.BaseName } | Sort-Object
if ($Filter) { $names = $names | Where-Object { $_ -like "*$Filter*" } }
if (-not $names) { throw "no benchmarks matched '$Filter'" }

$results = [ordered]@{}
foreach ($name in $names) {
    $exes = Build-All $name
    $results[$name] = [ordered]@{}
    $reference = $null
    foreach ($lang in $langs) {
        if (-not $exes.ContainsKey($lang)) { continue }
        $entry = $exes[$lang]
        $t = Invoke-Timed $entry.Exe $entry.Argv $Runs
        if ($t.Code -ne 0) { throw "$lang failed for $name (exit $($t.Code))" }
        if ($null -eq $reference) { $reference = $t.Output }
        $match = ($t.Output -eq $reference)
        $results[$name][$lang] = [pscustomobject]@{
            Best = [math]::Round($t.Best, 2)
            Median = [math]::Round($t.Median, 2)
            Output = $t.Output
            Match = $match
        }
        Write-Host ("  {0,-7} {1,9} ms   out={2}{3}" -f $labels[$lang], $t.Best, $t.Output, $(if ($match) { "" } else { "  MISMATCH" }))
    }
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
[void]$sb.AppendLine("# B+ benchmark results")
[void]$sb.AppendLine()
[void]$sb.AppendLine("Generated: $((Get-Date).ToString('yyyy-MM-dd HH:mm'))  ")
[void]$sb.AppendLine("Best of $Runs run(s); wall-clock per whole process, process startup included; no flags beyond `-O`/`ReleaseFast`.")
[void]$sb.AppendLine()
[void]$sb.AppendLine("## Environment")
[void]$sb.AppendLine()
[void]$sb.AppendLine("| Item | Value |")
[void]$sb.AppendLine("|------|-------|")
[void]$sb.AppendLine("| CPU | $($cpu.Name.Trim()) |")
[void]$sb.AppendLine("| Cores / threads | $($cpu.NumberOfCores) / $($cpu.NumberOfLogicalProcessors) |")
[void]$sb.AppendLine("| RAM | $ramGb GB |")
[void]$sb.AppendLine("| OS | $($os.Caption) $($os.Version) |")
[void]$sb.AppendLine("| B+ | ``$bpcVer`` |")
[void]$sb.AppendLine("| Zig | ``$zigVer`` (C and C++ built with ``zig cc`` / ``zig c++``, same LLVM backend) |")
[void]$sb.AppendLine("| Rust | ``$rsVer`` |")
[void]$sb.AppendLine("| Python | ``$pyVer`` |")
[void]$sb.AppendLine()

[void]$sb.AppendLine("## Time (ms, lower is better)")
[void]$sb.AppendLine()
$header = "| Benchmark |"
$sep = "|-----------|"
foreach ($lang in $langs) { if ($labels.ContainsKey($lang)) { $header += " $($labels[$lang]) |"; $sep += "------:|" } }
[void]$sb.AppendLine($header)
[void]$sb.AppendLine($sep)

foreach ($name in $names) {
    $row = "| ``$name`` |"
    foreach ($lang in $langs) {
        if (-not $results[$name].Contains($lang)) { $row += " - |"; continue }
        $cell = Fmt1 $results[$name][$lang].Best
        if (-not $results[$name][$lang].Match) { $cell += " (!)" }
        $row += " $cell |"
    }
    [void]$sb.AppendLine($row)
}

[void]$sb.AppendLine()
[void]$sb.AppendLine("``(!)`` - output differs from the first language in the row order (B+). That means the benchmark is not comparable and needs a fix, not a faster time.")
[void]$sb.AppendLine()

[void]$sb.AppendLine("## Relative to C")
[void]$sb.AppendLine()
[void]$sb.AppendLine("| Benchmark | C | B+ | C++ | Zig | Rust | Python |")
[void]$sb.AppendLine("|-----------|---:|----:|----:|----:|-----:|-------:|")
foreach ($name in $names) {
    if (-not $results[$name].Contains("c")) { continue }
    $base = $results[$name]["c"].Best
    $cells = @()
    foreach ($lang in $langs) {
        if ($results[$name].Contains($lang)) {
            $cells += ((Fmt2 ($results[$name][$lang].Best / $base)) + "x")
        } else { $cells += "-" }
    }
    [void]$sb.AppendLine("| ``$name`` | $($cells -join ' | ') |")
}
[void]$sb.AppendLine()
[void]$sb.AppendLine("``Nx`` = time relative to C (1.00x = same as C, 2.00x = twice slower).")
[void]$sb.AppendLine()

$md = $sb.ToString()
if ($OutFile) {
    $path = if ([IO.Path]::IsPathRooted($OutFile)) { $OutFile } else { Join-Path $root $OutFile }
    [IO.File]::WriteAllText($path, $md, (New-Object Text.UTF8Encoding($false)))
    Write-Host "written: $path"
}
Write-Host ""
Write-Host $md
