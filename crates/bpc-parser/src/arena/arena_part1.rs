use super::{
    Arena, BTreeMap, Block, LetKeyword, LetStmt, OFFSET_PREFIX, Rewriter, Stmt, StmtKind, TypeExpr,
    arena_capacity, is_arena_new, rewrite_ty,
};
impl Rewriter {
    pub(crate) fn block(&mut self, block: &Block, env: &BTreeMap<String, Arena>) -> Block {
        Block {
            statements: self.statements(&block.statements, env),
            span: block.span,
        }
    }

    pub(crate) fn statements(
        &mut self,
        statements: &[Stmt],
        env: &BTreeMap<String, Arena>,
    ) -> Vec<Stmt> {
        let mut env = env.clone();
        let mut output = Vec::new();
        for statement in statements {
            output.extend(self.statement(statement, &mut env));
        }
        output
    }

    pub(crate) fn statement(
        &mut self,
        statement: &Stmt,
        env: &mut BTreeMap<String, Arena>,
    ) -> Vec<Stmt> {
        let mut statement = statement.clone();
        match &mut statement.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(capacity) = let_stmt.ty.as_ref().and_then(arena_capacity) {
                    let offset = format!("{OFFSET_PREFIX}{capacity}_{}", let_stmt.name);
                    let original_span = statement.span;
                    let name = let_stmt.name.clone();
                    let mut arena_let = let_stmt.clone();
                    arena_let.keyword = LetKeyword::Var;
                    arena_let.mutable = true;
                    arena_let.ty = Some(TypeExpr::Array {
                        length: Some(capacity.to_string()),
                        element: Box::new(TypeExpr::Named("u8".to_owned())),
                    });
                    if let Some(init) = &arena_let.init {
                        if is_arena_new(init) {
                            arena_let.init = None;
                        } else {
                            arena_let.init = Some(self.expr(init, env));
                        }
                    }
                    env.insert(
                        name,
                        Arena {
                            offset: offset.clone(),
                            capacity,
                        },
                    );
                    let first = Stmt::new(StmtKind::Let(arena_let), original_span);
                    let init = Some(self.int(0));
                    let offset_span = self.span();
                    let offset_let = LetStmt {
                        keyword: LetKeyword::Var,
                        keyword_span: offset_span,
                        mutable: true,
                        name: offset,
                        ty: Some(TypeExpr::Named("i64".to_owned())),
                        init,
                    };
                    let second = Stmt::new(StmtKind::Let(offset_let), offset_span);
                    return vec![first, second];
                }
                if let Some(ty) = &let_stmt.ty {
                    let mapped = rewrite_ty(ty);
                    let_stmt.ty = Some(mapped);
                }
                if let Some(init) = &let_stmt.init {
                    let rewritten = self.expr(init, env);
                    let_stmt.init = Some(rewritten);
                }
            }
            StmtKind::Expr(expr) => *expr = self.expr(expr, env),
            StmtKind::ForRange(for_range) => self.for_range(for_range, env),
            StmtKind::ForC(for_c) => self.for_c(for_c, env),
            StmtKind::While { condition, body } => {
                *condition = self.expr(condition, env);
                *body = self.block(body, env);
            }
            StmtKind::Loop(body) => *body = self.block(body, env),
        }
        vec![statement]
    }
}
