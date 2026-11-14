param(
    [string]$Version = "",
    [string]$Ref = "main",
    [switch]$SkipTag,
    [switch]$DryRun
)

# Publishes a B+ release: uploads dist archives to the GitLab generic package
# registry, creates the annotated tag and the GitLab Release with asset links.
# Requires GITLAB_TOKEN (or .gitlab/token) with api + write_repository scope.

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$projectId = "88630394"
$api = "https://gitlab.com/api/v4/projects/$projectId"

$token = $env:GITLAB_TOKEN
if (-not $token) {
    $tokenFile = Join-Path $root ".gitlab/token"
    if (Test-Path -LiteralPath $tokenFile) {
        $token = (Get-Content -LiteralPath $tokenFile -Raw).Trim()
    }
}
if (-not $token) { throw "GitLab token not found: set GITLAB_TOKEN or create .gitlab/token" }
$headers = @{ "PRIVATE-TOKEN" = $token }

if (-not $Version) {
    $versionSource = Get-Content -LiteralPath (Join-Path $root "zig/src/compiler/version.zig") -Raw
    if ($versionSource -match 'string\s*=\s*"([^"]+)"') { $Version = $Matches[1] }
}
if (-not $Version) { throw "cannot determine version" }

$tag = "v$Version"
$packageName = "bpc"

function Get-ChangelogSection([string]$version) {
    $path = Join-Path $root "CHANGELOG.md"
    if (-not (Test-Path -LiteralPath $path)) { return "" }
    $lines = Get-Content -LiteralPath $path
    $start = -1
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match "^## \[$([regex]::Escape($version))\]") { $start = $i; break }
    }
    if ($start -lt 0) { return "" }
    $body = New-Object System.Collections.Generic.List[string]
    for ($i = $start + 1; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match '^## \[') { break }
        $body.Add($lines[$i])
    }
    return ($body -join "`n").Trim()
}

function Invoke-Api([string]$method, [string]$uri, $body) {
    $params = @{ Method = $method; Uri = $uri; Headers = $headers }
    if ($null -ne $body) {
        $params.ContentType = "application/json"
        $params.Body = (ConvertTo-Json $body -Depth 6)
    }
    return Invoke-RestMethod @params
}

$archives = Get-ChildItem -LiteralPath (Join-Path $root "dist") -Filter "bpc-$Version-*-x64.zip" -ErrorAction SilentlyContinue
if (-not $archives) {
    throw "no release archives in dist/: run  powershell -ExecutionPolicy Bypass -File build.ps1 package"
}

Write-Host "Version : $Version"
Write-Host "Tag     : $tag"
Write-Host "Ref     : $Ref"
Write-Host "Archives: $($archives.Count)"
$archives | ForEach-Object { Write-Host "  $($_.Name)  ($([math]::Round($_.Length/1MB,2)) MB)" }

if ($DryRun) {
    Write-Host "DRY RUN: nothing uploaded"
    exit 0
}

$links = @()
foreach ($archive in $archives) {
    $platform = if ($archive.Name -match '-windows-') { "windows" } else { "linux" }
    $uri = "$api/packages/generic/$packageName/$Version/$($archive.Name)"
    Write-Host "uploading $($archive.Name)"
    Invoke-RestMethod -Method Put -Uri $uri -Headers $headers -InFile $archive.FullName | Out-Null
    $links += @{
        name      = "bpc $Version ($platform x64)"
        url       = "https://gitlab.com/api/v4/projects/$projectId/packages/generic/$packageName/$Version/$($archive.Name)"
        link_type = "package"
    }
}

if (-not $SkipTag) {
    $existing = $null
    try { $existing = Invoke-Api "GET" "$api/repository/tags/$tag" $null } catch { $existing = $null }
    if ($existing) {
        Write-Host "tag $tag already exists"
    } else {
        Write-Host "creating tag $tag at $Ref"
        Invoke-Api "POST" "$api/repository/tags" @{ tag_name = $tag; ref = $Ref; message = "B+ $Version" } | Out-Null
    }
}

$description = Get-ChangelogSection $Version
if (-not $description) { $description = "B+ compiler $Version." }
$releaseBody = @{
    name        = "B+ $Version"
    tag_name    = $tag
    ref         = $Ref
    description = "## B+ $Version`n`n$description"
    assets      = @{ links = $links }
}

$existingRelease = $null
try { $existingRelease = Invoke-Api "GET" "$api/releases/$tag" $null } catch { $existingRelease = $null }

if ($existingRelease) {
    Write-Host "updating release $tag"
    Invoke-Api "PUT" "$api/releases/$tag" $releaseBody | Out-Null
} else {
    Write-Host "creating release $tag"
    Invoke-Api "POST" "$api/releases" $releaseBody | Out-Null
}

Write-Host "Release: https://gitlab.com/vibecodersru/B-Plus/-/releases/$tag"
