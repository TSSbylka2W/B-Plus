use super::ByteSpan;
pub fn each_function(
    program: &bpc_parser::ast::Program,
    visit: &mut impl FnMut(&bpc_parser::ast::FunctionItem, ByteSpan),
) {
    for item in program.items() {
        match &item.kind {
            bpc_parser::ast::ItemKind::Function(function) => visit(function, item.span),
            bpc_parser::ast::ItemKind::Impl(implementation) => {
                for method in &implementation.methods {
                    visit(method, item.span);
                }
            }
            _ => {}
        }
    }
}
