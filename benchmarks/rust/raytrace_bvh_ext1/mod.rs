use super::{build_node, fill_mesh, trace_rays, write_slot, COUNTER_OFFSET, TOTAL_BYTES};

pub(super) fn main() {
    let mut arena: Vec<i64> = vec![0; (TOTAL_BYTES / 8) as usize];
    fill_mesh(&mut arena);
    write_slot(&mut arena, COUNTER_OFFSET, 0);
    let root = build_node(&mut arena, 0, 8_192);
    if root < 0 {
        println!("0");
        return;
    }
    let checksum = trace_rays(&mut arena, 60_000);
    println!("{}", checksum);
}
