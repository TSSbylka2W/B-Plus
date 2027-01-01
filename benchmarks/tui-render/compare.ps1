$ErrorActionPreference = "Stop"
$env:CARGO_INCREMENTAL = "0"
$dir = $PSScriptRoot
$bpc = "C:\B-Plus\target\release\bpc.exe"
$bun = "C:\Users\Local\AppData\Local\Temp\opencode\bunbase\bun.exe"
$runs = 5

Push-Location $dir
try {
  & $bpc build tui_render_bench.bplus --release -o tui_render_bench.exe *> $null
  if ($LASTEXITCODE -ne 0) { throw "bpc build failed" }

  function Measure-Engine([string]$file, [string[]]$argList) {
    $times = @()
    $out = ""
    for ($i = 0; $i -lt $runs; $i++) {
      $sw = [System.Diagnostics.Stopwatch]::StartNew()
      $out = & $file @argList 2>&1 | Out-String
      $sw.Stop()
      if ($LASTEXITCODE -ne 0) { throw "$file failed: $out" }
      $times += $sw.Elapsed.TotalMilliseconds
    }
    $sorted = $times | Sort-Object
    $median = $sorted[[int][math]::Floor($sorted.Count / 2)]
    [pscustomobject]@{
      Min = ($times | Measure-Object -Minimum).Minimum
      Median = $median
      Runs = ($times | ForEach-Object { [math]::Round($_, 2) }) -join ", "
      Output = ($out -replace "`r?`n", " | ").Trim()
    }
  }

  $bplus = Measure-Engine "$dir\tui_render_bench.exe" @()
  $ts = Measure-Engine $bun @("$dir\tui_render_bench.ts")

  "=== TUI render-core benchmark ($runs runs, 5000 frames, 80x24) ==="
  "B-Plus:     min=$([math]::Round($bplus.Min,2)) ms  median=$([math]::Round($bplus.Median,2)) ms  runs=[$($bplus.Runs)]"
  "TypeScript: min=$([math]::Round($ts.Min,2)) ms  median=$([math]::Round($ts.Median,2)) ms  runs=[$($ts.Runs)]"
  $speed = $ts.Median / $bplus.Median
  "Speedup (median TS / median B-Plus): $([math]::Round($speed,2))x"
  "B-Plus fps (median): $([math]::Round(5000 / ($bplus.Median / 1000), 1))"
  "TS fps (median):     $([math]::Round(5000 / ($ts.Median / 1000), 1))"
  "--- B-Plus output ---"; $bplus.Output
  "--- TypeScript output ---"; $ts.Output
} finally { Pop-Location }
