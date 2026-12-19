param([Parameter(Mandatory = $true)][string]$Path)

$ErrorActionPreference = "Stop"
$b = [System.IO.File]::ReadAllBytes($Path)

function u16([int]$o) { return [BitConverter]::ToUInt16($b, $o) }
function u32([int]$o) { return [BitConverter]::ToUInt32($b, $o) }
function u64([int]$o) { return [BitConverter]::ToUInt64($b, $o) }
function s64([int]$o) { return [BitConverter]::ToInt64($b, $o) }

"magic={0}{1}{2}" -f [char]$b[1], [char]$b[2], [char]$b[3]
"class=$($b[4]) data=$($b[5]) type=$(u16 16) machine=$(u16 18)"

$shoff = [int](u64 40)
$shentsize = [int](u16 58)
$shnum = [int](u16 60)
$shstrndx = [int](u16 62)
"shoff=$shoff entsize=$shentsize shnum=$shnum shstr=$shstrndx"

$secs = @()
for ($i = 0; $i -lt $shnum; $i++) {
    $o = $shoff + $i * $shentsize
    $secs += [pscustomobject]@{
        i = $i
        nameOff = [int](u32 $o)
        type = [int](u32 ($o + 4))
        flags = u64 ($o + 8)
        off = [int](u64 ($o + 24))
        size = [int](u64 ($o + 32))
        link = [int](u32 ($o + 40))
        info = [int](u32 ($o + 44))
        align = u64 ($o + 48)
        ent = u64 ($o + 56)
    }
}

$strtabOff = $secs[$shstrndx].off

function nm([int]$off) {
    $start = $strtabOff + $off
    $end = $start
    while ($end -lt $b.Length -and $b[$end] -ne 0) { $end++ }
    return [System.Text.Encoding]::ASCII.GetString($b, $start, $end - $start)
}

$secs | ForEach-Object {
    "{0} {1,-16} type={2} flags=0x{3:X} off=0x{4:X} size={5} link={6} info={7} align={8}" -f `
        $_.i, (nm $_.nameOff), $_.type, $_.flags, $_.off, $_.size, $_.link, $_.info, $_.align
}

"--- symbols:"
foreach ($s in $secs) {
    if ($s.type -ne 2) { continue }
    $st = $secs[$s.link].off
    $count = [int]($s.size / 24)
    for ($i = 1; $i -lt $count; $i++) {
        $o = $s.off + $i * 24
        $nameOff2 = [int](u32 $o)
        $start = $st + $nameOff2
        $end = $start
        while ($end -lt $b.Length -and $b[$end] -ne 0) { $end++ }
        $name = [System.Text.Encoding]::ASCII.GetString($b, $start, $end - $start)
        "{0,3} {1,-24} info=0x{2:X2} shndx={3} value=0x{4:X}" -f `
            $i, $name, $b[$o + 4], (u16 ($o + 6)), (u64 ($o + 8))
    }
}

"--- relocs:"
foreach ($s in $secs) {
    if ($s.type -ne 4) { continue }
    $count = [int]($s.size / 24)
    "section target={0}" -f $s.info
    for ($i = 0; $i -lt $count; $i++) {
        $o = $s.off + $i * 24
        $info = u64 ($o + 8)
        $sym = [int]($info -shr 32)
        $typ = [int]($info -band 0xffffffff)
        $addend = s64 ($o + 16)
        "  off=0x{0:X} sym={1} type={2} addend={3}" -f (u64 $o), $sym, $typ, $addend
    }
}
