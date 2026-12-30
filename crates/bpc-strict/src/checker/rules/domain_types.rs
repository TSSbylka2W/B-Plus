use super::domain::Interval;
use super::float_domain::FloatInterval;
use bpc_resolver::DefId;
use bpc_typecheck::Ty;
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_ALLOCATION_BYTES: i128 = 16 * 1024 * 1024;
pub const MAX_NETWORK_BUFFER_BYTES: i128 = 1024 * 1024;
pub const MAX_TIMEOUT_MS: i128 = 600_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InitState {
    All,
    Members(BTreeSet<String>),
    Elements(BTreeSet<u64>),
}

impl InitState {
    pub fn intersect(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::All, value) | (value, Self::All) => value.clone(),
            (Self::Members(a), Self::Members(b)) => {
                Self::Members(a.intersection(b).cloned().collect())
            }
            (Self::Elements(a), Self::Elements(b)) => {
                Self::Elements(a.intersection(b).copied().collect())
            }
            (Self::Members(_), Self::Elements(_)) | (Self::Elements(_), Self::Members(_)) => {
                Self::Members(BTreeSet::new())
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResourceKind {
    File,
    Socket,
    Memory,
    Task,
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResourceState {
    Owned(ResourceKind),
    Invalid,
    Released,
    Moved,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CheckKind {
    Status,
    AllocZero,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SendObligation {
    pub socket: Option<DefId>,
    pub buffer: Option<DefId>,
    pub expected_len: Option<i128>,
    pub expected_var: Option<DefId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InFlightOp {
    pub socket: Option<DefId>,
    pub fd: Option<DefId>,
    pub buffer: DefId,
    pub operation: String,
    pub sequence: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingWait {
    pub handle: Option<DefId>,
    pub uring: bool,
    pub rio: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ThreadAccess {
    bits: u8,
}

impl ThreadAccess {
    const PLAIN_READ: u8 = 1;
    const PLAIN_WRITE: u8 = 2;
    const ATOMIC_READ: u8 = 4;
    const ATOMIC_WRITE: u8 = 8;

    pub const NONE: Self = Self { bits: 0 };

    pub const fn read() -> Self {
        Self {
            bits: Self::PLAIN_READ,
        }
    }

    pub const fn write() -> Self {
        Self {
            bits: Self::PLAIN_WRITE,
        }
    }

    pub const fn exclusive() -> Self {
        Self {
            bits: Self::PLAIN_READ | Self::PLAIN_WRITE,
        }
    }

    pub const fn atomic_read() -> Self {
        Self {
            bits: Self::ATOMIC_READ,
        }
    }

    pub const fn atomic_write() -> Self {
        Self {
            bits: Self::ATOMIC_WRITE,
        }
    }

    pub fn add_plain_read(&mut self) {
        self.bits |= Self::PLAIN_READ;
    }

    pub fn add_plain_write(&mut self) {
        self.bits |= Self::PLAIN_WRITE;
    }

    pub fn add_atomic_read(&mut self) {
        self.bits |= Self::ATOMIC_READ;
    }

    pub fn add_atomic_write(&mut self) {
        self.bits |= Self::ATOMIC_WRITE;
    }

    pub const fn is_empty(self) -> bool {
        self.bits == 0
    }

    pub fn races(self, other: Self) -> bool {
        if self.is_empty() || other.is_empty() {
            return false;
        }
        if self.has_plain_write() || other.has_plain_write() {
            return true;
        }
        (self.has_atomic_write() && other.has_plain_read())
            || (other.has_atomic_write() && self.has_plain_read())
    }

    const fn has_plain_read(self) -> bool {
        self.bits & Self::PLAIN_READ != 0
    }

    const fn has_plain_write(self) -> bool {
        self.bits & Self::PLAIN_WRITE != 0
    }

    const fn has_atomic_write(self) -> bool {
        self.bits & Self::ATOMIC_WRITE != 0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ThreadBorrow {
    pub target: DefId,
    pub access: ThreadAccess,
    pub allocation: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RootRef {
    Local,
    Param,
    Global,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Relation {
    pub lo: DefId,
    pub hi: DefId,
    pub offset: i128,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct State {
    pub intervals: BTreeMap<DefId, Interval>,
    pub float_intervals: BTreeMap<DefId, FloatInterval>,
    pub relations: Vec<Relation>,
    pub initialized: BTreeSet<DefId>,
    pub arrays: BTreeMap<DefId, InitState>,
    pub structs: BTreeMap<DefId, InitState>,
    pub resources: BTreeMap<DefId, ResourceState>,
    pub unchecked: BTreeMap<DefId, CheckKind>,
    pub excluded: BTreeMap<DefId, BTreeSet<i128>>,
    pub slice_lens: BTreeMap<DefId, u64>,
    pub slice_min_lens: BTreeMap<DefId, u64>,
    pub slice_origin: BTreeMap<DefId, DefId>,
    pub ref_roots: BTreeMap<DefId, RootRef>,
    pub alloc_sizes: BTreeMap<DefId, Interval>,
    pub alloc_roots: BTreeMap<DefId, DefId>,
    pub secret_vars: BTreeSet<DefId>,
    pub secret_allocs: BTreeSet<DefId>,
    pub tainted_vars: BTreeSet<DefId>,
    pub tainted_allocs: BTreeSet<DefId>,
    pub csprng_allocs: BTreeSet<DefId>,
    pub consumed_nonces: BTreeSet<DefId>,
    pub ptr_targets: BTreeMap<DefId, (DefId, bool)>,
    pub thread_borrows: BTreeMap<u32, ThreadBorrow>,
    pub task_tokens: BTreeMap<DefId, u32>,
    pub locks: BTreeMap<Option<DefId>, u32>,
    pub timeouts: BTreeSet<DefId>,
    pub pending_sends: BTreeMap<DefId, SendObligation>,
    pub in_flight: BTreeMap<DefId, InFlightOp>,
    pub pending_waits: BTreeMap<DefId, PendingWait>,
}

impl State {
    pub fn interval_of(&self, var: DefId, ty: &Ty) -> Interval {
        self.intervals
            .get(&var)
            .cloned()
            .unwrap_or_else(|| Interval::from_type(ty))
    }

    pub fn float_interval_of(&self, var: DefId, ty: &Ty) -> FloatInterval {
        self.float_intervals
            .get(&var)
            .cloned()
            .unwrap_or_else(|| FloatInterval::from_type(ty))
    }
}
