use crate::analysis_ptr::infer_pointer_flags;
use crate::support::{DOUBLE, I64, PTR, VOID, escape_bytes, pointer_type, range_attribute};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirFunction, MirProgram, Range};
use bpc_typecheck::Ty;
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct FuncSig {
    pub name: String,
    pub params: Vec<&'static str>,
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
}

pub fn function_name(id: FunctionId) -> String {
    format!("@fn_{}", id.index())
}

impl Module {
    pub fn new(program: &MirProgram) -> Self {
        let mut signatures = HashMap::new();
        for function in &program.functions {
            let flags = infer_pointer_flags(program, function);
            signatures.insert(function.id, signature(function, &flags));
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
                let align = global.align.max(1);
                format!(
                    "@bpc_g{} = internal global [{} x i8] zeroinitializer, align {}",
                    global.id.index(),
                    bytes,
                    align
                )
            })
            .collect();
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
        }
    }

    pub fn is_secret(&self, id: FunctionId) -> bool {
        self.secret.contains(&id)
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
        let (lo, hi) = crate::support::range_bounds((range.lo, range.hi))?;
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
        let id = self.meta.len();
        self.meta.push(format!("!{id} = distinct !{{!{id}}}"));
        id
    }

    pub fn mark_runtime(&mut self, kind: BuiltinFunction) {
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

fn signature(function: &MirFunction, ptr: &[bool]) -> FuncSig {
    let mut params = Vec::with_capacity(function.params.len() + 1);
    for param in &function.params {
        let ty = function
            .vregs
            .get(param.index())
            .map_or(&Ty::Any, |info| &info.ty);
        let kind = if ptr.get(param.index()).copied().unwrap_or(false) {
            PTR
        } else if matches!(ty, Ty::F32 | Ty::F64) {
            DOUBLE
        } else {
            I64
        };
        params.push(kind);
    }
    let sret = function.sret.is_some();
    if sret {
        params.push(PTR);
    }
    let returns_ptr = ptr.iter().enumerate().any(|(index, is_ptr)| {
        *is_ptr
            && function.blocks.iter().any(|block| {
                matches!(
                    &block.terminator,
                    Some(bpc_mir::MirTerminator::Return(Some(value)))
                        if value.index() == index
                )
            })
    });
    let ret = if sret {
        VOID
    } else if pointer_type(&function.return_type)
        || (matches!(function.return_type, Ty::Any) && returns_ptr)
    {
        PTR
    } else if matches!(function.return_type, Ty::F32 | Ty::F64) {
        DOUBLE
    } else {
        I64
    };
    FuncSig {
        name: function_name(function.id),
        params,
        ret,
        sret,
        return_range: function.return_range,
        noalias_return: matches!(function.return_type, Ty::MutRef(_)),
    }
}

pub fn param_attributes(function: &MirFunction, signature: &FuncSig) -> Vec<String> {
    let mut attributes = Vec::new();
    for (index, param) in function.params.iter().enumerate() {
        let ty = function
            .vregs
            .get(param.index())
            .map_or(&Ty::Any, |info| &info.ty);
        let mut parts = Vec::new();
        if matches!(ty, Ty::MutRef(_)) {
            parts.push("noalias".to_owned());
        }
        if signature.params.get(index).copied() == Some(I64)
            && let Some(range) = function.param_ranges.get(index).copied().flatten()
            && let Some(attribute) = range_attribute(range)
        {
            parts.push(attribute);
        }
        attributes.push(parts.join(" "));
    }
    if function.sret.is_some() {
        attributes.push("noalias".to_owned());
    }
    attributes
}

pub fn return_attributes(function: &MirFunction, signature: &FuncSig) -> String {
    let mut parts = Vec::new();
    if signature.ret == I64
        && let Some(range) = function.return_range
        && let Some(attribute) = range_attribute(range)
    {
        parts.push(attribute);
    }
    if signature.noalias_return {
        parts.push("noalias".to_owned());
    }
    parts.join(" ")
}

pub fn function_attributes(function: &MirFunction, secret: bool) -> String {
    let mut attributes = String::new();
    if function.total {
        attributes.push_str(" #0");
    }
    if secret {
        attributes.push_str(" #1");
    }
    attributes
}
