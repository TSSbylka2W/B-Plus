use super::expr::Literal;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Pattern {
    Wildcard,
    Identifier(String),
    Literal(Literal),
    Path(Vec<String>),
}
