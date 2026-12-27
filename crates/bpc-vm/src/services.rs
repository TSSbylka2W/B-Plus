use crate::error::VmError;
use crate::exec::Vm;
use crate::stdlib::arg;
use bpc_hir::BuiltinFunction;
use bpc_services::{FixedRng, ProviderPlan};
use std::collections::BTreeMap;

pub struct VmServices {
    pub fs_mem: bool,
    pub clock: Option<i64>,
    pub rng: Option<FixedRng>,
    pub net_mock: bool,
    pub capture_stdio: bool,
    pub files: BTreeMap<String, Vec<u8>>,
    pub open_files: BTreeMap<i64, OpenFile>,
    pub next_handle: i64,
    pub directories: BTreeMap<String, bool>,
}

pub struct OpenFile {
    pub path: String,
    pub position: usize,
    pub writable: bool,
    pub append: bool,
}

impl VmServices {
    pub fn plain() -> Self {
        Self {
            fs_mem: false,
            clock: None,
            rng: None,
            net_mock: false,
            capture_stdio: false,
            files: BTreeMap::new(),
            open_files: BTreeMap::new(),
            next_handle: 3,
            directories: BTreeMap::new(),
        }
    }

    pub fn from_plan(plan: &ProviderPlan) -> Self {
        let mut services = Self::plain();
        services.fs_mem = plan.fs_mem();
        services.clock = plan
            .clock_fixed()
            .map(|value| i64::try_from(value).unwrap_or(i64::MAX));
        services.rng = plan.rng_seed().map(FixedRng::new);
        services.net_mock = plan.net_mock();
        services.capture_stdio = plan.stdio_capture();
        services
    }

    pub fn reset_fs(&mut self) {
        self.files.clear();
        self.open_files.clear();
        self.directories.clear();
        self.next_handle = 3;
    }
}

pub fn test_builtin(vm: &mut Vm<'_>, kind: BuiltinFunction, args: &[u64]) -> Result<u64, VmError> {
    match kind {
        BuiltinFunction::TestClockSet => {
            let value = arg(args, 0)?.cast_signed();
            let clock = vm
                .services
                .clock
                .as_mut()
                .ok_or_else(|| VmError::new("test clock is not provided"))?;
            *clock = value;
            Ok(0)
        }
        BuiltinFunction::TestClockAdvance => {
            let delta = arg(args, 0)?.cast_signed();
            let clock = vm
                .services
                .clock
                .as_mut()
                .ok_or_else(|| VmError::new("test clock is not provided"))?;
            *clock = clock.saturating_add(delta);
            Ok(0)
        }
        BuiltinFunction::TestClockNow => {
            let clock = vm
                .services
                .clock
                .ok_or_else(|| VmError::new("test clock is not provided"))?;
            Ok(clock.cast_unsigned())
        }
        BuiltinFunction::TestRngSeed => {
            let seed = arg(args, 0)?.cast_signed();
            if vm.services.rng.is_none() {
                return Err(VmError::new("test random provider is not provided"));
            }
            vm.services.rng = Some(FixedRng::new(seed.cast_unsigned()));
            Ok(0)
        }
        BuiltinFunction::TestFsReset => {
            if !vm.services.fs_mem {
                return Err(VmError::new("test filesystem provider is not provided"));
            }
            vm.services.reset_fs();
            Ok(0)
        }
        _ => Err(VmError::new("unknown test control builtin")),
    }
}

pub fn fill_random(vm: &mut Vm<'_>, address: u64, count: usize) -> Result<u64, VmError> {
    let Some(rng) = vm.services.rng.as_mut() else {
        let mut bytes = vec![0_u8; count];
        if bpc_rt::fill_random(&mut bytes).is_err() {
            return Ok((-1_i64).cast_unsigned());
        }
        vm.memory.write_bytes(address, &bytes)?;
        return Ok(0);
    };
    let mut bytes = vec![0_u8; count];
    rng.fill(&mut bytes);
    vm.memory.write_bytes(address, &bytes)?;
    Ok(0)
}

pub fn mock_net(kind: BuiltinFunction) -> u64 {
    let value: i64 = match kind {
        BuiltinFunction::NetClose
        | BuiltinFunction::NetLocalPort
        | BuiltinFunction::NetSetNonblocking
        | BuiltinFunction::NetSetTimeout => 0,
        _ => -1,
    };
    value.cast_unsigned()
}

pub fn clock_now(vm: &Vm<'_>) -> u64 {
    vm.services
        .clock
        .map_or_else(crate::stdlib_perf::monotonic_ms, |value| {
            value.cast_unsigned()
        })
}
