use super::Lowerer;
use crate::ir::{Place, PlaceRoot, Projection};
use bpc_hir::{HirExpr, HirExprKind};
use bpc_parser::ast::UnaryOp;

impl Lowerer<'_> {
    pub fn read_place(&mut self, expr: &HirExpr) -> Place {
        match &expr.kind {
            HirExprKind::Local(local) => Place {
                root: PlaceRoot::Reg(self.local_reg(*local)),
                path: Vec::new(),
            },
            HirExprKind::Global(global) => Place {
                root: PlaceRoot::Global(*global),
                path: Vec::new(),
            },
            HirExprKind::Field { object, index, .. } => {
                let mut place = self.read_place(object);
                let field = self.resolve_field(*index, expr.span);
                place.path.push(Projection::Field(field));
                place
            }
            HirExprKind::Index {
                object,
                index,
                proven,
            } => {
                if matches!(object.ty, bpc_typecheck::Ty::Ptr(_)) {
                    let pointer = self.lower_expr(object);
                    let lowered = self.lower_expr(index);
                    return Place {
                        root: PlaceRoot::Reg(pointer),
                        path: vec![Projection::Index {
                            index: lowered,
                            proven: *proven,
                        }],
                    };
                }
                let mut place = self.read_place(object);
                let lowered = self.lower_expr(index);
                place.path.push(Projection::Index {
                    index: lowered,
                    proven: *proven,
                });
                place
            }
            HirExprKind::Unary {
                op: UnaryOp::Dereference,
                operand,
            } => Place {
                root: PlaceRoot::Deref(self.lower_expr(operand)),
                path: Vec::new(),
            },
            _ => {
                let reg = self.lower_expr(expr);
                Place {
                    root: PlaceRoot::Reg(reg),
                    path: Vec::new(),
                }
            }
        }
    }

    pub fn resolve_field(&mut self, index: Option<u32>, span: bpc_diagnostics::ByteSpan) -> u32 {
        index.unwrap_or_else(|| {
            self.error(
                "E0603",
                "field has no resolved layout index".to_owned(),
                span,
                "check that the field belongs to a declared struct",
            );
            0
        })
    }

    pub fn lower_place(&mut self, expr: &HirExpr) -> Place {
        match &expr.kind {
            HirExprKind::Local(local) => Place {
                root: PlaceRoot::Reg(self.local_reg(*local)),
                path: Vec::new(),
            },
            HirExprKind::Global(global) => Place {
                root: PlaceRoot::Global(*global),
                path: Vec::new(),
            },
            HirExprKind::Field { object, index, .. } => {
                let mut place = self.lower_place(object);
                let field = (*index).unwrap_or_else(|| {
                    self.error(
                        "E0603",
                        "field has no resolved layout index".to_owned(),
                        expr.span,
                        "check that the field belongs to a declared struct",
                    );
                    0
                });
                place.path.push(Projection::Field(field));
                place
            }
            HirExprKind::Index {
                object,
                index,
                proven,
            } => {
                let lowered = self.lower_expr(index);
                if matches!(object.ty, bpc_typecheck::Ty::Ptr(_)) {
                    let pointer = self.lower_expr(object);
                    return Place {
                        root: PlaceRoot::Reg(pointer),
                        path: vec![Projection::Index {
                            index: lowered,
                            proven: *proven,
                        }],
                    };
                }
                let mut place = self.lower_place(object);
                place.path.push(Projection::Index {
                    index: lowered,
                    proven: *proven,
                });
                place
            }
            HirExprKind::Unary {
                op: UnaryOp::Dereference,
                operand,
            } => Place {
                root: PlaceRoot::Deref(self.lower_expr(operand)),
                path: Vec::new(),
            },
            _ => {
                self.error(
                    "E0601",
                    "assignment target is not a place".to_owned(),
                    expr.span,
                    "assign to a variable, field or index",
                );
                let reg = self.lower_expr(expr);
                Place {
                    root: PlaceRoot::Reg(reg),
                    path: Vec::new(),
                }
            }
        }
    }
}
