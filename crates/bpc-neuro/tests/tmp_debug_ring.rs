mod bench_brain;
#[path = "bplus/ring.rs"]
mod ring;
#[path = "bplus/support.rs"]
mod support;

#[test]
fn debug_ring() {
    assert_eq!(support::pass_at_k(2, 2, 1), 1.0);
    ring::run();
}
