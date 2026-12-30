use super::{CompilerGraph, Tropical, compiler_graph_from_vault, max_plus_matmul, max_plus_matvec};

#[test]
fn tropical_semiring_uses_max_and_addition() {
    let a = Tropical::new(3);
    let b = Tropical::new(-2);
    assert_eq!(a.join(b), a);
    assert_eq!(a.times(b), Tropical::new(1));
    assert_eq!(a.times(Tropical::one()), a);
    assert_eq!(a.join(Tropical::zero()), a);
    assert_eq!(a.times(Tropical::zero()), Tropical::zero());
    assert_eq!(a.times(b.join(Tropical::new(5))), a.times(Tropical::new(5)));
}

#[test]
fn max_plus_matrix_products_match_manual_values() {
    let matrix = [
        Tropical::new(1),
        Tropical::new(5),
        Tropical::new(4),
        Tropical::new(2),
    ];
    let vector = [Tropical::new(2), Tropical::new(-1)];
    let result = max_plus_matvec(&matrix, 2, 2, &vector);
    assert_eq!(result, vec![Tropical::new(4), Tropical::new(6)]);
    let right = [
        Tropical::new(0),
        Tropical::new(3),
        Tropical::new(1),
        Tropical::new(4),
    ];
    let product = max_plus_matmul(&matrix, &right, 2, 2, 2);
    assert_eq!(
        product,
        vec![
            Tropical::new(6),
            Tropical::new(9),
            Tropical::new(4),
            Tropical::new(7)
        ]
    );
    let empty = max_plus_matvec(&matrix, 2, 2, &[Tropical::zero(), Tropical::zero()]);
    assert_eq!(empty, vec![Tropical::zero(), Tropical::zero()]);
}

#[test]
fn hypergraph_geodesic_requires_all_predicates() {
    let mut graph = CompilerGraph::new();
    graph.add_hyperlink("E0521", &[], "tag", 0);
    graph.add_hyperlink("E0521", &["tag", "missing"], "patch:blocked", 99);
    graph.add_hyperlink("E0521", &["tag"], "patch:ready", 13);
    let result = graph.geodesic_from(&["E0521"]);
    let ready = graph.node_index("patch:ready").expect("ready node");
    let blocked = graph.node_index("patch:blocked").expect("blocked node");
    assert_eq!(result.distances[ready], Tropical::new(13));
    assert_eq!(result.distances[blocked], Tropical::zero());
    assert_eq!(
        graph.path("E0521", "patch:ready"),
        Some(vec!["E0521".to_owned(), "patch:ready".to_owned()])
    );
    assert_eq!(
        graph.nearest_patch("E0521").map(|item| item.0),
        Some("patch:ready".to_owned())
    );
}

#[test]
fn vault_compiler_graph_ranks_error_patches_by_penalty() {
    let vault = bpc_vault::builtin_vault();
    let graph = compiler_graph_from_vault(&vault);
    let best = graph.nearest_patch("E0521").expect("E0521 patch");
    assert_eq!(best.0, "patch:E0521");
    assert_eq!(best.1, Tropical::new(13));
    assert_eq!(best.2.first().map(String::as_str), Some("E0521"));
    let lighter = graph.nearest_patch("E0524").expect("E0524 patch");
    assert_eq!(lighter.0, "patch:E0524");
    assert_eq!(lighter.1, Tropical::new(14));
}
