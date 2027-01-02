use crate::analysis_ptr::infer_pointer_flags;
use crate::signatures::address_taken_builtins;
use crate::support::{escape_bytes, range_bounds};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirProgram, Range};
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet};

pub const LOOP_PROTECT_VECTORIZE: u8 = 1;
pub const LOOP_PROTECT_UNROLL: u8 = 2;

thread_local! {
    static LOOP_PROTECT: Cell<u8> = const { Cell::new(0) };
    static PROFILE_INSTRUMENT: Cell<bool> = const { Cell::new(false) };
}

pub fn set_loop_protection(mask: u8) {
    LOOP_PROTECT.with(|cell| cell.set(mask));
}

pub fn loop_protection() -> u8 {
    LOOP_PROTECT.with(|cell| cell.get())
}

pub fn set_profile_instrument(enabled: bool) {
    PROFILE_INSTRUMENT.with(|cell| cell.set(enabled));
}
pub fn profile_instrument() -> bool {
    PROFILE_INSTRUMENT.with(|cell| cell.get())
}

#[derive(Clone, Debug)]
pub struct FuncSig {
    pub name: String,
    pub params: Vec<&'static str>,
    pub param_ptrs: Vec<bool>,
    pub ret: &'static str,
    pub sret: bool,
    pub return_range: Option<(i64, i64)>,
    pub noalias_return: bool,
}

pub struct Module {
    pub signatures: HashMap<FunctionId, FuncSig>,
    pub builtins: HashMap<FunctionId, BuiltinFunction>,
    pub global_defs: Vec<String>,
    pub string_defs: Vec<String>,
    strings: HashMap<String, String>,
    pub meta: Vec<String>,
    ranges: HashMap<(i64, i64), usize>,
    bool_range: Option<usize>,
    pub runtime_needed: Vec<BuiltinFunction>,
    pub externs: Vec<(String, String)>,
    pub intrinsics: BTreeSet<&'static str>,
    secret: HashSet<FunctionId>,
    fast: HashSet<FunctionId>,
    runtime_default_cc: Vec<BuiltinFunction>,
    alias_domain: Option<usize>,
    loop_meta: [Option<usize>; 4],
    branch_weights: Option<usize>,
    pub(crate) profile_enabled: bool,
    pub(crate) profile_bases: HashMap<FunctionId, usize>,
    pub(crate) profile_total: usize,
    triple: String,
}

pub fn function_name(id: FunctionId) -> String {
    format!("@fn_{}", id.index())
}

impl Module {
    pub fn new(program: &MirProgram, triple: &str) -> Self {
        let mut signatures = HashMap::new();
        for function in &program.functions {
            let flags = infer_pointer_flags(program, function);
            signatures.insert(function.id, crate::signatures::signature(function, &flags));
        }
        let builtins = program
            .builtins
            .iter()
            .map(|(id, kind)| (*id, *kind))
            .collect();
        let global_defs = program
            .globals
            .iter()
            .map(|global| {
                let bytes = usize::try_from(global.bytes).unwrap_or(1).max(1);
                let align = if bytes >= 32 {
                    global.align.max(64)
                } else {
                    global.align.max(1)
                };
                format!(
                    "@bpc_g{} = internal global [{} x i8] zeroinitializer, align {}",
                    global.id.index(),
                    bytes,
                    align
                )
            })
            .collect();
        let runtime_default_cc = address_taken_builtins(program, &builtins);
        Self {
            signatures,
            builtins,
            global_defs,
            string_defs: Vec::new(),
            strings: HashMap::new(),
            meta: Vec::new(),
            ranges: HashMap::new(),
            bool_range: None,
            runtime_needed: Vec::new(),
            externs: Vec::new(),
            intrinsics: BTreeSet::new(),
            secret: crate::secret::secret_functions(program),
            fast: crate::fast_functions::fast_functions(program),
            runtime_default_cc,
            alias_domain: None,
            loop_meta: [None; 4],
            branch_weights: None,
            profile_enabled: false,
            profile_bases: HashMap::new(),
            profile_total: 0,
            triple: triple.to_owned(),
        }
    }

    pub fn is_secret(&self, id: FunctionId) -> bool {
        self.secret.contains(&id)
    }

    pub fn is_fast(&self, id: FunctionId) -> bool {
        self.fast.contains(&id)
    }

    pub fn runtime_is_fast(&self, kind: BuiltinFunction) -> bool {
        !self.runtime_default_cc.contains(&kind)
    }

    pub fn is_windows(&self) -> bool {
        let triple = self.triple.to_ascii_lowercase();
        triple.contains("windows") || triple.contains("msvc") || triple.contains("mingw")
    }

    pub fn signature(&self, id: FunctionId) -> Option<&FuncSig> {
        self.signatures.get(&id)
    }

    pub fn builtin(&self, id: FunctionId) -> Option<BuiltinFunction> {
        self.builtins.get(&id).copied()
    }

    pub fn intern_string(&mut self, decoded: &str) -> String {
        if let Some(name) = self.strings.get(decoded) {
            return name.clone();
        }
        let index = self.string_defs.len();
        let name = format!("@.bpc_str{index}");
        let mut bytes = decoded.as_bytes().to_vec();
        bytes.push(0);
        let body = escape_bytes(&bytes);
        self.string_defs.push(format!(
            "{name} = private unnamed_addr constant [{} x i8] c\"{body}\", align 1",
            bytes.len()
        ));
        self.strings.insert(decoded.to_owned(), name.clone());
        name
    }

    pub fn range_node(&mut self, range: Range) -> Option<usize> {
        let (lo, hi) = range_bounds((range.lo, range.hi))?;
        if let Some(id) = self.ranges.get(&(lo, hi)) {
            return Some(*id);
        }
        let id = self.meta.len();
        self.meta.push(format!("!{id} = !{{i64 {lo}, i64 {hi}}}"));
        self.ranges.insert((lo, hi), id);
        Some(id)
    }

    pub fn range_node_bounds(&mut self, lo: i64, hi: i64) -> Option<usize> {
        let range = Range { lo, hi };
        self.range_node(range)
    }

    pub fn bool_range_node(&mut self) -> usize {
        if let Some(id) = self.bool_range {
            return id;
        }
        let id = self.meta.len();
        self.meta.push(format!("!{id} = !{{i8 0, i8 2}}"));
        self.bool_range = Some(id);
        id
    }

    pub fn meta_list(&mut self, ids: &[usize]) -> usize {
        let id = self.meta.len();
        let items: Vec<String> = ids.iter().map(|item| format!("!{item}")).collect();
        self.meta.push(format!("!{id} = !{{{}}}", items.join(", ")));
        id
    }

    pub fn scope_node(&mut self) -> usize {
        let domain = self.alias_domain();
        let id = self.meta.len();
        self.meta.push(format!(
            "!{id} = distinct !{{!{id}, !{domain}, !\"slot{id}\"}}"
        ));
        id
    }

    pub fn loop_metadata_for(&mut self, mask: u8) -> usize {
        let slot = usize::from(mask & 3);
        if let Some(id) = self.loop_meta[slot] {
            return id;
        }
        let mut nodes = Vec::new();
        if mask & LOOP_PROTECT_VECTORIZE != 0 {
            let disable = self.meta.len();
            self.meta.push(format!(
                "!{disable} = !{{!\"llvm.loop.vectorize.enable\", i1 false}}"
            ));
            nodes.push(disable);
            let block = self.meta.len();
            self.meta
                .push(format!("!{block} = !{{!\"llvm.loop.vectorize.disable\"}}"));
            nodes.push(block);
        } else {
            let vectorize = self.meta.len();
            self.meta.push(format!(
                "!{vectorize} = !{{!\"llvm.loop.vectorize.enable\", i1 true}}"
            ));
            nodes.push(vectorize);
            let interleave = self.meta.len();
            self.meta.push(format!(
                "!{interleave} = !{{!\"llvm.loop.interleave.count\", i32 4}}"
            ));
            nodes.push(interleave);
            let align = self.meta.len();
            self.meta
                .push(format!("!{align} = !{{!\"llvm.loop.align\", i32 64}}"));
            nodes.push(align);
        }
        if mask & LOOP_PROTECT_UNROLL != 0 {
            let unroll = self.meta.len();
            self.meta
                .push(format!("!{unroll} = !{{!\"llvm.loop.unroll.disable\"}}"));
            nodes.push(unroll);
        }
        let id = self.meta.len();
        let items: Vec<String> = std::iter::once(format!("!{id}"))
            .chain(nodes.iter().map(|node| format!("!{node}")))
            .collect();
        self.meta
            .push(format!("!{id} = distinct !{{{}}}", items.join(", ")));
        self.loop_meta[slot] = Some(id);
        id
    }

    pub fn branch_weights_node(&mut self) -> usize {
        if let Some(id) = self.branch_weights {
            return id;
        }
        let id = self.meta.len();
        self.meta
            .push(format!("!{id} = !{{!\"branch_weights\", i32 2000, i32 1}}"));
        self.branch_weights = Some(id);
        id
    }

    fn alias_domain(&mut self) -> usize {
        if let Some(id) = self.alias_domain {
            return id;
        }
        let id = self.meta.len();
        self.meta.push(format!("!{id} = distinct !{{!{id}}}"));
        self.alias_domain = Some(id);
        id
    }

    pub fn mark_runtime(&mut self, kind: BuiltinFunction) {
        if kind.is_system() {
            return;
        }
        if !self.runtime_needed.contains(&kind) {
            self.runtime_needed.push(kind);
        }
    }

    pub fn require_extern(&mut self, name: &str, declaration: &str) {
        if self.externs.iter().any(|(existing, _)| existing == name) {
            return;
        }
        self.externs.push((name.to_owned(), declaration.to_owned()));
    }

    pub fn require_intrinsic(&mut self, name: &'static str, declaration: &'static str) {
        if self.intrinsics.insert(name) {
            self.externs.push((name.to_owned(), declaration.to_owned()));
        }
    }
}
