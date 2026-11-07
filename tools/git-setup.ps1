param(
    [string]$Branch = "prod/p0-build",
    [switch]$Initialize
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$localGit = Join-Path $root ".toolchain\git\cmd\git.exe"
$git = if (Test-Path -LiteralPath $localGit) { $localGit } else { (Get-Command git -ErrorAction SilentlyContinue).Source }
if (-not $git) {
    Write-Host "git not found. Install git or place MinGit in .toolchain\git."
    Write-Host "The API-based sync still works:  powershell -File tools\sync.ps1 -Task push"
    exit 1
}

$tokenPath = Join-Path $root ".gitlab\token"
if (-not (Test-Path -LiteralPath $tokenPath)) { throw "missing .gitlab/token" }
$token = (Get-Content -LiteralPath $tokenPath -Raw).Trim()

$fetchUrl = "https://gitlab.com/vibecodersru/B-Plus.git"
$pushUrlA = "https://oauth2:$token@gitlab.com/vibecodersru/B-Plus.git"
$pushUrlB = "https://oauth2:$token@gitlab.com/bylka2W/b-plus.git"

Push-Location $root
try {
    if ($Initialize -or -not (Test-Path -LiteralPath (Join-Path $root ".git"))) {
        & $git init
        & $git config user.name "bpc-sync"
        & $git config user.email "bpc-sync@localhost"
        & $git checkout -b $Branch
    }
    & $git remote remove origin 2>$null
    & $git remote add origin $fetchUrl
    & $git remote set-url --add --push origin $pushUrlA
    & $git remote set-url --add --push origin $pushUrlB
    & $git config user.name "bpc-sync"
    & $git config user.email "bpc-sync@localhost"
    Write-Host "git configured: every 'git push origin <branch>' goes to both projects"
    & $git remote -v
} finally {
    Pop-Location
}
