param([switch]$SkipCli)

function Register-NeuroProxyAutostart {
    param([string]$Root)
    $guard = Join-Path $Root 'scripts\neuro-proxy-guard.ps1'
    if (-not (Test-Path -LiteralPath $guard)) { return }
    $command = 'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "' + $guard + '"'
    $runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
    if (Test-Path $runKey) {
        New-ItemProperty -Path $runKey -Name 'BpcNeuroProxy' -Value $command -PropertyType String -Force | Out-Null
    }
    $startup = [Environment]::GetFolderPath('Startup')
    if (Test-Path -LiteralPath $startup) {
        $vbsPath = Join-Path $startup 'bpc-neuro-proxy.vbs'
        $vbs = @(
            'Set shell = CreateObject("WScript.Shell")',
            ('shell.Run "' + $command.Replace('"', '""') + '", 0, False')
        ) -join "`r`n"
        Set-Content -LiteralPath $vbsPath -Value $vbs -Encoding ASCII
    }
    Write-Output "autostart registered: neuro proxy guard 127.0.0.1:8788 -> 127.0.0.1:8787 idle_timeout=0"
}

$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root
$stamp = Get-Date -Format 'HHmmss'
$release = Join-Path $root 'target\release'
$packages = @('bpc-mcp-host', 'bpc-mem-mcp')
$exes = @('bpc-mcp-host.exe', 'bpc-mem-mcp.exe')
if (-not $SkipCli) {
    $packages += 'bpc-cli'
    $exes += 'bpc.exe'
}
$started = Get-Date
$moved = @()
foreach ($name in $exes) {
    $path = Join-Path $release $name
    if (Test-Path -LiteralPath $path) {
        $backup = "$name.old-$stamp"
        try {
            Rename-Item -LiteralPath $path -NewName $backup -Force -ErrorAction Stop
            $moved += [pscustomobject]@{ Path = $path; Backup = (Join-Path $release $backup) }
        } catch {
            Write-Warning "cannot rename $name : $_"
        }
    }
}
$env:CARGO_INCREMENTAL = '0'
$buildArgs = @('+stable-x86_64-pc-windows-gnu', 'build', '--release')
foreach ($package in $packages) {
    $buildArgs += @('-p', $package)
}
& cargo @buildArgs
if ($LASTEXITCODE -ne 0) {
    foreach ($item in $moved) {
        if ((Test-Path -LiteralPath $item.Backup) -and -not (Test-Path -LiteralPath $item.Path)) {
            Rename-Item -LiteralPath $item.Backup -NewName (Split-Path -Leaf $item.Path) -Force
        }
    }
    exit $LASTEXITCODE
}
Get-CimInstance Win32_Process -ErrorAction SilentlyContinue |
    Where-Object {
        $_.CreationDate -lt $started -and (
            $_.Name -eq 'bpc-mem-mcp.exe' -or
            ($_.Name -eq 'bpc.exe' -and $_.CommandLine -match '\smcp(\s|$)')
        )
    } |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 800
foreach ($name in $exes) {
    Get-ChildItem -LiteralPath $release -Filter "$name.old-*" -ErrorAction SilentlyContinue |
        Remove-Item -Force -ErrorAction SilentlyContinue
}
Get-ChildItem -LiteralPath $release -Filter 'bpc*.exe' |
    Where-Object { $_.Name -in @('bpc.exe', 'bpc-mem-mcp.exe', 'bpc-mcp-host.exe') } |
    Select-Object Name, Length, LastWriteTime |
    Format-Table -AutoSize
Register-NeuroProxyAutostart -Root $root
