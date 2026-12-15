use crate::def::{Def, DefKind};
use crate::ids::{DefId, ScopeId};
use crate::scope::{Scope, ScopeKind};
use bpc_diagnostics::ByteSpan;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reference {
    name: String,
    target: DefId,
    span: ByteSpan,
    scope: ScopeId,
}

impl Reference {
    pub(crate) fn new(name: String, target: DefId, span: ByteSpan, scope: ScopeId) -> Self {
        Self {
            name,
            target,
            span,
            scope,
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub const fn target(&self) -> DefId {
        self.target
    }

    #[must_use]
    pub const fn span(&self) -> ByteSpan {
        self.span
    }

    #[must_use]
    pub const fn scope(&self) -> ScopeId {
        self.scope
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Resolution {
    defs: Vec<Def>,
    scopes: Vec<Scope>,
    references: Vec<Reference>,
    root_scope: ScopeId,
}

impl Resolution {
    pub(crate) fn new(
        defs: Vec<Def>,
        scopes: Vec<Scope>,
        references: Vec<Reference>,
        root_scope: ScopeId,
    ) -> Self {
        Self {
            defs,
            scopes,
            references,
            root_scope,
        }
    }

    #[must_use]
    pub fn defs(&self) -> &[Def] {
        &self.defs
    }

    #[must_use]
    pub fn def(&self, id: DefId) -> Option<&Def> {
        self.defs.get(id.index())
    }

    #[must_use]
    pub fn scopes(&self) -> &[Scope] {
        &self.scopes
    }

    #[must_use]
    pub fn scope(&self, id: ScopeId) -> Option<&Scope> {
        self.scopes.get(id.index())
    }

    #[must_use]
    pub const fn root_scope(&self) -> ScopeId {
        self.root_scope
    }

    #[must_use]
    pub fn references(&self) -> &[Reference] {
        &self.references
    }

    #[must_use]
    pub fn lookup(&self, scope: ScopeId, name: &str) -> Option<DefId> {
        let mut current = Some(scope);
        while let Some(id) = current {
            let scope = self.scopes.get(id.index())?;
            if let Some(found) = scope.lookup_direct(name) {
                return Some(found);
            }
            current = scope.parent();
        }
        None
    }

    #[must_use]
    pub fn lookup_from_root(&self, name: &str) -> Option<DefId> {
        self.lookup(self.root_scope, name)
    }

    pub fn fields_of(&self, struct_def: DefId) -> impl Iterator<Item = &Def> + '_ {
        self.members_of(struct_def, DefKind::Field)
    }

    pub fn variants_of(&self, enum_def: DefId) -> impl Iterator<Item = &Def> + '_ {
        self.members_of(enum_def, DefKind::EnumVariant)
    }

    pub fn defs_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Def> + 'a {
        self.defs.iter().filter(move |def| def.name() == name)
    }

    pub fn scopes_of_kind(&self, kind: ScopeKind) -> impl Iterator<Item = &Scope> + '_ {
        self.scopes.iter().filter(move |scope| scope.kind() == kind)
    }

    fn members_of(&self, owner: DefId, kind: DefKind) -> impl Iterator<Item = &Def> + '_ {
        self.defs
            .iter()
            .filter(move |def| def.owner() == Some(owner) && def.kind() == kind)
    }
}
