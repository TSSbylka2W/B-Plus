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

function Test-PortOpen {
    param([int]$Port)
    $client = $null
    try {
        $client = New-Object System.Net.Sockets.TcpClient
        $async = $client.BeginConnect('127.0.0.1', $Port, $null, $null)
        if ($async.AsyncWaitHandle.WaitOne(250) -and $client.Connected) {
            return $true
        }
        return $false
    } catch {
        return $false
    } finally {
        if ($client) {
            $client.Close()
        }
    }
}

$serveArguments = @(
    'neuro', 'serve',
    '--host', '127.0.0.1',
    '--port', '8787',
    '--root', $root,
    '--brain', $brain,
    '--idle-timeout', '0'
)
$proxyArguments = @(
    'neuro', 'proxy',
    '--listen-host', '127.0.0.1',
    '--listen-port', '8788',
    '--host', '127.0.0.1',
    '--port', '8787',
    '--root', $root,
    '--brain', $brain,
    '--idle-timeout', '0'
)
while ($true) {
    if (-not (Test-Path -LiteralPath $exe)) {
        Start-Sleep -Milliseconds 750
        continue
    }
    if (-not (Test-PortOpen 8787)) {
        try {
            Start-Process -FilePath $exe -ArgumentList $serveArguments -WindowStyle Hidden
        } catch {
        }
    }
    if (-not (Test-PortOpen 8788)) {
        try {
            Start-Process -FilePath $exe -ArgumentList $proxyArguments -WindowStyle Hidden
        } catch {
        }
    }
    Start-Sleep -Milliseconds 750
}
