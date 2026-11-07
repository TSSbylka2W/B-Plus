param([string]$Path)
$b = [System.IO.File]::ReadAllBytes($Path)
function u16($o){[BitConverter]::ToUInt16($b,$o)}
function u32($o){[BitConverter]::ToUInt32($b,$o)}
function u64($o){[BitConverter]::ToUInt64($b,$o)}
"size=$($b.Length)"
"magic={0}{1}{2}{3}" -f [char]$b[1],[char]$b[2],[char]$b[3],''
"class=$($b[4]) data=$($b[5]) type=$(u16 16) machine=$(u16 18)"
"entry=0x{0:X}" -f (u64 24)
$phoff = u64 32
$phentsize = u16 54
$phnum = u16 56
"phoff=$phoff phentsize=$phentsize phnum=$phnum"
for ($i = 0; $i -lt $phnum; $i++) {
    $o = $phoff + $i * $phentsize
    $type = u32 $o
    $flags = u32 ($o + 4)
    $offset = u64 ($o + 8)
    $vaddr = u64 ($o + 16)
    $filesz = u64 ($o + 32)
    $memsz = u64 ($o + 40)
    $align = u64 ($o + 48)
    "ph{0}: type={1} flags=0x{2:X} off=0x{3:X} vaddr=0x{4:X} filesz=0x{5:X} memsz=0x{6:X} align=0x{7:X}" -f $i,$type,$flags,$offset,$vaddr,$filesz,$memsz,$align
}
$entry = u64 24
$ph1v = u64 (64 + 16)
$bytes = @()
for ($i = 0; $i -lt 24; $i++) { $bytes += ("{0:X2}" -f $b[$entry - $ph1v + 0x1000 + $i]) }
"entry bytes: " + ($bytes -join ' ')
