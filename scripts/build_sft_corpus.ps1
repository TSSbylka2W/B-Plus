param(
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [string]$OutFile = 'R:\tmp\sft_corpus.jsonl',
    [int]$MaxChunkChars = 12000,
    [int]$MaxSourceBytes = 600000,
    [int]$MaxBugfixCommits = 400,
    [switch]$SkipRepo,
    [switch]$SkipStd,
    [switch]$SkipBugfix
)

$ErrorActionPreference = 'Stop'

function New-Writer([string]$path) {
    $dir = Split-Path -Parent $path
    if ($dir -and -not (Test-Path $dir)) {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
    }
    $enc = New-Object System.Text.UTF8Encoding($false)
    return New-Object System.IO.StreamWriter($path, $false, $enc)
}

function Clean-Line([string]$line) {
    $text = $line
    $idx = $text.IndexOf('//')
    if ($idx -ge 0) { $text = $text.Substring(0, $idx) }
    $text = [regex]::Replace($text, '"(?:\\.|[^"\\])*"', '""')
    $text = [regex]::Replace($text, "'(?:\\.|[^'\\])'", "''")
    return $text
}

function Get-BraceDelta([string]$line) {
    $text = Clean-Line $line
    $open = ($text.Length - $text.Replace('{', '').Length)
    $close = ($text.Length - $text.Replace('}', '').Length)
    return @($open, $close)
}

function Test-DeclLine([string]$line) {
    $trim = $line.Trim()
    if (-not $trim) { return $null }
    if ($trim.StartsWith('//') -or $trim.StartsWith('*') -or $trim.StartsWith('/*')) { return $null }
    $pattern = '^\s*(?:pub(?:\([^)]*\))?\s+)?(?:pure\s+)?(?:async\s+|unsafe\s+|const\s+|extern\s+"[^"]*"\s+)*(?:pure\s+)?(fn|struct|enum|trait|union|type|view\s+struct)\s+([A-Za-z_][A-Za-z0-9_]*)'
    $m = [regex]::Match($line, $pattern)
    if ($m.Success) {
        return [pscustomobject]@{ Kind = $m.Groups[1].Value.Trim(); Name = $m.Groups[2].Value }
    }
    return $null
}

function Get-ItemsFromText([string]$text, [string]$relPath, [string]$language) {
    $lines = $text -split "`r?`n"
    $count = $lines.Length
    $items = New-Object System.Collections.Generic.List[object]
    $i = 0
    while ($i -lt $count) {
        $decl = Test-DeclLine $lines[$i]
        if ($null -eq $decl) {
            $i++
            continue
        }
        $start = $i
        $back = 0
        while ($start -gt 0 -and $back -lt 12) {
            $prev = $lines[$start - 1].Trim()
            if ($prev.StartsWith('#[') -or $prev.StartsWith('///') -or $prev.StartsWith('/**') -or $prev.StartsWith('*/') -or $prev.StartsWith('*') -or $prev.StartsWith('//!')) {
                $start--
                $back++
            } else {
                break
            }
        }
        $depth = 0
        $seenOpen = $false
        $end = $i
        $limit = [Math]::Min($count - 1, $i + 260)
        $terminated = $false
        $j = $i
        while ($j -le $limit) {
            $delta = Get-BraceDelta $lines[$j]
            $open = $delta[0]
            $close = $delta[1]
            if ($open -gt 0) { $seenOpen = $true }
            $depth += ($open - $close)
            if (-not $seenOpen -and $lines[$j].TrimEnd().EndsWith(';')) {
                $terminated = $true
                break
            }
            if ($seenOpen -and $depth -le 0) {
                $end = $j
                $terminated = $true
                break
            }
            $j++
        }
        if (-not $terminated) {
            $i++
            continue
        }
        if ($end -lt $i) { $end = $i }
        $blockLines = New-Object System.Collections.Generic.List[string]
        for ($k = $start; $k -le $end; $k++) {
            $blockLines.Add($lines[$k])
        }
        $block = ($blockLines -join "`n").Trim()
        if ($block.Length -gt 0 -and $block.Length -le ($MaxChunkChars * 2)) {
            if ($block.Length -gt $MaxChunkChars) {
                $block = $block.Substring(0, $MaxChunkChars)
            }
            $header = ''
            $headerEnd = [Math]::Min($items.Count, 0)
            if ($start -gt 0) {
                $hEnd = [Math]::Min($start - 1, 14)
                $header = (($lines[0..$hEnd]) -join "`n").Trim()
                if ($header.Length -gt 900) { $header = $header.Substring(0, 900) }
            }
            $items.Add([pscustomobject]@{
                Path = $relPath
                Language = $language
                Kind = $decl.Kind
                Name = $decl.Name
                Header = $header
                Code = $block
            })
        }
        $i = $end + 1
    }
    return $items
}

function Write-Example($writer, [string]$prompt, [string]$response, [string]$source, [string]$language, [string]$path, [int]$weight, [System.Collections.Hashtable]$stats) {
    if (-not $prompt -or -not $response) { return }
    $obj = [ordered]@{
        prompt = $prompt
        response = $response
        source = $source
        language = $language
        path = $path
        weight = $weight
    }
    $writer.WriteLine(($obj | ConvertTo-Json -Compress -Depth 4))
    $stats[$source] = [int]$stats[$source] + 1
}

function Process-Files($files, $writer, [string]$source, $stats) {
    $done = 0
    foreach ($file in $files) {
        $done++
        if ($file.Length -gt $MaxSourceBytes) { continue }
        $ext = $file.Extension.ToLowerInvariant()
        $language = if ($ext -eq '.bplus') { 'bplus' } else { 'rust' }
        $text = ''
        try {
            $text = [System.IO.File]::ReadAllText($file.FullName)
        } catch {
            continue
        }
        if (-not $text) { continue }
        $rel = $file.FullName
        if ($rel.StartsWith($RepoRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
            $rel = $rel.Substring($RepoRoot.Length).TrimStart('\', '/')
        }
        $items = Get-ItemsFromText $text $rel $language
        foreach ($item in $items) {
            $prompt = "Language: $($item.Language)`nFile: $($item.Path)`nKind: $($item.Kind) $($item.Name)`nModule context:`n$($item.Header)`nWrite the complete $($item.Kind) $($item.Name) exactly as idiomatic $($item.Language) code."
            Write-Example $writer $prompt $item.Code $source $item.Language $item.Path 1 $stats
        }
        if (($done % 250) -eq 0) {
            Write-Output "progress source=$source files=$done/$($files.Count) examples=$($stats[$source])"
        }
    }
}

function Get-RepoFiles([string]$root) {
    $exclude = '\\(target|\.git|\.bpc|node_modules|\.toolchain|\.vscode|dist|build)\\|/'
    $all = New-Object System.Collections.Generic.List[System.IO.FileInfo]
    foreach ($pattern in @('*.rs', '*.bplus')) {
        $files = Get-ChildItem -LiteralPath $root -Recurse -File -Filter $pattern -ErrorAction SilentlyContinue
        foreach ($f in $files) {
            if ($f.FullName -match $exclude) { continue }
            $all.Add($f)
        }
    }
    return $all
}

function Get-StdFiles {
    $sysroot = ''
    try {
        $sysroot = (& rustc +stable-x86_64-pc-windows-gnu --print sysroot 2>$null).Trim()
    } catch {
        $sysroot = ''
    }
    if (-not $sysroot) {
        try { $sysroot = (& rustc --print sysroot 2>$null).Trim() } catch { $sysroot = '' }
    }
    if (-not $sysroot) { return @() }
    $lib = Join-Path $sysroot 'lib\rustlib\src\rust\library'
    $out = New-Object System.Collections.Generic.List[System.IO.FileInfo]
    foreach ($crate in @('core', 'alloc')) {
        $dir = Join-Path $lib "$crate\src"
        if (-not (Test-Path $dir)) { continue }
        $files = Get-ChildItem -LiteralPath $dir -Recurse -File -Filter *.rs -ErrorAction SilentlyContinue
        foreach ($f in $files) { $out.Add($f) }
    }
    return $out
}

function Export-BugfixPairs($writer, [string]$root, $stats, [int]$limit) {
    $log = & git -C $root log --no-merges --pretty=format:"%h|%s" -n 6000 2>$null
    if (-not $log) { return }
    $selected = New-Object System.Collections.Generic.List[object]
    foreach ($row in $log) {
        if ($selected.Count -ge $limit) { break }
        $parts = $row -split '\|', 2
        if ($parts.Length -lt 2) { continue }
        if ($parts[1] -notmatch '(?i)(fix|clippy|compile|build error|error\[|E0\d{3}|warning|repair|hotfix|borrow|type mismatch|lint)') { continue }
        $selected.Add([pscustomobject]@{ Hash = $parts[0]; Subject = $parts[1] })
    }
    foreach ($commit in $selected) {
        $diff = & git -C $root show --unified=2 --format= --no-ext-diff $commit.Hash 2>$null
        if (-not $diff) { continue }
        $removed = New-Object System.Collections.Generic.List[string]
        $added = New-Object System.Collections.Generic.List[string]
        $files = New-Object System.Collections.Generic.List[string]
        $lang = 'rust'
        foreach ($line in $diff) {
            if ($line -match '^\+\+\+ b/(.+)$') {
                $files.Add($Matches[1].Trim())
                if ($Matches[1].EndsWith('.bplus')) { $lang = 'bplus' }
                continue
            }
            if ($line -match '^--- a/(.+)$') { continue }
            if ($line.StartsWith('---') -or $line.StartsWith('+++') -or $line.StartsWith('@@') -or $line.StartsWith('diff ') -or $line.StartsWith('index ')) { continue }
            if ($line.StartsWith('-')) { $removed.Add($line.Substring(1)) }
            elseif ($line.StartsWith('+')) { $added.Add($line.Substring(1)) }
        }
        if ($removed.Count -eq 0 -or $added.Count -eq 0) { continue }
        $broken = ($removed -join "`n").Trim()
        $fixed = ($added -join "`n").Trim()
        if (-not $broken -or -not $fixed) { continue }
        if ($broken.Length -gt $MaxChunkChars) { $broken = $broken.Substring(0, $MaxChunkChars) }
        if ($fixed.Length -gt $MaxChunkChars) { $fixed = $fixed.Substring(0, $MaxChunkChars) }
        $fileList = ($files | Select-Object -Unique) -join ', '
        $prompt = "Fix the compiler or clippy error from a real repository commit.`nCommit: $($commit.Subject)`nFiles: $fileList`nBroken lines:`n$broken`nReturn the corrected code."
        Write-Example $writer $prompt $fixed 'bugfix' $lang $fileList 2 $stats
    }
}

$stats = @{ repo = 0; std = 0; bugfix = 0 }
$writer = New-Writer $OutFile
$started = Get-Date
try {
    if (-not $SkipRepo) {
        $repoFiles = Get-RepoFiles $RepoRoot
        Write-Output "repo files=$($repoFiles.Count)"
        Process-Files $repoFiles $writer 'repo' $stats
    }
    if (-not $SkipStd) {
        $stdFiles = Get-StdFiles
        Write-Output "std files=$($stdFiles.Count)"
        if ($stdFiles.Count -gt 0) {
            $rootStd = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $stdFiles[0].FullName))
            Process-Files $stdFiles $writer 'std' $stats
        }
    }
    if (-not $SkipBugfix) {
        Export-BugfixPairs $writer $RepoRoot $stats $MaxBugfixCommits
    }
} finally {
    $writer.Flush()
    $writer.Dispose()
}
$elapsed = [int]((Get-Date) - $started).TotalSeconds
$sizeBytes = (Get-Item $OutFile).Length
$total = $stats['repo'] + $stats['std'] + $stats['bugfix']
Write-Output "sft_corpus: path=$OutFile total=$total repo=$($stats['repo']) std=$($stats['std']) bugfix=$($stats['bugfix']) bytes=$sizeBytes elapsed_s=$elapsed"
