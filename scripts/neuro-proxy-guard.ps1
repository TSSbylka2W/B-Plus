$ErrorActionPreference = 'SilentlyContinue'
$root = 'C:\B-Plus'
$exe = Join-Path $root 'target\release\bpc.exe'
$brain = Join-Path $root '.bpc\neuro_7d_brain.bin'
$created = $false
$mutex = New-Object System.Threading.Mutex($true, 'Local\BpcNeuroProxyGuard', [ref]$created)
if (-not $created) {
    $mutex.Dispose()
    exit 0
}
$arguments = @(
    'neuro', 'proxy',
    '--listen-host', '127.0.0.1',
    '--listen-port', '8788',
    '--host', '127.0.0.1',
    '--port', '8787',
    '--root', $root,
    '--brain', $brain,
    '--idle-timeout', '3600'
)
while ($true) {
    $alive = $false
    $client = $null
    try {
        $client = New-Object System.Net.Sockets.TcpClient
        $async = $client.BeginConnect('127.0.0.1', 8788, $null, $null)
        if ($async.AsyncWaitHandle.WaitOne(250) -and $client.Connected) {
            $alive = $true
        }
    } catch {
        $alive = $false
    } finally {
        if ($client) {
            $client.Close()
        }
    }
    if (-not $alive -and (Test-Path -LiteralPath $exe)) {
        try {
            Start-Process -FilePath $exe -ArgumentList $arguments -WindowStyle Hidden
        } catch {
        }
    }
    Start-Sleep -Milliseconds 750
}
