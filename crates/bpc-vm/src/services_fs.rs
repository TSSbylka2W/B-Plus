use crate::error::VmError;
use crate::exec::Vm;
use crate::file_io::alloc_string;
use bpc_hir::BuiltinFunction;

pub fn builtin(vm: &mut Vm<'_>, kind: BuiltinFunction, args: &[u64]) -> Result<u64, VmError> {
    let value = match kind {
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
        _ => return Err(VmError::new("non-file builtin reached memory filesystem")),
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

fn path(vm: &Vm<'_>, args: &[u64], index: usize) -> Result<String, VmError> {
    let bytes = vm.memory.c_string(arg(args, index)?)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Ok(normalize(&text))
}

fn normalize(path: &str) -> String {
    let replaced = path.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for part in replaced.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn file_open(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let path = path(vm, args, 0)?;
    let mode = signed(args, 1)?;
    if !matches!(mode, 0..=2) {
        return Ok(-1);
    }
    if path.is_empty() {
        return Ok(-1);
    }
    if mode == 0 && !vm.services.files.contains_key(&path) {
        return Ok(-1);
    }
    if mode == 1 {
        vm.services.files.insert(path.clone(), Vec::new());
    } else if mode == 2 && !vm.services.files.contains_key(&path) {
        vm.services.files.insert(path.clone(), Vec::new());
    }
    let position = if mode == 2 {
        vm.services.files.get(&path).map_or(0, Vec::len)
    } else {
        0
    };
    let handle = vm.services.next_handle;
    vm.services.next_handle = handle.saturating_add(1);
    vm.services.open_files.insert(
        handle,
        crate::services::OpenFile {
            path,
            position,
            writable: mode != 0,
            append: mode == 2,
        },
    );
    Ok(handle)
}

fn file_read(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let handle = signed(args, 0)?;
    let address = arg(args, 1)?;
    let Some(length) = usize::try_from(signed(args, 2)?).ok() else {
        return Ok(-1);
    };
    let Some(open) = vm.services.open_files.get_mut(&handle) else {
        return Ok(-1);
    };
    let Some(content) = vm.services.files.get(&open.path) else {
        return Ok(-1);
    };
    let start = open.position.min(content.len());
    let end = start.saturating_add(length).min(content.len());
    let bytes = content[start..end].to_vec();
    open.position = end;
    vm.memory.write_bytes(address, &bytes)?;
    Ok(i64::try_from(bytes.len()).unwrap_or(-1))
}

fn file_write(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let handle = signed(args, 0)?;
    let address = arg(args, 1)?;
    let Some(length) = usize::try_from(signed(args, 2)?).ok() else {
        return Ok(-1);
    };
    let bytes = vm.memory.read_bytes(address, length)?;
    let Some(open) = vm.services.open_files.get_mut(&handle) else {
        return Ok(-1);
    };
    if !open.writable {
        return Ok(-1);
    }
    let path = open.path.clone();
    let position = if open.append {
        vm.services.files.get(&path).map_or(0, Vec::len)
    } else {
        open.position
    };
    let Some(content) = vm.services.files.get_mut(&path) else {
        return Ok(-1);
    };
    let end = position.saturating_add(bytes.len());
    if content.len() < end {
        content.resize(end, 0);
    }
    content[position..end].copy_from_slice(&bytes);
    open.position = end;
    Ok(i64::try_from(bytes.len()).unwrap_or(-1))
}

fn file_close(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let handle = signed(args, 0)?;
    Ok(i64::from(vm.services.open_files.remove(&handle).is_some()))
}

fn file_size(vm: &Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let path = path(vm, args, 0)?;
    Ok(vm
        .services
        .files
        .get(&path)
        .map_or(-1, |content| i64::try_from(content.len()).unwrap_or(-1)))
}

fn file_exists(vm: &Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let path = path(vm, args, 0)?;
    let exists = vm.services.files.contains_key(&path) || vm.services.directories.contains_key(&path);
    Ok(i64::from(exists))
}

fn file_remove(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let path = path(vm, args, 0)?;
    Ok(if vm.services.files.remove(&path).is_some() {
        0
    } else {
        -1
    })
}

fn file_list(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let prefix = path(vm, args, 0)?;
    let prefix_with_slash = if prefix.is_empty() {
        String::new()
    } else {
        format!("{prefix}/")
    };
    let mut names: Vec<String> = Vec::new();
    for key in vm.services.files.keys() {
        let Some(rest) = key.strip_prefix(&prefix_with_slash) else {
            continue;
        };
        if !rest.contains('/') && !names.contains(&rest.to_owned()) {
            names.push(rest.to_owned());
        }
    }
    names.sort_unstable();
    let joined = names.join("\n").into_bytes();
    alloc_string(vm, &joined)
}

fn file_make_dir(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let path = path(vm, args, 0)?;
    if path.is_empty() && vm.memory.c_string(arg(args, 0)?)?.is_empty() {
        return Ok(-1);
    }
    vm.services.directories.insert(path, true);
    Ok(0)
}

fn read_file(vm: &mut Vm<'_>, args: &[u64]) -> Result<u64, VmError> {
    let path = path(vm, args, 0)?;
    let bytes = vm.services.files.get(&path).cloned().unwrap_or_default();
    alloc_string(vm, &bytes)
}

fn write_text(vm: &mut Vm<'_>, args: &[u64], append: bool) -> Result<i64, VmError> {
    let path = path(vm, args, 0)?;
    let text = vm.memory.c_string(arg(args, 1)?)?;
    if path.is_empty() {
        return Ok(-1);
    }
    let entry = vm.services.files.entry(path).or_default();
    if append {
        entry.extend_from_slice(&text);
    } else {
        *entry = text.clone();
    }
    Ok(i64::try_from(text.len()).unwrap_or(-1))
}
