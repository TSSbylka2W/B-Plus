param(
    [string]$Bpc = "",
    [ValidateSet("host", "windows", "linux")]
    [string]$Target = "host"
)

$ErrorActionPreference = "Stop"

$e2eDir = $PSScriptRoot
$root = Split-Path -Parent (Split-Path -Parent $e2eDir)
$e2eTemp = Join-Path $root "target/e2e-tmp"
New-Item -ItemType Directory -Path $e2eTemp -Force | Out-Null
# Keep generated executables and captured output under an excluded directory.
$env:TMP = $e2eTemp
$env:TEMP = $e2eTemp
if (-not $Bpc) {
    $hostIsWindows = -not [bool]$IsLinux
    $candidate = if ($hostIsWindows) { "bpc.exe" } else { "bpc" }
    $Bpc = Join-Path $root "target/debug/$candidate"
}
if (-not (Test-Path $Bpc)) {
    throw "bpc not found: $Bpc`nBuild it first: cargo build -p bpc-cli"
}

$hostIsWindows = -not [bool]$IsLinux
if ($Target -eq "host") {
    $Target = if ($hostIsWindows) { "windows" } else { "linux" }
}
$canRun = ($Target -eq "windows" -and $hostIsWindows) -or ($Target -eq "linux" -and -not $hostIsWindows)
$clangAvailable = $null -ne (Get-Command clang -ErrorAction SilentlyContinue)

function Test-ElfImage([string]$Path) {
    if (-not (Test-Path $Path)) { return "file not produced" }
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 120) { return "image too small" }
    if (-not ($bytes[0] -eq 0x7F -and $bytes[1] -eq 0x45 -and $bytes[2] -eq 0x4C -and $bytes[3] -eq 0x46)) {
        return "bad ELF magic"
    }
    if ($bytes[4] -ne 2 -or $bytes[5] -ne 1) { return "not ELF64 little-endian" }
    $type = [BitConverter]::ToUInt16($bytes, 16)
    if ($type -ne 2) { return "not ET_EXEC" }
    $machine = [BitConverter]::ToUInt16($bytes, 18)
    if ($machine -ne 62) { return "not x86_64" }
    $phoff = [BitConverter]::ToUInt64($bytes, 32)
    $phnum = [BitConverter]::ToUInt16($bytes, 56)
    $entry = [BitConverter]::ToUInt64($bytes, 24)
    if ($phnum -lt 1) { return "no program headers" }
    $inSegment = $false
    for ($i = 0; $i -lt $phnum; $i++) {
        $o = $phoff + $i * 56
        $vaddr = [BitConverter]::ToUInt64($bytes, $o + 16)
        $memsz = [BitConverter]::ToUInt64($bytes, $o + 40)
        if ($entry -ge $vaddr -and $entry -lt ($vaddr + $memsz)) { $inSegment = $true }
    }
    if (-not $inSegment) { return "entry outside loadable segments" }
    return $null
}

function Test-PeImage([string]$Path) {
    if (-not (Test-Path $Path)) { return "file not produced" }
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 256) { return "image too small" }
    if (-not ($bytes[0] -eq 0x4D -and $bytes[1] -eq 0x5A)) { return "bad MZ magic" }
    $peoff = [BitConverter]::ToInt32($bytes, 0x3C)
    if ($peoff -lt 0 -or $peoff + 24 -gt $bytes.Length) { return "bad PE offset" }
    if (-not ($bytes[$peoff] -eq 0x50 -and $bytes[$peoff + 1] -eq 0x45 -and
              $bytes[$peoff + 2] -eq 0 -and $bytes[$peoff + 3] -eq 0)) { return "bad PE signature" }
    $machine = [BitConverter]::ToUInt16($bytes, $peoff + 4)
    if ($machine -ne 0x8664) { return "not x86_64" }
    $sections = [BitConverter]::ToUInt16($bytes, $peoff + 6)
    $opt_size = [BitConverter]::ToUInt16($bytes, $peoff + 20)
    $opt = $peoff + 24
    if ($sections -lt 1) { return "no sections" }
    if ($opt + $opt_size -gt $bytes.Length) { return "truncated optional header" }
    $magic = [BitConverter]::ToUInt16($bytes, $opt)
    if ($magic -ne 0x20B) { return "not PE32+" }
    $entry = [BitConverter]::ToUInt32($bytes, $opt + 16)
    $subsystem = [BitConverter]::ToUInt16($bytes, $opt + 68)
    if ($subsystem -ne 3) { return "not a console image" }
    $section_table = $opt + $opt_size
    $entry_in_section = $false
    for ($i = 0; $i -lt $sections; $i++) {
        $o = $section_table + $i * 40
        if ($o + 40 -gt $bytes.Length) { return "truncated section table" }
        $vsize = [BitConverter]::ToUInt32($bytes, $o + 8)
        $vaddr = [BitConverter]::ToUInt32($bytes, $o + 12)
        if ($entry -ge $vaddr -and $entry -lt ($vaddr + [Math]::Max($vsize, 1))) {
            $entry_in_section = $true
        }
    }
    if (-not $entry_in_section) { return "entry outside sections" }
    return $null
}

$cases = Get-Content (Join-Path $e2eDir "cases.txt") | Where-Object {
    $_.Trim() -ne "" -and -not $_.TrimStart().StartsWith("#")
}

$passed = 0
$failed = 0

foreach ($line in $cases) {
    $parts = $line.Split("|") | ForEach-Object { $_.Trim() }
    if ($parts.Count -lt 3) { $failed++; Write-Host "[FAIL] malformed case: $line" -ForegroundColor Red; continue }

    $name = $parts[0]
    $src = Join-Path $root $parts[1]
    $exp = Join-Path $root $parts[2]
    $stdinPath = $null
    if ($parts.Count -ge 4 -and $parts[3].Trim() -ne "") {
        $stdinPath = Join-Path $root $parts[3].Trim()
    }
    $expectedCode = 0
    if ($parts.Count -ge 5 -and $parts[4].Trim() -ne "") {
        $expectedCode = [int]$parts[4].Trim()
    }
    if ($parts.Count -ge 6 -and $parts[5].Trim() -ne "") {
        $targets = $parts[5].Split(",") | ForEach-Object { $_.Trim() }
        if ($targets -notcontains $Target) { continue }
    }
    $mode = ""
    if ($parts.Count -ge 7 -and $parts[6].Trim() -ne "") {
        $mode = $parts[6].Trim()
    }

    if (-not (Test-Path $src)) { $failed++; Write-Host "[FAIL] $name - source not found: $src" -ForegroundColor Red; continue }
    if (-not (Test-Path $exp)) { $failed++; Write-Host "[FAIL] $name - expected output not found: $exp" -ForegroundColor Red; continue }
    if ($stdinPath -and -not (Test-Path $stdinPath)) { $failed++; Write-Host "[FAIL] $name - stdin file not found: $stdinPath" -ForegroundColor Red; continue }

    if ($mode -eq "freestanding") {
        $elf = Join-Path $e2eTemp ("bpc_e2e_" + [System.IO.Path]::GetRandomFileName() + ".elf")
        $flat = Join-Path $e2eTemp ("bpc_e2e_" + [System.IO.Path]::GetRandomFileName() + ".bin")
        $problems = @()
        try {
            $proc = Start-Process -FilePath $Bpc `
                -ArgumentList @("run", $src, "--freestanding", "--base", "0x200000", "-o", $elf) `
                -NoNewWindow -Wait -PassThru -RedirectStandardOutput "${elf}.out" -RedirectStandardError "${elf}.err"
            if ($proc.ExitCode -ne 1) { $problems += "ELF build exit code $($proc.ExitCode)" }
            $err = Get-Content "${elf}.err" -Raw
            if ($err -notmatch "cannot run a freestanding image") { $problems += "ELF build did not report freestanding image" }
            $problem = Test-ElfImage $elf
            if ($problem) {
                $problems += "ELF: $problem"
            } else {
                $bytes = [System.IO.File]::ReadAllBytes($elf)
                $entry = [BitConverter]::ToUInt64($bytes, 24)
                $entryHex = "0x{0:X}" -f $entry
                $expectedEntry = ([IO.File]::ReadAllText($exp)).Trim()
                if ($entryHex -ne $expectedEntry) {
                    $problems += "entry $entryHex (expected $expectedEntry)"
                }
            }
            $proc = Start-Process -FilePath $Bpc `
                -ArgumentList @("run", $src, "--freestanding", "--flat", "--base", "0x100000", "-o", $flat) `
                -NoNewWindow -Wait -PassThru -RedirectStandardOutput "${flat}.out" -RedirectStandardError "${flat}.err"
            if ($proc.ExitCode -ne 1) { $problems += "flat build exit code $($proc.ExitCode)" }
            $err = Get-Content "${flat}.err" -Raw
            if ($err -notmatch "cannot run a freestanding image") { $problems += "flat build did not report freestanding image" }
            if (-not (Test-Path $flat)) {
                $problems += "flat file not produced"
            } else {
                $flatBytes = [System.IO.File]::ReadAllBytes($flat)
                if ($flatBytes.Length -lt 128) { $problems += "flat image too small" }
                if ($flatBytes[0] -eq 0x7F -and $flatBytes[1] -eq 0x45 -and $flatBytes[2] -eq 0x4C -and $flatBytes[3] -eq 0x46) {
                    $problems += "flat image has ELF magic"
                }
                if ((Test-Path $elf) -and ($flatBytes.Length -ne ([System.IO.File]::ReadAllBytes($elf)).Length - 0x100)) {
                    $problems += "flat image size does not match ELF payload"
                }
            }
        } finally {
            Remove-Item $elf, $flat, "${elf}.out", "${elf}.err", "${flat}.out", "${flat}.err" -Force -ErrorAction SilentlyContinue
        }
        if ($problems.Count -eq 0) {
            $passed++
            Write-Host "[ OK ] $name (freestanding ELF + flat image verified)" -ForegroundColor Green
        } else {
            $failed++
            Write-Host "[FAIL] $name (freestanding)" -ForegroundColor Red
            foreach ($problem in $problems) { Write-Host "  $problem" }
        }
        continue
    }

    if ($mode -eq "llvm") {
        $outFile = Join-Path $e2eTemp ("bpc_e2e_" + [System.IO.Path]::GetRandomFileName() + ".out")
        $errFile = Join-Path $e2eTemp ("bpc_e2e_" + [System.IO.Path]::GetRandomFileName() + ".err")
        $irFile = Join-Path $e2eTemp ("bpc_e2e_" + [System.IO.Path]::GetRandomFileName() + ".ll")
        $problems = @()
        try {
            if ($clangAvailable) {
                $argList = @("run", $src, "--backend=llvm")
                $spArgs = @{
                    FilePath = $Bpc
                    ArgumentList = $argList
                    NoNewWindow = $true
                    Wait = $true
                    PassThru = $true
                    RedirectStandardOutput = $outFile
                    RedirectStandardError = $errFile
                }
                if ($stdinPath) { $spArgs.RedirectStandardInput = $stdinPath }
                $proc = Start-Process @spArgs
                $code = $proc.ExitCode
                $raw = Get-Content $outFile -Raw
                $err = Get-Content $errFile -Raw
                $actual = (($raw | Out-String) -replace "\r\n", "`n").Trim()
                $expected = ([IO.File]::ReadAllText($exp) -replace "\r\n", "`n").Trim()
                if ($code -ne $expectedCode) { $problems += "exit code $code (expected $expectedCode)" }
                if ($actual -ne $expected) { $problems += "output mismatch: expected [$expected], actual [$actual]" }
            } else {
                $proc = Start-Process -FilePath $Bpc `
                    -ArgumentList @("emit-llvm", $src, "-o", $irFile) `
                    -NoNewWindow -Wait -PassThru `
                    -RedirectStandardOutput $outFile -RedirectStandardError $errFile
                $code = $proc.ExitCode
                $err = Get-Content $errFile -Raw
                if ($code -ne 0) { $problems += "emit-llvm exit code $code" }
                if (-not (Test-Path $irFile)) {
                    $problems += "IR file not produced"
                } else {
                    $text = [IO.File]::ReadAllText($irFile)
                    if ($text.Trim().Length -eq 0) { $problems += "IR file is empty" }
                    foreach ($marker in @("target triple =", "define i32 @main", "@bpc_rt_", "nounwind willreturn", "!range", "alias.scope")) {
                        if ($text -notlike "*$marker*") { $problems += "IR missing marker: $marker" }
                    }
                }
            }
        } finally {
            Remove-Item $outFile, $errFile, $irFile -Force -ErrorAction SilentlyContinue
        }
        if ($problems.Count -eq 0) {
            $how = if ($clangAvailable) { "llvm" } else { "llvm IR validated" }
            $passed++
            Write-Host "[ OK ] $name ($how)" -ForegroundColor Green
        } else {
            $failed++
            Write-Host "[FAIL] $name (llvm)" -ForegroundColor Red
            foreach ($problem in $problems) { Write-Host "  $problem" }
            if ($err) { Write-Host "  stderr:   $(($err | Out-String).Trim())" -ForegroundColor Yellow }
        }
        continue
    }

    if ($canRun) {
        $argList = @("run", $src)
        if ($Target -ne "host") { $argList += @("--target", $Target) }
        $outFile = Join-Path $e2eTemp ("bpc_e2e_" + [System.IO.Path]::GetRandomFileName() + ".out")
        $errFile = Join-Path $e2eTemp ("bpc_e2e_" + [System.IO.Path]::GetRandomFileName() + ".err")
        try {
            $spArgs = @{
                FilePath = $Bpc
                ArgumentList = $argList
                NoNewWindow = $true
                Wait = $true
                PassThru = $true
                RedirectStandardOutput = $outFile
                RedirectStandardError = $errFile
            }
            if ($stdinPath) { $spArgs.RedirectStandardInput = $stdinPath }
            $proc = Start-Process @spArgs
            $code = $proc.ExitCode
            $raw = Get-Content $outFile -Raw
            $err = Get-Content $errFile -Raw
        } finally {
            Remove-Item $outFile, $errFile -Force -ErrorAction SilentlyContinue
        }

        $actual = (($raw | Out-String) -replace "\r\n", "`n").Trim()
        $expected = ([IO.File]::ReadAllText($exp) -replace "\r\n", "`n").Trim()

        if ($code -eq $expectedCode -and $actual -eq $expected) {
            $passed++
            Write-Host "[ OK ] $name ($Target)" -ForegroundColor Green
        } else {
            $failed++
            Write-Host "[FAIL] $name ($Target, exit code $code)" -ForegroundColor Red
            Write-Host "  expected: $expected"
            Write-Host "  actual:   $actual"
            if ($err) { Write-Host "  stderr:   $(($err | Out-String).Trim())" -ForegroundColor Yellow }
        }
    } else {
        $image = Join-Path $e2eTemp ("bpc_e2e_" + [System.IO.Path]::GetRandomFileName())
        $outFile = Join-Path $e2eTemp ("bpc_e2e_" + [System.IO.Path]::GetRandomFileName() + ".out")
        $errFile = Join-Path $e2eTemp ("bpc_e2e_" + [System.IO.Path]::GetRandomFileName() + ".err")
        try {
            $proc = Start-Process -FilePath $Bpc `
                -ArgumentList @("run", $src, "--target", $Target, "-o", $image) `
                -NoNewWindow -Wait -PassThru `
                -RedirectStandardOutput $outFile -RedirectStandardError $errFile
            $code = $proc.ExitCode
            $err = Get-Content $errFile -Raw
            $problem = if ($Target -eq "linux") { Test-ElfImage $image } else { Test-PeImage $image }
        } finally {
            Remove-Item $outFile, $errFile -Force -ErrorAction SilentlyContinue
            Remove-Item $image -Force -ErrorAction SilentlyContinue
        }

        $errText = $err | Out-String
        $crossCompiled = ($code -eq 1) -and ($errText -match "cannot run") -and -not $problem
        $compileRejected = ($expectedCode -ne 0) -and
            ($code -eq $expectedCode) -and
            ($problem -eq "file not produced") -and
            ($errText -match "error\[E[0-9]{4}\]")

        if ($expectedCode -eq 0 -and $crossCompiled) {
            $passed++
            Write-Host "[ OK ] $name ($Target image verified)" -ForegroundColor Green
        } elseif ($compileRejected) {
            $passed++
            Write-Host "[ OK ] $name ($Target compile diagnostic, exit $code)" -ForegroundColor Green
        } elseif ($crossCompiled) {
            $passed++
            Write-Host "[ OK ] $name ($Target image verified; expected runtime exit $expectedCode)" -ForegroundColor Green
        } else {
            $failed++
            Write-Host "[FAIL] $name ($Target image)" -ForegroundColor Red
            if ($problem) { Write-Host "  problem: $problem" }
            if ($code -ne $expectedCode -and -not $crossCompiled) {
                Write-Host "  unexpected exit code $code (expected $expectedCode)"
            }
            if ($err) { Write-Host "  stderr:   $($errText.Trim())" -ForegroundColor Yellow }
        }
    }
}

Write-Host ""
Write-Host "$passed passed, $failed failed"
if ($failed -gt 0) { exit 1 }
