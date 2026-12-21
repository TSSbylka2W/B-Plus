use crate::opt_lattice::Fact;

pub fn concretizes(fact: Fact, value: i64) -> bool {
    let bits = value.cast_unsigned();
    if value < fact.range.lo || value > fact.range.hi {
        return false;
    }
    if fact.congruence.modulus > 1
        && bits % fact.congruence.modulus != fact.congruence.remainder % fact.congruence.modulus
    {
        return false;
    }
    (bits & fact.bits.zeros) == 0 && (bits & fact.bits.ones) == fact.bits.ones
}

pub fn abstract_values(values: &[i64]) -> Fact {
    let mut iter = values.iter();
    let Some(first) = iter.next() else {
        return Fact::top();
    };
    let mut fact = Fact::constant_bits(first.cast_unsigned());
    for value in iter {
        fact = fact.join(Fact::constant_bits(value.cast_unsigned()));
    }
    fact
}

pub fn is_upper_bound(fact: Fact, values: &[i64]) -> bool {
    values.iter().all(|value| concretizes(fact, *value))
}

pub fn galois_adjoint(precise: Fact, candidate: Fact) -> bool {
    let joined = precise.join(candidate);
    joined == candidate
}
