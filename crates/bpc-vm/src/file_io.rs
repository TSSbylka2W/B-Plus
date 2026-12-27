use crate::error::VmError;
use crate::exec::Vm;
use bpc_hir::BuiltinFunction;
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub struct FileState {
    next: i64,
    files: BTreeMap<i64, File>,
}

impl FileState {
    pub fn new() -> Self {
        Self {
            next: 3,
            files: BTreeMap::new(),
        }
    }

    fn insert(&mut self, file: File) -> i64 {
        let id = self.next;
        self.next = self.next.saturating_add(1);
        self.files.insert(id, file);
        id
    }
}

pub fn builtin(vm: &mut Vm<'_>, kind: BuiltinFunction, args: &[u64]) -> Result<u64, VmError> {
    let value: u64 = match kind {
        BuiltinFunction::FileOpen => file_open(vm, args)?.cast_unsigned(),
        BuiltinFunction::FileRead => file_read(vm, args)?.cast_unsigned(),
        BuiltinFunction::FileWrite => file_write(vm, args)?.cast_unsigned(),
        BuiltinFunction::FileClose => file_close(vm, args)?.cast_unsigned(),
        BuiltinFunction::FileSize => file_size(vm, args)?.cast_unsigned(),
        BuiltinFunction::FileExists => file_exists(vm, args)?.cast_unsigned(),
        BuiltinFunction::FileRemove => file_remove(vm, args)?.cast_unsigned(),
        BuiltinFunction::FileList => file_list(vm, args)?,
        BuiltinFunction::FileMakeDir => file_make_dir(vm, args)?.cast_unsigned(),
        BuiltinFunction::ReadFile => read_file(vm, args)?,
        BuiltinFunction::WriteFile => write_text(vm, args, false)?.cast_unsigned(),
        BuiltinFunction::AppendFile => write_text(vm, args, true)?.cast_unsigned(),
        _ => return Err(VmError::new("non-file builtin reached file runtime")),
    };
    Ok(value)
}

fn arg(args: &[u64], index: usize) -> Result<u64, VmError> {
    args.get(index)
        .copied()
        .ok_or_else(|| VmError::new("missing file builtin argument"))
}

fn signed(args: &[u64], index: usize) -> Result<i64, VmError> {
    Ok(arg(args, index)?.cast_signed())
}

fn path(vm: &Vm<'_>, args: &[u64], index: usize) -> Result<PathBuf, VmError> {
    let bytes = vm.memory.c_string(arg(args, index)?)?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(Path::new(text.as_ref()).to_path_buf())
}

fn file_open(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let path = path(vm, args, 0)?;
    let mode = signed(args, 1)?;
    let opened = match mode {
        0 => OpenOptions::new().read(true).open(&path),
        1 => OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path),
        2 => OpenOptions::new().create(true).append(true).open(&path),
        _ => return Ok(-1),
    };
    Ok(match opened {
        Ok(file) => vm.files.insert(file),
        Err(_) => -1,
    })
}

fn file_read(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let fd = signed(args, 0)?;
    let address = arg(args, 1)?;
    let Some(length) = usize::try_from(signed(args, 2)?).ok() else {
        return Ok(-1);
    };
    let mut buffer = vec![0_u8; length];
    let read = match vm.files.files.get_mut(&fd) {
        Some(file) => file.read(&mut buffer),
        None => return Ok(-1),
    };
    let Ok(count) = read else {
        return Ok(-1);
    };
    vm.memory.write_bytes(address, &buffer[..count])?;
    Ok(i64::try_from(count).unwrap_or(-1))
}

fn file_write(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let fd = signed(args, 0)?;
    let address = arg(args, 1)?;
    let Some(length) = usize::try_from(signed(args, 2)?).ok() else {
        return Ok(-1);
    };
    let bytes = vm.memory.read_bytes(address, length)?;
    let written = match vm.files.files.get_mut(&fd) {
        Some(file) => file.write(&bytes),
        None => return Ok(-1),
    };
    Ok(written.map_or(-1, |count| i64::try_from(count).unwrap_or(-1)))
}

fn file_close(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let fd = signed(args, 0)?;
    Ok(if vm.files.files.remove(&fd).is_some() {
        0
    } else {
        -1
    })
}

fn file_size(vm: &Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let path = path(vm, args, 0)?;
    Ok(std::fs::metadata(&path).map_or(-1, |meta| i64::try_from(meta.len()).unwrap_or(-1)))
}

fn file_exists(vm: &Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let path = path(vm, args, 0)?;
    Ok(i64::from(path.exists()))
}

fn file_remove(vm: &Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let path = path(vm, args, 0)?;
    Ok(match std::fs::remove_file(&path) {
        Ok(()) => 0,
        Err(_) => -1,
    })
}

fn file_list(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let path = path(vm, args, 0)?;
    let Ok(entries) = std::fs::read_dir(&path) else {
        return empty_string(vm);
    };
    let mut names = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file() {
            names.push(
                entry
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
                    .into_bytes(),
            );
        }
    }
    names.sort_unstable();
    let separators = names.len().saturating_sub(1);
    let total = names
        .iter()
        .map(Vec::len)
        .sum::<usize>()
        .saturating_add(separators);
    let mut joined = Vec::with_capacity(total);
    for (index, name) in names.iter().enumerate() {
        if index > 0 {
            joined.push(b'\n');
        }
        joined.extend_from_slice(name);
    }
    alloc_string(vm, &joined)
}

fn file_make_dir(vm: &Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let path = path(vm, args, 0)?;
    if path.as_os_str().is_empty() {
        return Ok(-1);
    }
    Ok(match std::fs::create_dir_all(&path) {
        Ok(()) => 0,
        Err(_) => -1,
    })
}

fn empty_string(vm: &mut Vm<'_>) -> Result<u64, VmError> {
    alloc_string(vm, &[])
}

pub(crate) fn alloc_string(vm: &mut Vm<'_>, bytes: &[u8]) -> Result<u64, VmError> {
    let Some(capacity) = bytes.len().checked_add(1) else {
        return Err(VmError::new("string too large"));
    };
    let address = vm.memory.alloc_bytes(capacity);
    vm.memory.write_bytes(address, bytes)?;
    let Ok(end) = u64::try_from(bytes.len()) else {
        return Err(VmError::new("string too large"));
    };
    vm.memory.write_bytes(address.saturating_add(end), &[0])?;
    Ok(address)
}

fn read_file(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let path = path(vm, args, 0)?;
    let Ok(bytes) = std::fs::read(&path) else {
        return empty_string(vm);
    };
    alloc_string(vm, &bytes)
}

fn write_text(vm: &Vm<'_>, args: &[u64], append: bool) -> Result<i64, VmError> {
    let path = path(vm, args, 0)?;
    let text = vm.memory.c_string(arg(args, 1)?)?;
    let mut options = OpenOptions::new();
    options.write(true).create(true);
    if append {
        options.append(true);
    } else {
        options.truncate(true);
    }
    let Ok(mut file) = options.open(&path) else {
        return Ok(-1);
    };
    if file.write_all(&text).is_err() {
        return Ok(-1);
    }
    Ok(i64::try_from(text.len()).unwrap_or(-1))
}
