use std::fmt;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Stage {
    Lexer,
    Parser,
    Frontend,
    Hir,
    Thir,
    Bir,
    Mir,
    Backend,
    Linker,
    Internal,
}

impl Stage {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lexer => "lexer",
            Self::Parser => "parser",
            Self::Frontend => "frontend",
            Self::Hir => "hir",
            Self::Thir => "thir",
            Self::Bir => "bir",
            Self::Mir => "mir",
            Self::Backend => "backend",
            Self::Linker => "linker",
            Self::Internal => "internal",
        }
    }
}

impl fmt::Display for Stage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::Stage;

    #[test]
    fn internal_stage_is_named() {
        assert_eq!(Stage::Internal.as_str(), "internal");
        assert_eq!(Stage::Bir.as_str(), "bir");
    }
}
