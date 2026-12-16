#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TypeExpr {
    Named(String),
    Array {
        length: Option<u64>,
        element: Box<Self>,
    },
    Reference(Box<Self>),
    MutableReference(Box<Self>),
    Pointer(Box<Self>),
}
