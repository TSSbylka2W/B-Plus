use crate::gpu_call::{builtin_map, function_refs};
use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirProgram};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_typecheck::Ty;
use std::collections::HashMap;

#[path = "verify_tv_grid_call.rs"]
mod call_impl;
#[path = "verify_tv_grid_cmp.rs"]
mod cmp_impl;
#[path = "verify_tv_grid_exec.rs"]
mod exec_impl;
#[path = "verify_tv_grid_mem.rs"]
mod mem_impl;
#[path = "verify_tv_grid_support.rs"]
mod support_impl;
pub(super) use cmp_impl::compare;

const GRID_X: u64 = 2;
const BLOCK_X: u64 = 4;
const BLOCK_Y: u64 = 1;
const BLOCK_Z: u64 = 1;
const MEMORY_BYTES: usize = 4096;
const MAX_STEPS: usize = 100_000;
const MAX_BLOCKS: usize = 128;
const MAX_INSTRS: usize = 1024;
const MAX_PARAMS: usize = 8;
const MAX_SLOT_BYTES: usize = 65_536;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Address {
    pub(super) root: Root,
    pub(super) offset: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Root {
    Param(usize),
    Global(usize),
    Shared,
    Slot(usize),
}

#[derive(Clone)]
pub(super) struct ThreadState {
    pub(super) regs: Vec<u64>,
    pub(super) addresses: Vec<Option<Address>>,
    pub(super) slots: Vec<Vec<u8>>,
    pub(super) block: usize,
    pub(super) pc: usize,
    pub(super) at_barrier: bool,
    pub(super) done: bool,
    pub(super) return_value: Option<u64>,
    pub(super) thread_x: u64,
    pub(super) thread_y: u64,
    pub(super) thread_z: u64,
}

#[derive(Clone, Copy)]
pub(super) struct Launch {
    pub(super) block_x: u64,
    pub(super) thread_x: u64,
    pub(super) thread_y: u64,
    pub(super) thread_z: u64,
}

pub(super) struct Machine<'a> {
    pub(super) function: &'a MirFunction,
    pub(super) refs: HashMap<MirVReg, FunctionId>,
    pub(super) builtins: HashMap<FunctionId, BuiltinFunction>,
    pub(super) params: Vec<Vec<u8>>,
    pub(super) globals: Vec<Vec<u8>>,
    pub(super) shared: Vec<u8>,
}

#[derive(Clone, Copy)]
enum ParamInit {
    Buffer(usize),
    Scalar(u64),
}

pub(super) struct GridOutcome {
    buffers: Vec<Vec<u8>>,
    globals: Vec<Vec<u8>>,
    returns: Vec<Option<u64>>,
}

pub(super) fn simulate(program: &MirProgram, function: &MirFunction) -> Option<GridOutcome> {
    if !grid_eligible(program, function) {
        return None;
    }
    let refs = function_refs(function);
    let builtins = builtin_map(program);
    support_impl::check_supported(program, function, &refs, &builtins)?;
    let mut params = Vec::new();
    let mut inits = Vec::with_capacity(function.params.len());
    for (index, param) in function.params.iter().enumerate() {
        let ty = function.vregs.get(param.index())?.ty.clone();
        if is_pointer(&ty) {
            let buffer = params.len();
            params.push(initial_buffer(buffer)?);
            inits.push(ParamInit::Buffer(buffer));
        } else {
            inits.push(ParamInit::Scalar(scalar_value(index)?));
        }
    }
    let slots = slot_template(function)?;
    let globals = global_buffers(program)?;
    let mut machine = Machine {
        function,
        refs,
        builtins,
        params,
        globals,
        shared: vec![0; MEMORY_BYTES],
    };
    let mut returns = Vec::new();
    for block_x in 0..GRID_X {
        machine.shared.fill(0);
        let mut threads = Vec::new();
        for thread_z in 0..BLOCK_Z {
            for thread_y in 0..BLOCK_Y {
                for thread_x in 0..BLOCK_X {
                    threads.push(new_thread(
                        function,
                        &inits,
                        &slots,
                        thread_x,
                        thread_y,
                        thread_z,
                    )?);
                }
            }
        }
        run_block(&mut machine, &mut threads, block_x)?;
        for thread in threads {
            returns.push(thread.return_value);
        }
    }
    Some(GridOutcome {
        buffers: machine.params,
        globals: machine.globals,
        returns,
    })
}

fn grid_eligible(program: &MirProgram, function: &MirFunction) -> bool {
    if function.sret.is_some()
        || function.params.len() > MAX_PARAMS
        || function.blocks.is_empty()
        || function.blocks.len() > MAX_BLOCKS
        || function.entry.index() >= function.blocks.len()
    {
        return false;
    }
    let instrs: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    instrs <= MAX_INSTRS && program.globals.len() <= 64
}

fn is_pointer(ty: &Ty) -> bool {
    matches!(ty, Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_))
}

fn scalar_value(index: usize) -> Option<u64> {
    let offset = u64::try_from(index % 4).ok()?;
    1_u64.checked_add(offset)
}

fn initial_buffer(param: usize) -> Option<Vec<u8>> {
    let mut buffer = Vec::with_capacity(MEMORY_BYTES);
    for offset in 0..MEMORY_BYTES {
        buffer.push(initial_byte(param, offset)?);
    }
    Some(buffer)
}

fn initial_byte(param: usize, offset: usize) -> Option<u8> {
    let word = u64::try_from(offset / 8).ok()?;
    let base = u64::try_from(param).ok()?;
    let value = word.checked_add(base)?.checked_add(1)?;
    let shift = u32::try_from((offset % 8) * 8).ok()?;
    u8::try_from((value >> shift) & 0xff).ok()
}

fn slot_template(function: &MirFunction) -> Option<Vec<Vec<u8>>> {
    let mut total = 0_usize;
    let mut slots = Vec::with_capacity(function.slots.len());
    for slot in &function.slots {
        let size = usize::try_from(slot.bytes).ok()?;
        total = total.checked_add(size)?;
        if total > MAX_SLOT_BYTES {
            return None;
        }
        slots.push(vec![0; size]);
    }
    Some(slots)
}

fn global_buffers(program: &MirProgram) -> Option<Vec<Vec<u8>>> {
    let mut buffers = Vec::with_capacity(program.globals.len());
    for global in &program.globals {
        let size = usize::try_from(global.bytes).ok()?;
        if size > MAX_SLOT_BYTES {
            return None;
        }
        buffers.push(vec![0; size]);
    }
    Some(buffers)
}

fn new_thread(
    function: &MirFunction,
    inits: &[ParamInit],
    slots: &[Vec<u8>],
    thread_x: u64,
    thread_y: u64,
    thread_z: u64,
) -> Option<ThreadState> {
    let count = function.vregs.len();
    let mut regs = vec![0_u64; count];
    let mut addresses = vec![None; count];
    for (index, param) in function.params.iter().enumerate() {
        match inits.get(index)? {
            ParamInit::Buffer(buffer) => {
                *addresses.get_mut(param.index())? = Some(Address {
                    root: Root::Param(*buffer),
                    offset: 0,
                });
            }
            ParamInit::Scalar(value) => {
                *regs.get_mut(param.index())? = *value;
            }
        }
    }
    Some(ThreadState {
        regs,
        addresses,
        slots: slots.to_vec(),
        block: function.entry.index(),
        pc: 0,
        at_barrier: false,
        done: false,
        return_value: None,
        thread_x,
        thread_y,
        thread_z,
    })
}

fn run_block(machine: &mut Machine<'_>, threads: &mut [ThreadState], block_x: u64) -> Option<()> {
    let mut steps = 0_usize;
    loop {
        if threads.iter().all(|thread| thread.done) {
            return Some(());
        }
        let mut waiting = 0_usize;
        for thread in threads.iter_mut() {
            if thread.done {
                continue;
            }
            let launch = Launch {
                block_x,
                thread_x: thread.thread_x,
                thread_y: thread.thread_y,
                thread_z: thread.thread_z,
            };
            loop {
                steps = steps.checked_add(1)?;
                if steps > MAX_STEPS {
                    return None;
                }
                match exec_impl::step(machine, thread, launch)? {
                    exec_impl::Step::Continue => {}
                    exec_impl::Step::Barrier => {
                        thread.at_barrier = true;
                        waiting = waiting.checked_add(1)?;
                        break;
                    }
                    exec_impl::Step::Done => {
                        thread.done = true;
                        break;
                    }
                }
            }
        }
        if threads.iter().any(|thread| !thread.done && !thread.at_barrier) {
            return None;
        }
        if waiting > 0 {
            for thread in threads.iter_mut() {
                if thread.at_barrier {
                    thread.at_barrier = false;
                    thread.pc = thread.pc.checked_add(1)?;
                }
            }
        }
    }
}
