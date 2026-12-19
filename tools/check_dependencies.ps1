param(
    [Parameter(Mandatory = $true)]
    [string]$Path
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $Path)) {
    throw "file not found: $Path"
}

$bytes = [System.IO.File]::ReadAllBytes($Path)

function ReadU16([int]$Offset) {
    return [BitConverter]::ToUInt16($bytes, $Offset)
}

function ReadU32([int]$Offset) {
    return [BitConverter]::ToUInt32($bytes, $Offset)
}

function ReadU64([int]$Offset) {
    return [BitConverter]::ToUInt64($bytes, $Offset)
}

function ReadAscii([int]$Offset, [int]$Length) {
    return [System.Text.Encoding]::ASCII.GetString($bytes, $Offset, $Length)
}

function ReadCString([int]$Offset) {
    $end = $Offset
    while ($end -lt $bytes.Length -and $bytes[$end] -ne 0) { $end++ }
    return [System.Text.Encoding]::ASCII.GetString($bytes, $Offset, $end - $Offset)
}

$failures = New-Object System.Collections.ArrayList
function Fail([string]$Message) {
    [void]$failures.Add($Message)
}

$isPe = ($bytes.Length -gt 64 -and $bytes[0] -eq 0x4D -and $bytes[1] -eq 0x5A)
$isElf = ($bytes.Length -gt 64 -and $bytes[0] -eq 0x7F -and $bytes[1] -eq 0x45 -and $bytes[2] -eq 0x4C -and $bytes[3] -eq 0x46)

if ($isPe) {
    $peOffset = [int](ReadU32 0x3C)
    if ($peOffset + 24 -gt $bytes.Length) { throw "truncated PE" }
    if (-not ($bytes[$peOffset] -eq 0x50 -and $bytes[$peOffset + 1] -eq 0x45)) { throw "bad PE signature" }

    $machine = ReadU16 ($peOffset + 4)
    $sectionCount = ReadU16 ($peOffset + 6)
    $optionalSize = ReadU16 ($peOffset + 20)
    $characteristics = ReadU16 ($peOffset + 22)
    $optional = $peOffset + 24
    $magic = ReadU16 $optional

    $is64 = ($magic -eq 0x20B)
    if (-not $is64) { Fail "not PE32+ (magic 0x$('{0:X}' -f $magic))" }

    $dataDirOffset = if ($is64) { $optional + 112 } else { $optional + 96 }
    $rvaCount = [int](ReadU32 ($dataDirOffset - 4))
    $imageBase = if ($is64) { ReadU64 ($optional + 24) } else { ReadU32 ($optional + 28) }
    $dllCharacteristics = ReadU16 ($optional + 70)

    $sections = @()
    $sectionTable = $optional + $optionalSize
    for ($i = 0; $i -lt $sectionCount; $i++) {
        $o = $sectionTable + $i * 40
        $name = (ReadAscii $o 8).Trim([char]0)
        $sections += [pscustomobject]@{
            Name = $name
            VirtualAddress = ReadU32 ($o + 12)
            VirtualSize = ReadU32 ($o + 8)
            RawSize = ReadU32 ($o + 16)
            RawOffset = ReadU32 ($o + 20)
        }
    }

    function RvaToOffset([int]$Rva) {
        foreach ($section in $sections) {
            $start = $section.VirtualAddress
            $size = [Math]::Max($section.VirtualSize, $section.RawSize)
            if ($Rva -ge $start -and $Rva -lt ($start + $size)) {
                return [int]($section.RawOffset + ($Rva - $start))
            }
        }
        return -1
    }

    Write-Host "format      PE32+"
    Write-Host ("machine     0x{0:X4}" -f $machine)
    Write-Host ("image base  0x{0:X}" -f $imageBase)
    Write-Host ("sections    {0}" -f (($sections | ForEach-Object { $_.Name }) -join ", "))

    if ($machine -ne 0x8664) { Fail "machine is not x86_64 (0x$('{0:X4}' -f $machine))" }
    if ($imageBase -ne 0x140000000) { Fail "image base is not 0x140000000" }
    if (($characteristics -band 0x2000) -ne 0) { Fail "PE is a DLL, expected EXE" }
    if (($dllCharacteristics -band 0x0040) -ne 0) { Fail "DYNAMIC_BASE is set, ASLR should be off" }

    $importRva = 0
    $importSize = 0
    if ($rvaCount -ge 2) {
        $importRva = ReadU32 ($dataDirOffset + 8)
        $importSize = ReadU32 ($dataDirOffset + 12)
    }

    $imports = @()
    if ($importRva -ne 0) {
        $descriptor = RvaToOffset $importRva
        if ($descriptor -lt 0) { Fail "import directory RVA does not map to a section" }
        else {
            $index = 0
            while ($true) {
                $o = $descriptor + $index * 20
                if ($o + 20 -gt $bytes.Length) { Fail "truncated import descriptor"; break }
                $nameRva = ReadU32 ($o + 12)
                $firstThunk = ReadU32 ($o + 16)
                if ($nameRva -eq 0 -and $firstThunk -eq 0) { break }
                $nameOffset = RvaToOffset $nameRva
                if ($nameOffset -lt 0) { Fail "import name RVA does not map"; break }
                $imports += (ReadCString $nameOffset).ToLowerInvariant()
                $index++
                if ($index -gt 64) { Fail "too many import descriptors"; break }
            }
        }
    }

    if ($imports.Count -eq 0) {
        Write-Host "imports     none"
        Fail "no imports: the runtime must import kernel32"
    } else {
        Write-Host ("imports     {0}" -f (($imports | Sort-Object -Unique) -join ", "))
    }

    foreach ($name in $imports) {
        if ($name -ne "kernel32.dll") {
            Fail "unexpected import '$name' (only kernel32.dll is allowed)"
        }
    }

    $reloc = $sections | Where-Object { $_.Name -eq ".reloc" }
    if ($reloc) { Write-Host "reloc       present" } else { Write-Host "reloc       none" }
}
elseif ($isElf) {
    if ($bytes[4] -ne 2) { throw "not ELF64" }
    if ($bytes[5] -ne 1) { throw "not little-endian ELF" }

    $type = ReadU16 16
    $machine = ReadU16 18
    $entry = ReadU64 24
    $phoff = [int](ReadU64 32)
    $phentsize = ReadU16 54
    $phnum = ReadU16 56

    Write-Host "format      ELF64"
    Write-Host ("type        {0}" -f $type)
    Write-Host ("machine     0x{0:X4}" -f $machine)
    Write-Host ("entry       0x{0:X}" -f $entry)

    if ($type -ne 2) { Fail "not ET_EXEC (type $type)" }
    if ($machine -ne 62) { Fail "not x86_64 (machine $machine)" }

    $hasInterp = $false
    $hasDynamic = $false
    $entryInsideLoad = $false
    $segments = @()

    for ($i = 0; $i -lt $phnum; $i++) {
        $o = $phoff + $i * $phentsize
        if ($o + 56 -gt $bytes.Length) { Fail "truncated program header"; break }
        $pType = ReadU32 $o
        $pFlags = ReadU32 ($o + 4)
        $pOffset = ReadU64 ($o + 8)
        $pVaddr = ReadU64 ($o + 16)
        $pFilesz = ReadU64 ($o + 32)
        $pMemsz = ReadU64 ($o + 40)
        $pAlign = ReadU64 ($o + 48)

        $segments += [pscustomobject]@{
            Type = $pType
            Flags = $pFlags
            Offset = $pOffset
            Vaddr = $pVaddr
            FileSize = $pFilesz
            MemSize = $pMemsz
            Align = $pAlign
        }

        if ($pType -eq 3) { $hasInterp = $true }
        if ($pType -eq 2) { $hasDynamic = $true }
        if ($pType -eq 1) {
            if ($entry -ge $pVaddr -and $entry -lt ($pVaddr + $pMemsz)) { $entryInsideLoad = $true }
            if ($pAlign -ne 0x1000) { Fail "PT_LOAD alignment is not 0x1000" }
            if (($pOffset % 0x1000) -ne ($pVaddr % 0x1000)) {
                Fail "PT_LOAD offset and vaddr are not congruent modulo page size"
            }
        }
    }

    Write-Host ("segments    {0}" -f $segments.Count)
    foreach ($segment in $segments) {
        Write-Host ("  type={0} flags=0x{1:X} vaddr=0x{2:X} filesz=0x{3:X} memsz=0x{4:X}" -f `
            $segment.Type, $segment.Flags, $segment.Vaddr, $segment.FileSize, $segment.MemSize)
    }

    if ($hasInterp) { Fail "PT_INTERP present: image is dynamically loaded" }
    if ($hasDynamic) { Fail "PT_DYNAMIC present: image has dynamic dependencies" }
    if (-not $entryInsideLoad) { Fail "entry point is outside PT_LOAD segments" }
}
else {
    throw "unknown file format: neither PE nor ELF"
}

Write-Host ""
if ($failures.Count -gt 0) {
    foreach ($failure in $failures) {
        Write-Host ("FAIL  {0}" -f $failure) -ForegroundColor Red
    }
    exit 1
}

Write-Host "OK: self-contained image" -ForegroundColor Green
exit 0
