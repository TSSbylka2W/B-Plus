use super::{BvhNode, build_node, fill_mesh, trace_rays};

pub(super) fn main() {
    let mut verts = vec![0_i64; 9 * 8192];
    let mut cent = vec![0_i64; 3 * 8192];
    let mut order = vec![0_i64; 8192];
    let mut nodes: Vec<BvhNode> = Vec::new();
    fill_mesh(&mut verts, &mut cent, &mut order);
    let mut counter: i64 = 0;
    let root = build_node(&mut nodes, &verts, &cent, &mut order, 0, 8192, &mut counter);
    if root < 0 { println!("0"); return; }
    let checksum = trace_rays(&nodes, &verts, &order, 60000);
    println!("{}", checksum);
}
