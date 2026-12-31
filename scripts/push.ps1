param(
    [string]$Message = '',
    [string[]]$Paths = @(),
    [switch]$DryRun,
    [switch]$ForceGitLab,
    [switch]$ForceGitHub,
    [switch]$SkipGitHub,
    [switch]$SkipGitLab
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root
$Paths = @($Paths | ForEach-Object { if ($_ -match ',') { $_ -split ',' } else { $_ } } | Where-Object { $_ })
$env:BPC_PUSH_SCRIPT = '1'
& git config core.hooksPath scripts/git-hooks
if ($LASTEXITCODE -ne 0) { Fail 'git config core.hooksPath failed' }

$GitHubName = 'TSSbylka2W'
$GitHubEmail = 'TSSbylka2W@users.noreply.github.com'
$GitLabName = 'bylka2W'
$GitLabEmail = '30765759-bylka2W@users.noreply.gitlab.com'
$GitHubRemote = 'github'
$GitLabRemote = 'origin'
$GitHubBranch = 'main'
$GitLabBranch = 'gitlab-main'

function Fail([string]$text) {
    Write-Error $text
    exit 1
}

function Git-Run([string[]]$arguments) {
    & git @arguments
    if ($LASTEXITCODE -ne 0) {
        Fail "git $($arguments -join ' ') failed with exit code $LASTEXITCODE"
    }
}

$branch = (& git branch --show-current).Trim()
if ($branch -ne $GitHubBranch) {
    Fail "push.ps1 must be run on branch $GitHubBranch (current: $branch)"
}

$githubUrl = (& git remote get-url $GitHubRemote 2>$null)
$gitlabUrl = (& git remote get-url $GitLabRemote 2>$null)
if (-not $SkipGitHub -and -not $githubUrl) { Fail "remote $GitHubRemote not found" }
if (-not $SkipGitLab -and -not $gitlabUrl) { Fail "remote $GitLabRemote not found" }

$gitlabExists = $false
& git show-ref --verify --quiet "refs/heads/$GitLabBranch"
if ($LASTEXITCODE -eq 0) { $gitlabExists = $true }
if (-not $gitlabExists) {
    if ($DryRun) {
        Write-Output "[dry-run] git branch $GitLabBranch $GitLabRemote/main"
    } else {
        Git-Run @('branch', $GitLabBranch, "$GitLabRemote/main")
    }
}

$status = @(& git status --porcelain)
if ($status.Count -gt 0) {
    if ($Paths.Count -gt 0) {
        if ($DryRun) {
            Write-Output "[dry-run] git add -- $($Paths -join ' ')"
        } else {
            Git-Run (@('add', '--') + $Paths)
        }
    } else {
        if ($DryRun) {
            Write-Output "[dry-run] git add -A ($($status.Count) changes)"
        } else {
            Git-Run @('add', '-A')
        }
    }
    $hasStaged = $true
    if (-not $DryRun) {
        & git diff --cached --quiet
        if ($LASTEXITCODE -eq 0) { $hasStaged = $false }
    }
    if ($hasStaged) {
        if (-not $Message) { $Message = 'Update project state' }
        if ($DryRun) {
            Write-Output "[dry-run] commit as $GitHubName <$GitHubEmail>: $Message"
        } else {
            Git-Run @('-c', "user.name=$GitHubName", '-c', "user.email=$GitHubEmail",
                'commit', '-m', $Message)
        }
    }
}

if (-not $SkipGitHub) {
    $githubPushArgs = @('push')
    if ($ForceGitHub) {
        if (-not $DryRun) {
            & git fetch $GitHubRemote $GitHubBranch
            if ($LASTEXITCODE -ne 0) { Fail "git fetch $GitHubRemote $GitHubBranch failed" }
        }
        $githubTip = (& git rev-parse "refs/remotes/$GitHubRemote/$GitHubBranch").Trim()
        $githubPushArgs += "--force-with-lease=refs/heads/${GitHubBranch}:${githubTip}"
    }
    $githubPushArgs += @($GitHubRemote, "refs/heads/${GitHubBranch}:refs/heads/${GitHubBranch}")
    if ($DryRun) {
        Write-Output "[dry-run] git $($githubPushArgs -join ' ') (author $GitHubName)"
    } else {
        & git @githubPushArgs
        if ($LASTEXITCODE -ne 0) {
            Write-Output "github: push rejected. If history was rewritten, retry with -ForceGitHub."
            exit 1
        }
        Write-Output "github: pushed $GitHubBranch as $GitHubName <$GitHubEmail>"
    }
}

if (-not $SkipGitLab) {
    $mainTree = (& git rev-parse "refs/heads/${GitHubBranch}^{tree}").Trim()
    $gitlabTree = (& git rev-parse "refs/heads/${GitLabBranch}^{tree}").Trim()
    if ($mainTree -ne $gitlabTree) {
        $mainMessage = (& git log -1 --format=%B "refs/heads/$GitHubBranch") -join "`n"
        if (-not $mainMessage.Trim()) { $mainMessage = 'Update project state' }
        if ($DryRun) {
            Write-Output "[dry-run] commit tree $mainTree on $GitLabBranch as $GitLabName <$GitLabEmail>: $($mainMessage.Trim())"
        } else {
            $parent = (& git rev-parse "refs/heads/$GitLabBranch").Trim()
            $msgFile = Join-Path ([System.IO.Path]::GetTempPath()) ("bpc_push_msg_" + [guid]::NewGuid().ToString('N') + ".txt")
            [System.IO.File]::WriteAllText($msgFile, $mainMessage.TrimEnd() + "`n", [System.Text.UTF8Encoding]::new($false))
            $env:GIT_AUTHOR_NAME = $GitLabName
            $env:GIT_AUTHOR_EMAIL = $GitLabEmail
            $env:GIT_COMMITTER_NAME = $GitLabName
            $env:GIT_COMMITTER_EMAIL = $GitLabEmail
            try {
                $newCommit = (& git commit-tree $mainTree -p $parent -F $msgFile).Trim()
                if ($LASTEXITCODE -ne 0 -or -not $newCommit) { Fail 'git commit-tree did not create GitLab commit' }
            } finally {
                Remove-Item -Force -ErrorAction SilentlyContinue $msgFile
            }
            Git-Run @('branch', '-f', $GitLabBranch, $newCommit)
        }
    }
    $pushArgs = @('push')
    if ($ForceGitLab) {
        if (-not $DryRun) {
            & git fetch $GitLabRemote $GitHubBranch
            if ($LASTEXITCODE -ne 0) { Fail "git fetch $GitLabRemote $GitHubBranch failed" }
        }
        $remoteTip = (& git rev-parse "refs/remotes/$GitLabRemote/$GitHubBranch").Trim()
        $pushArgs += "--force-with-lease=refs/heads/${GitHubBranch}:${remoteTip}"
    }
    $pushArgs += @($GitLabRemote, "refs/heads/${GitLabBranch}:refs/heads/${GitHubBranch}")
    if ($DryRun) {
        Write-Output "[dry-run] git $($pushArgs -join ' ') (author $GitLabName)"
    } else {
        & git @pushArgs
        if ($LASTEXITCODE -ne 0) {
            Write-Output "gitlab: push rejected. If $GitHubBranch is protected and history was rewritten, enable Settings -> Repository -> Protected branches -> $GitHubBranch -> Allowed to force push and retry with -ForceGitLab."
            exit 1
        }
        Write-Output "gitlab: pushed $GitLabBranch -> $GitHubBranch as $GitLabName <$GitLabEmail>"
    }
}
