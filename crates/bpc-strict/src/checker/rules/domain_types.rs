use super::domain::Interval;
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
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InFlightOp {
    pub socket: Option<DefId>,
    pub fd: Option<DefId>,
    pub buffer: DefId,
    pub operation: String,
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
    pub relations: Vec<Relation>,
    pub initialized: BTreeSet<DefId>,
    pub arrays: BTreeMap<DefId, InitState>,
    pub structs: BTreeMap<DefId, InitState>,
    pub resources: BTreeMap<DefId, ResourceState>,
    pub unchecked: BTreeMap<DefId, CheckKind>,
    pub excluded: BTreeMap<DefId, BTreeSet<i128>>,
    pub slice_lens: BTreeMap<DefId, u64>,
    pub slice_origin: BTreeMap<DefId, DefId>,
    pub ref_roots: BTreeMap<DefId, RootRef>,
    pub alloc_sizes: BTreeMap<DefId, Interval>,
    pub alloc_roots: BTreeMap<DefId, DefId>,
    pub secret_vars: BTreeSet<DefId>,
    pub secret_allocs: BTreeSet<DefId>,
    pub ptr_targets: BTreeMap<DefId, (DefId, bool)>,
    pub thread_borrows: BTreeMap<u32, (DefId, bool)>,
    pub task_tokens: BTreeMap<DefId, u32>,
    pub lock_depth: u32,
    pub timeouts: BTreeSet<DefId>,
    pub pending_sends: BTreeMap<DefId, SendObligation>,
    pub in_flight: Option<InFlightOp>,
    pub pending_waits: BTreeSet<DefId>,
}

impl State {
    pub fn interval_of(&self, var: DefId, ty: &Ty) -> Interval {
        self.intervals
            .get(&var)
            .cloned()
            .unwrap_or_else(|| Interval::from_type(ty))
    }
}
