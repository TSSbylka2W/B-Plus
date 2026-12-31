use super::super::GridMismatch;
use super::GridOutcome;

pub fn compare(before: &GridOutcome, after: &GridOutcome) -> Option<GridMismatch> {
    if let Some(mismatch) = compare_buffers(&before.buffers, &after.buffers, 0) {
        return Some(mismatch);
    }
    if let Some(mismatch) = compare_buffers(&before.globals, &after.globals, 1) {
        return Some(mismatch);
    }
    compare_returns(&before.returns, &after.returns)
}

fn compare_buffers(before: &[Vec<u8>], after: &[Vec<u8>], kind: u64) -> Option<GridMismatch> {
    if before.len() != after.len() {
        return Some(GridMismatch {
            location: vec![kind],
            before: u64::try_from(before.len()).unwrap_or(u64::MAX),
            after: u64::try_from(after.len()).unwrap_or(u64::MAX),
        });
    }
    for (index, (left, right)) in before.iter().zip(after).enumerate() {
        if left.len() != right.len() {
            return Some(GridMismatch {
                location: vec![kind, u64::try_from(index).unwrap_or(u64::MAX)],
                before: u64::try_from(left.len()).unwrap_or(u64::MAX),
                after: u64::try_from(right.len()).unwrap_or(u64::MAX),
            });
        }
        for (offset, (first, second)) in left.iter().zip(right).enumerate() {
            if first != second {
                return Some(GridMismatch {
                    location: vec![
                        kind,
                        u64::try_from(index).unwrap_or(u64::MAX),
                        u64::try_from(offset).unwrap_or(u64::MAX),
                    ],
                    before: u64::from(*first),
                    after: u64::from(*second),
                });
            }
        }
    }
    None
}

fn compare_returns(before: &[Option<u64>], after: &[Option<u64>]) -> Option<GridMismatch> {
    if before.len() != after.len() {
        return Some(GridMismatch {
            location: vec![2],
            before: u64::try_from(before.len()).unwrap_or(u64::MAX),
            after: u64::try_from(after.len()).unwrap_or(u64::MAX),
        });
    }
    for (index, (first, second)) in before.iter().zip(after).enumerate() {
        if first != second {
            return Some(GridMismatch {
                location: vec![2, u64::try_from(index).unwrap_or(u64::MAX)],
                before: first.unwrap_or(u64::MAX),
                after: second.unwrap_or(u64::MAX),
            });
        }
    }
    None
}
