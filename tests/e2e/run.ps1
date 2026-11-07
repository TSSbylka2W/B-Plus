param(
    [string]$Bpc = "",
    [ValidateSet("host", "windows", "linux")]
    [string]$Target = "host"
)

$ErrorActionPreference = "Stop"

$e2eDir = $PSScriptRoot
$root = Split-Path -Parent (Split-Path -Parent $e2eDir)
if (-not $Bpc) { $Bpc = Join-Path $root "zig\zig-out\bin\bpc.exe" }
if (-not (Test-Path $Bpc)) {
    throw "bpc.exe not found: $Bpc`nBuild it first:  cd zig; zig build"
}

$hostIsWindows = $true
if ($Target -eq "host") {
    $Target = if ($IsLinux) { "linux" } else { "windows" }
}
$canRun = ($Target -eq "windows" -and $hostIsWindows) -or ($Target -eq "linux" -and -not $hostIsWindows)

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

    if (-not (Test-Path $src)) { $failed++; Write-Host "[FAIL] $name - source not found: $src" -ForegroundColor Red; continue }
    if (-not (Test-Path $exp)) { $failed++; Write-Host "[FAIL] $name - expected output not found: $exp" -ForegroundColor Red; continue }

    if ($canRun) {
        $argList = @("run", $src)
        if ($Target -ne "host") { $argList += @("--target", $Target) }
        $outFile = [System.IO.Path]::GetTempFileName()
        $errFile = [System.IO.Path]::GetTempFileName()
        try {
            $proc = Start-Process -FilePath $Bpc -ArgumentList $argList `
                -NoNewWindow -Wait -PassThru `
                -RedirectStandardOutput $outFile -RedirectStandardError $errFile
            $code = $proc.ExitCode
            $raw = Get-Content $outFile -Raw
            $err = Get-Content $errFile -Raw
        } finally {
            Remove-Item $outFile, $errFile -Force -ErrorAction SilentlyContinue
        }

        $actual = (($raw | Out-String) -replace "\r\n", "`n").Trim()
        $expected = ((Get-Content $exp -Raw) -replace "\r\n", "`n").Trim()

        if ($code -eq 0 -and $actual -eq $expected) {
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
        $image = Join-Path ([System.IO.Path]::GetTempPath()) ("bpc_e2e_" + [System.IO.Path]::GetRandomFileName())
        $outFile = [System.IO.Path]::GetTempFileName()
        $errFile = [System.IO.Path]::GetTempFileName()
        try {
            $proc = Start-Process -FilePath $Bpc `
                -ArgumentList @("run", $src, "--target", $Target, "-o", $image) `
                -NoNewWindow -Wait -PassThru `
                -RedirectStandardOutput $outFile -RedirectStandardError $errFile
            $code = $proc.ExitCode
            $err = Get-Content $errFile -Raw
            $problem = Test-ElfImage $image
        } finally {
            Remove-Item $outFile, $errFile -Force -ErrorAction SilentlyContinue
            Remove-Item $image -Force -ErrorAction SilentlyContinue
        }

        $crossCompiled = ($code -eq 1) -and (($err | Out-String) -match "cannot run")
        if ($crossCompiled -and -not $problem) {
            $passed++
            Write-Host "[ OK ] $name (linux image verified)" -ForegroundColor Green
        } else {
            $failed++
            Write-Host "[FAIL] $name (linux image)" -ForegroundColor Red
            if ($problem) { Write-Host "  problem: $problem" }
            if (-not $crossCompiled) { Write-Host "  unexpected exit code $code" }
            if ($err) { Write-Host "  stderr:   $(($err | Out-String).Trim())" -ForegroundColor Yellow }
        }
    }
}

Write-Host ""
Write-Host "$passed passed, $failed failed"
if ($failed -gt 0) { exit 1 }
