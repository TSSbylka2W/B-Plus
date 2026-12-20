use crate::error::VmError;
use crate::exec::Vm;
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::BTreeMap;

pub struct ThreadState {
    next: i64,
    results: BTreeMap<i64, u64>,
}

impl ThreadState {
    pub fn new() -> Self {
        Self {
            next: 1,
            results: BTreeMap::new(),
        }
    }

    fn insert(&mut self, result: u64) -> i64 {
        let id = self.next;
        self.next = self.next.saturating_add(1);
        self.results.insert(id, result);
        id
    }
}

pub fn builtin(vm: &mut Vm<'_>, kind: BuiltinFunction, args: &[u64]) -> Result<u64, VmError> {
    let value = match kind {
        BuiltinFunction::ThreadSpawn => spawn(vm, args)?,
        BuiltinFunction::ThreadJoin => join(vm, args)?,
        _ => return Err(VmError::new("non-thread builtin reached thread runtime")),
    };
    Ok(value.cast_unsigned())
}

fn arg(args: &[u64], index: usize) -> Result<u64, VmError> {
    args.get(index)
        .copied()
        .ok_or_else(|| VmError::new("missing thread builtin argument"))
}

fn spawn(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let function = arg(args, 0)?;
    let argument = arg(args, 1)?;
    let Ok(index) = usize::try_from(function) else {
        return Ok(0);
    };
    let id = FunctionId::new(index);
    if !vm.program.functions.iter().any(|entry| entry.id == id) {
        return Ok(0);
    }
    if vm
        .program
        .builtins
        .iter()
        .any(|(builtin, _)| *builtin == id)
    {
        return Ok(0);
    }
    let result = vm.call(id, &[argument], None)?.unwrap_or(0);
    Ok(vm.threads.insert(result))
}

fn join(vm: &mut Vm<'_>, args: &[u64]) -> Result<i64, VmError> {
    let handle = arg(args, 0)?.cast_signed();
    if handle <= 0 {
        return Ok(0);
    }
    Ok(vm
        .threads
        .results
        .remove(&handle)
        .unwrap_or(0)
        .cast_signed())
}
