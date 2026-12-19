param(
    [ValidateSet("push", "status", "clone", "verify")]
    [string]$Task = "push",
    [string]$Branch = "prod/p0-build",
    [string]$Message = "sync: update from local workspace",
    [string]$Destination = "b-plus-clone",
    [ValidateSet("A", "B")]
    [string]$Project = "A",
    [switch]$DryRun,
    [switch]$KeepMissing
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$tokenPath = Join-Path $root ".gitlab\token"

function Get-Token {
    if ($env:GITLAB_TOKEN) { return $env:GITLAB_TOKEN.Trim() }
    if (Test-Path -LiteralPath $tokenPath) { return (Get-Content -LiteralPath $tokenPath -Raw).Trim() }
    throw "GitLab token missing. Set GITLAB_TOKEN or create .gitlab/token."
}

$script:Token = Get-Token
$script:Headers = @{ "PRIVATE-TOKEN" = $script:Token }

$projects = @(
    [pscustomobject]@{ Key = "A"; Id = 88630394; Path = "vibecodersru/B-Plus"; Url = "https://gitlab.com/vibecodersru/B-Plus.git"; DefaultBranch = "main" },
    [pscustomobject]@{ Key = "B"; Id = 84733338; Path = "bylka2W/b-plus"; Url = "https://gitlab.com/bylka2W/b-plus.git"; DefaultBranch = "main" }
)

function Get-Status($errorRecord) {
    try { return [int]$errorRecord.Exception.Response.StatusCode } catch { return 0 }
}

function Invoke-Api {
    param(
        [string]$Method,
        [string]$Path,
        $Body
    )
    $params = @{
        Method = $Method
        Uri = "https://gitlab.com/api/v4$Path"
        Headers = $script:Headers
        TimeoutSec = 300
        ErrorAction = "Stop"
    }
    if ($null -ne $Body) {
        $params.ContentType = "application/json; charset=utf-8"
        $params.Body = [Text.Encoding]::UTF8.GetBytes(($Body | ConvertTo-Json -Depth 8 -Compress))
    }
    return Invoke-RestMethod @params
}

function Invoke-ApiRetry {
    param(
        [string]$Method,
        [string]$Path,
        $Body,
        [int]$Attempts = 5
    )
    for ($attempt = 1; $attempt -le $Attempts; $attempt++) {
        try {
            return Invoke-Api -Method $Method -Path $Path -Body $Body
        } catch {
            $status = Get-Status $_
            if ($status -eq 400 -or $status -eq 401 -or $status -eq 403 -or $status -eq 404) { throw }
            if ($attempt -eq $Attempts) { throw }
            Start-Sleep -Seconds (2 * $attempt)
        }
    }
}

function Get-RemoteTree {
    param([int]$ProjectId, [string]$Ref)
    $map = @{}
    $page = 1
    while ($true) {
        $encodedRef = [uri]::EscapeDataString($Ref)
        $items = Invoke-ApiRetry -Method GET -Path "/projects/$ProjectId/repository/tree?ref=$encodedRef&recursive=true&per_page=100&page=$page"
        if ($null -eq $items -or @($items).Count -eq 0) { break }
        foreach ($item in @($items)) {
            if ($item.type -eq "blob") { $map[$item.path] = $item.id }
        }
        if (@($items).Count -lt 100) { break }
        $page++
    }
    return $map
}

function Get-LocalFiles {
    param([string]$Root)
    $exclude = @(
        '^\.git/',
        '^\.toolchain/',
        '^\.gitlab/token$',
        '^(.*/)?zig-out/',
        '^(.*/)?\.zig-cache/',
        '^(.*/)?zig-cache/',
        '^dist/',
        '^(.*/)?node_modules/',
        '\.(exe|dll|lib|obj|pdb|exp|ilk|bin)$',
        '\.log$',
        '^\.bpc_',
        '^(.*/)?\.bpc_',
        '^\.out\.txt$',
        '^\.hello\.obj$',
        '^examples/hello$'
    )
    $files = @{}
    Get-ChildItem -LiteralPath $Root -Recurse -File -Force | ForEach-Object {
        $relative = $_.FullName.Substring($Root.Length + 1).Replace('\', '/')
        foreach ($pattern in $exclude) {
            if ($relative -match $pattern) { return }
        }
        if ($_.Length -gt 90MB) { return }
        $files[$relative] = $_.FullName
    }
    return $files
}

function Get-BlobSha {
    param([byte[]]$Bytes)
    $header = [Text.Encoding]::ASCII.GetBytes("blob $($Bytes.Length)`0")
    $payload = New-Object byte[] ($header.Length + $Bytes.Length)
    [Array]::Copy($header, 0, $payload, 0, $header.Length)
    [Array]::Copy($Bytes, 0, $payload, $header.Length, $Bytes.Length)
    $sha1 = [Security.Cryptography.SHA1]::Create()
    $hash = $sha1.ComputeHash($payload)
    return (-join ($hash | ForEach-Object { $_.ToString("x2") }))
}

function Build-Actions {
    param([hashtable]$Files, [hashtable]$Remote, [bool]$KeepMissingFiles)
    $actions = New-Object System.Collections.ArrayList
    foreach ($path in ($Files.Keys | Sort-Object)) {
        $bytes = [IO.File]::ReadAllBytes($Files[$path])
        $sha = Get-BlobSha -Bytes $bytes
        $exists = $Remote.ContainsKey($path)
        if ($exists -and $Remote[$path] -eq $sha) { continue }
        $action = if ($exists) { "update" } else { "create" }
        [void]$actions.Add(@{
            action = $action
            file_path = $path
            content = [Convert]::ToBase64String($bytes)
            encoding = "base64"
        })
    }
    if (-not $KeepMissingFiles) {
        foreach ($path in ($Remote.Keys | Sort-Object)) {
            if (-not $Files.ContainsKey($path)) {
                [void]$actions.Add(@{ action = "delete"; file_path = $path })
            }
        }
    }
    return $actions.ToArray()
}

function Push-Actions {
    param([int]$ProjectId, [string]$ProjectPath, [string]$Ref, [array]$Actions, [string]$CommitMessage)
    $chunkSize = 10
    $total = [math]::Ceiling($Actions.Count / $chunkSize)
    for ($index = 0; $index -lt $total; $index++) {
        $start = $index * $chunkSize
        $end = [math]::Min($start + $chunkSize - 1, $Actions.Count - 1)
        $chunk = @($Actions[$start..$end])
        $suffix = if ($total -gt 1) { " ($($index + 1)/$total)" } else { "" }
        if ($DryRun) {
            Write-Host "  [dry] $($chunk.Count) action(s) -> $ProjectPath"
            continue
        }
        $body = @{
            branch = $Ref
            commit_message = "$CommitMessage$suffix"
            actions = $chunk
        }
        $commit = Invoke-ApiRetry -Method POST -Path "/projects/$ProjectId/repository/commits" -Body $body
        Write-Host "  commit $($commit.short_id) with $($chunk.Count) action(s) -> $ProjectPath"
    }
}

function Ensure-Branch {
    param([int]$ProjectId, [string]$Ref, [string]$DefaultBranch)
    try {
        return Invoke-ApiRetry -Method GET -Path "/projects/$ProjectId/repository/branches/$([uri]::EscapeDataString($Ref))"
    } catch {
        if ((Get-Status $_) -ne 404) { throw }
    }
    $created = Invoke-ApiRetry -Method POST -Path "/projects/$ProjectId/repository/branches" -Body @{ branch = $Ref; ref = $DefaultBranch }
    Write-Host "  created branch $Ref from $DefaultBranch"
    return $created
}

function Get-TreeSignature {
    param([hashtable]$Tree)
    $lines = $Tree.Keys | Sort-Object | ForEach-Object { "$_ $($Tree[$_])" }
    $text = ($lines -join "`n")
    $sha = [Security.Cryptography.SHA256]::Create()
    $hash = $sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($text))
    return (-join ($hash | ForEach-Object { $_.ToString("x2") }))
}

function Show-Status {
    foreach ($project in $projects) {
        try {
            $info = Invoke-ApiRetry -Method GET -Path "/projects/$($project.Id)/repository/branches/$([uri]::EscapeDataString($Branch))"
            $tree = Get-RemoteTree -ProjectId $project.Id -Ref $Branch
            $signature = Get-TreeSignature -Tree $tree
            Write-Host "$($project.Path)  branch=$Branch  head=$($info.commit.short_id)  files=$($tree.Count)  tree=$($signature.Substring(0, 12))"
        } catch {
            Write-Host "$($project.Path)  branch=$Branch  missing"
        }
    }
}

function Invoke-Push {
    $files = Get-LocalFiles -Root $root
    Write-Host "local files: $($files.Count)"
    $signatures = @()
    foreach ($project in $projects) {
        Write-Host "== $($project.Path) =="
        [void](Ensure-Branch -ProjectId $project.Id -Ref $Branch -DefaultBranch $project.DefaultBranch)
        $remote = Get-RemoteTree -ProjectId $project.Id -Ref $Branch
        $actions = @(Build-Actions -Files $files -Remote $remote -KeepMissingFiles:$KeepMissing)
        Write-Host "  remote files: $($remote.Count); changes: $($actions.Count)"
        if ($actions.Count -gt 0) {
            Push-Actions -ProjectId $project.Id -ProjectPath $project.Path -Ref $Branch -Actions $actions -CommitMessage $Message
        }
        if (-not $DryRun) {
            $after = Get-RemoteTree -ProjectId $project.Id -Ref $Branch
            $signatures += [pscustomobject]@{ Project = $project.Path; Signature = (Get-TreeSignature -Tree $after); Files = $after.Count }
        }
    }
    if (-not $DryRun) {
        foreach ($entry in $signatures) {
            Write-Host "$($entry.Project): $($entry.Files) files, tree=$($entry.Signature.Substring(0, 12))"
        }
        if ($signatures.Count -eq 2 -and $signatures[0].Signature -eq $signatures[1].Signature) {
            Write-Host "SYNC OK: both projects have identical trees"
        } else {
            Write-Host "SYNC MISMATCH: project trees differ" -ForegroundColor Red
            exit 1
        }
    }
}

function Invoke-Clone {
    $selected = $projects | Where-Object { $_.Key -eq $Project } | Select-Object -First 1
    $destinationPath = [IO.Path]::GetFullPath((Join-Path (Get-Location) $Destination))
    if (Test-Path -LiteralPath $destinationPath) { throw "destination already exists: $destinationPath" }

    $ref = $Branch
    try {
        [void](Invoke-ApiRetry -Method GET -Path "/projects/$($selected.Id)/repository/branches/$([uri]::EscapeDataString($ref))")
    } catch {
        if ((Get-Status $_) -ne 404) { throw }
        $ref = $selected.DefaultBranch
    }

    $tempDir = Join-Path ([IO.Path]::GetTempPath()) ("bpc-clone-" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Path $tempDir -Force | Out-Null
    try {
        $archive = Join-Path $tempDir "repo.zip"
        $url = "https://gitlab.com/api/v4/projects/$($selected.Id)/repository/archive.zip?sha=$([uri]::EscapeDataString($ref))"
        Invoke-WebRequest -Uri $url -Headers $script:Headers -OutFile $archive -TimeoutSec 300 -UseBasicParsing
        $extract = Join-Path $tempDir "extract"
        Expand-Archive -LiteralPath $archive -DestinationPath $extract -Force
        $inner = Get-ChildItem -LiteralPath $extract -Directory | Select-Object -First 1
        Move-Item -LiteralPath $inner.FullName -Destination $destinationPath
        Write-Host "cloned $($selected.Path) ($ref) -> $destinationPath"
    } finally {
        Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

switch ($Task) {
    "push" { Invoke-Push }
    "status" { Show-Status }
    "verify" { Show-Status }
    "clone" { Invoke-Clone }
    default { throw "unknown task: $Task" }
}
