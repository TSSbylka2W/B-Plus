param([int]$SizeGb = 16)

$imdisk = Join-Path $env:SystemRoot 'System32\imdisk.exe'
if (-not (Test-Path -LiteralPath $imdisk)) {
    Write-Output 'imdisk.exe not installed'
    exit 1
}
if (Test-Path -LiteralPath 'R:\') {
    Write-Output 'R: already mounted'
    exit 0
}
$command = "& '$imdisk' -a -s ${SizeGb}G -m R: -p '/fs:ntfs /q /y /v:RAMDISK'"
Start-Process powershell -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', $command | Out-Null
foreach ($dir in 'R:\tmp', 'R:\bpc-target', 'R:\bpc-blockwise') {
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
}
setx CARGO_TARGET_DIR 'R:\bpc-target' | Out-Null
setx CARGO_INCREMENTAL '0' | Out-Null
setx TEMP 'R:\tmp' | Out-Null
setx TMP 'R:\tmp' | Out-Null
setx BPC_BLOCKWISE_DIR 'R:\bpc-blockwise' | Out-Null
Write-Output "R: RAM disk ${SizeGb}G ready"
