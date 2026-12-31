use super::Checker;
use crate::layout::gpu::validate_gpu_struct;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{
    AssignOp, Expr, ExprKind, ItemKind, PipelineItem, PipelineResource, Stmt, StmtKind,
};
use bpc_resolver::DefKind;

impl Checker<'_> {
    pub(crate) fn check_gpu_layout_structs(&mut self) {
        let program = self.program;
        for item in program.items() {
            let ItemKind::Struct(struct_item) = &item.kind else {
                continue;
            };
            let Some(def) = self.resolution.lookup_from_root(&struct_item.name) else {
                continue;
            };
            let marked = self
                .layouts
                .struct_layout(def)
                .is_some_and(|layout| layout.gpu_layout);
            if !marked {
                continue;
            }
            let issues = validate_gpu_struct(&self.layouts, self.resolution, def, item.span);
            for issue in issues {
                self.error(issue.code, issue.message, issue.span, issue.help);
            }
        }
    }

    pub(crate) fn check_pipeline_resources(&mut self, pipeline: &PipelineItem) {
        for resource in &pipeline.resources {
            self.check_pipeline_resource(resource);
        }
    }

    fn check_pipeline_resource(&mut self, resource: &PipelineResource) {
        let Some((type_name, _)) = property_ident(&resource.statements, "type") else {
            return;
        };
        let Some((expr, span)) = property_expr(&resource.statements, "element") else {
            return;
        };
        let structured = matches!(type_name, "structured" | "rwstructured");
        if !structured {
            self.error(
                "E0327",
                format!(
                    "`element` is only supported on structured resources (resource `{}`)",
                    resource.name
                ),
                span,
                "use `type = structured` or `type = rwstructured`",
            );
            return;
        }
        let ExprKind::Identifier(element_name) = &expr.kind else {
            self.error(
                "E0327",
                format!(
                    "GPU resource `{}` element must be a struct name",
                    resource.name
                ),
                span,
                "write `element = StructName`",
            );
            return;
        };
        let Some(def) = self.resolution.lookup_from_root(element_name) else {
            self.error(
                "E0327",
                format!(
                    "GPU resource `{}` references unknown struct `{element_name}`",
                    resource.name
                ),
                span,
                "declare a #[repr(C)] struct or fix the element name",
            );
            return;
        };
        let is_struct = self
            .resolution
            .def(def)
            .is_some_and(|item| item.kind() == DefKind::StructType);
        if !is_struct {
            self.error(
                "E0327",
                format!(
                    "GPU resource `{}` element `{element_name}` is not a struct",
                    resource.name
                ),
                span,
                "use a #[repr(C)] struct as the element type",
            );
            return;
        }
        let issues = validate_gpu_struct(&self.layouts, self.resolution, def, span);
        for issue in issues {
            self.error(issue.code, issue.message, issue.span, issue.help);
        }
    }
}

fn property_expr<'a>(statements: &'a [Stmt], target_name: &str) -> Option<(&'a Expr, ByteSpan)> {
    for statement in statements {
        let StmtKind::Expr(expr) = &statement.kind else {
            continue;
        };
        let ExprKind::Assign {
            target,
            op: AssignOp::Assign,
            value,
        } = &expr.kind
        else {
            continue;
        };
        if let ExprKind::Identifier(name) = &target.kind
            && name == target_name
        {
            return Some((value.as_ref(), value.span));
        }
    }
    None
}

fn property_ident<'a>(statements: &'a [Stmt], target_name: &str) -> Option<(&'a str, ByteSpan)> {
    let (expr, span) = property_expr(statements, target_name)?;
    if let ExprKind::Identifier(name) = &expr.kind {
        Some((name.as_str(), span))
    } else {
        None
    }
}
