use super::Ty;
pub fn is_implicit_endian(expected: &Ty, actual: &Ty) -> bool {
    match (expected, actual) {
        (Ty::Int(left), Ty::Int(right)) => left.is_big_endian() != right.is_big_endian(),
        _ => false,
    }
}
