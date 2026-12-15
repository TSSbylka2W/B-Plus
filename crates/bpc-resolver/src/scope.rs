use crate::ids::{DefId, ScopeId};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ScopeKind {
    Module,
    Function,
    Block,
    State,
    Pipeline,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Scope {
    id: ScopeId,
    kind: ScopeKind,
    parent: Option<ScopeId>,
    owner: Option<DefId>,
    symbols: BTreeMap<String, DefId>,
}

impl Scope {
    pub(crate) fn new(
        id: ScopeId,
        kind: ScopeKind,
        parent: Option<ScopeId>,
        owner: Option<DefId>,
    ) -> Self {
        Self {
            id,
            kind,
            parent,
            owner,
            symbols: BTreeMap::new(),
        }
    }

    #[must_use]
    pub const fn id(&self) -> ScopeId {
        self.id
    }

    #[must_use]
    pub const fn kind(&self) -> ScopeKind {
        self.kind
    }

    #[must_use]
    pub const fn parent(&self) -> Option<ScopeId> {
        self.parent
    }

    #[must_use]
    pub const fn owner(&self) -> Option<DefId> {
        self.owner
    }

    #[must_use]
    pub fn lookup_direct(&self, name: &str) -> Option<DefId> {
        self.symbols.get(name).copied()
    }

    pub fn symbols(&self) -> impl Iterator<Item = (&str, DefId)> {
        self.symbols.iter().map(|(name, id)| (name.as_str(), *id))
    }

    pub(crate) fn insert(&mut self, name: String, id: DefId) -> bool {
        if self.symbols.contains_key(&name) {
            return false;
        }
        self.symbols.insert(name, id);
        true
    }
}
