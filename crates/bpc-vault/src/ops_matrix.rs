use crate::model::Node;
use crate::scanutil::line_of;
use std::fs;
use std::path::Path;

const OPS: &str = "crates/bpc-typecheck/src/checker/ops.rs";
const UNARY: &str = "crates/bpc-typecheck/src/checker/unary.rs";
const FLOW: &str = "crates/bpc-typecheck/src/checker/flow.rs";

fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap_or_default()
}

fn mark(source: &str, short: &str, needle: &str) -> String {
    line_of(source, needle).map_or_else(|| short.to_owned(), |line| format!("{short}:{line}"))
}

pub fn ops_matrix_node(root: &Path) -> Option<Node> {
    let ops = read(root, OPS);
    let unary = read(root, UNARY);
    let flow = read(root, FLOW);
    if ops.is_empty() || unary.is_empty() || flow.is_empty() {
        return None;
    }
    let lines = [
        format!(
            "L2/L3 operator allow/deny matrix from bpc-typecheck; E0302={} E0303={} E0313={} E0329={} E0331={} E0332={}",
            mark(&ops, "typecheck/checker/ops.rs", "E0302"),
            mark(&unary, "typecheck/checker/unary.rs", "E0303"),
            mark(&ops, "typecheck/checker/ops.rs", "E0313"),
            mark(&ops, "typecheck/checker/ops.rs", "E0329"),
            mark(&ops, "typecheck/checker/ops.rs", "E0331"),
            mark(&ops, "typecheck/checker/ops.rs", "E0332")
        ),
        format!(
            "ALLOW `&& ||`: bool, bool -> bool; non-bool E0313 ({})",
            mark(&ops, "typecheck/checker/ops.rs", "BinaryOp::LogicalAnd")
        ),
        format!(
            "ALLOW `== !=`: same type operands -> bool; mismatched types E0302 ({})",
            mark(&ops, "typecheck/checker/ops.rs", "BinaryOp::Equal")
        ),
        format!(
            "ALLOW `< <= > >=`: same type numeric | vector | string | any | ptr | null -> bool; mismatched E0302, non-orderable E0302 ({})",
            mark(&ops, "typecheck/checker/ops.rs", "BinaryOp::Less")
        ),
        format!(
            "ALLOW `+ - * / %`: same numeric type -> same type; string + string -> string; mismatched E0302; E0329 constant integer div/rem by zero; E0331 constant overflow; % on float E0302 ({}, {})",
            mark(&ops, "typecheck/checker/ops.rs", "BinaryOp::Add"),
            mark(&ops, "typecheck/checker/ops.rs", "fn check_const_arith")
        ),
        format!(
            "ALLOW `& | ^`: integer or integer-vector operands of same type -> left type; others E0302 ({})",
            mark(&ops, "typecheck/checker/ops.rs", "BinaryOp::BitAnd")
        ),
        format!(
            "ALLOW `<< >>`: integer lhs and integer rhs -> lhs type; non-integer E0302; shift outside 0..bits-1 E0332 ({})",
            mark(&ops, "typecheck/checker/ops.rs", "BinaryOp::ShiftLeft")
        ),
        format!(
            "VECTORS ALLOW: float vectors `+ - * / == !=`; integer vectors `+ - & | ^ ~ == !=`; `%` on float vectors denied E0302; cast to array for other ops ({}; {})",
            mark(&ops, "typecheck/checker/ops.rs", "if left_ty.is_vector()"),
            mark(
                &ops,
                "typecheck/checker/ops.rs",
                "if op == BinaryOp::Remainder && left_ty.is_float()"
            )
        ),
        format!(
            "UNARY ALLOW: `-` numeric or float vector -> same type (else E0303); `!` bool -> bool (else E0303); `~` int or int vector -> same (else E0303); `&` -> &T; `&mut` -> &mut T; `*` Ref/MutRef/Ptr -> inner, Any/Null -> Any, else E0303 ({}; {})",
            mark(&unary, "typecheck/checker/unary.rs", "UnaryOp::Negate"),
            mark(&unary, "typecheck/checker/unary.rs", "UnaryOp::Dereference")
        ),
        format!(
            "CAST `as`: scalar/string/any/ptr/null/ref/mutref castable; vector<->array or array<->vector allowed only with equal fixed byte size; otherwise E0303; view pointer cast registers view ({})",
            mark(
                &flow,
                "typecheck/checker/flow.rs",
                "pub(crate) fn infer_cast"
            )
        ),
    ];
    Some(Node::new(
        "rules-ops-matrix",
        3,
        "Operator allow/deny matrix (binary, unary, cast, vectors)",
        &[
            "operators",
            "matrix",
            "types",
            "contracts",
            "rules",
            "autosync",
            "e0302",
            "e0303",
            "cast",
            "vectors",
        ],
        &lines.join("\n"),
    ))
}
