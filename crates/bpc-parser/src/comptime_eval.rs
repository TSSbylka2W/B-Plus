use super::comptime_ops::{binary, parse_int, unary};
use crate::ast::{
    AssignOp, Block, Expr, ExprKind, ForCStmt, ForRangeStmt, Literal, Stmt, StmtKind,
};
use std::collections::BTreeMap;

#[derive(Clone)]
pub struct FnDef {
    pub params: Vec<String>,
    pub body: Block,
}

pub type Fns = BTreeMap<String, FnDef>;

#[derive(Clone, Copy)]
enum Outcome {
    Value(i128),
    Return(i128),
    Break,
    Continue,
}

pub struct Evaluator<'a> {
    fns: &'a Fns,
    fuel: usize,
}

impl<'a> Evaluator<'a> {
    pub const fn new(fns: &'a Fns) -> Self {
        Self { fns, fuel: 100_000 }
    }

    pub fn call(&mut self, name: &str, args: &[i128]) -> Option<i128> {
        let def = self.fns.get(name)?.clone();
        if def.params.len() != args.len() {
            return None;
        }
        let mut env = BTreeMap::new();
        for (param, value) in def.params.iter().zip(args) {
            env.insert(param.clone(), *value);
        }
        match self.block(&def.body, &mut env).ok()? {
            Outcome::Value(value) | Outcome::Return(value) => Some(value),
            Outcome::Break | Outcome::Continue => None,
        }
    }

    pub fn const_value(&mut self, expr: &Expr) -> Option<i128> {
        let mut env = BTreeMap::new();
        self.value(expr, &mut env).ok()
    }

    fn tick(&mut self) -> Result<(), ()> {
        self.fuel = self.fuel.checked_sub(1).ok_or(())?;
        Ok(())
    }

    fn block(&mut self, block: &Block, env: &mut BTreeMap<String, i128>) -> Result<Outcome, ()> {
        for statement in &block.statements {
            match self.stmt(statement, env)? {
                Outcome::Value(_) => {}
                other => return Ok(other),
            }
        }
        Ok(Outcome::Value(0))
    }

    fn stmt(&mut self, statement: &Stmt, env: &mut BTreeMap<String, i128>) -> Result<Outcome, ()> {
        self.tick()?;
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                let value = match &let_stmt.init {
                    Some(init) => self.value(init, env)?,
                    None => 0,
                };
                env.insert(let_stmt.name.clone(), value);
                Ok(Outcome::Value(value))
            }
            StmtKind::Expr(expr) => self.eval(expr, env),
            StmtKind::ForRange(range) => self.for_range(range, env),
            StmtKind::ForC(for_c) => self.for_c(for_c, env),
            StmtKind::While { condition, body } => self.while_loop(condition, body, env),
            StmtKind::Loop(body) => self.loop_block(body, env),
        }
    }

    fn value(&mut self, expr: &Expr, env: &mut BTreeMap<String, i128>) -> Result<i128, ()> {
        match self.eval(expr, env)? {
            Outcome::Value(value) => Ok(value),
            _ => Err(()),
        }
    }

    fn eval(&mut self, expr: &Expr, env: &mut BTreeMap<String, i128>) -> Result<Outcome, ()> {
        self.tick()?;
        let outcome = match &expr.kind {
            ExprKind::Literal(Literal::Int(text)) => Outcome::Value(parse_int(text).ok_or(())?),
            ExprKind::Literal(Literal::Bool(value)) => Outcome::Value(i128::from(*value)),
            ExprKind::Identifier(name) => Outcome::Value(env.get(name).copied().ok_or(())?),
            ExprKind::Paren(inner) => self.eval(inner, env)?,
            ExprKind::Binary { op, left, right } => {
                let a = self.value(left, env)?;
                let b = self.value(right, env)?;
                Outcome::Value(binary(*op, a, b).ok_or(())?)
            }
            ExprKind::Unary { op, operand } => {
                let value = self.value(operand, env)?;
                Outcome::Value(unary(*op, value).ok_or(())?)
            }
            ExprKind::Call { callee, args } => self.call_expr(callee, args, env)?,
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => self.if_expr(condition, then_branch, else_branch.as_deref(), env)?,
            ExprKind::Block(block) => self.block(block, env)?,
            ExprKind::Return(inner) => {
                let value = match inner.as_deref() {
                    Some(expr) => self.value(expr, env)?,
                    None => 0,
                };
                Outcome::Return(value)
            }
            ExprKind::Break => Outcome::Break,
            ExprKind::Continue => Outcome::Continue,
            ExprKind::Assign { target, op, value } => self.assign(target, *op, value, env)?,
            ExprKind::Cast { operand, .. } => self.eval(operand, env)?,
            _ => return Err(()),
        };
        Ok(outcome)
    }

    fn call_expr(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        env: &mut BTreeMap<String, i128>,
    ) -> Result<Outcome, ()> {
        let ExprKind::Identifier(name) = &callee.kind else {
            return Err(());
        };
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            values.push(self.value(arg, env)?);
        }
        Ok(Outcome::Value(self.call(name, &values).ok_or(())?))
    }

    fn if_expr(
        &mut self,
        condition: &Expr,
        then_branch: &Block,
        else_branch: Option<&Expr>,
        env: &mut BTreeMap<String, i128>,
    ) -> Result<Outcome, ()> {
        if self.value(condition, env)? != 0 {
            return self.block(then_branch, env);
        }
        else_branch.map_or(Ok(Outcome::Value(0)), |branch| self.eval(branch, env))
    }

    fn assign(
        &mut self,
        target: &Expr,
        op: AssignOp,
        value: &Expr,
        env: &mut BTreeMap<String, i128>,
    ) -> Result<Outcome, ()> {
        let ExprKind::Identifier(name) = &target.kind else {
            return Err(());
        };
        let right = self.value(value, env)?;
        let current = env.get(name).copied();
        let result = match op {
            AssignOp::Assign => right,
            AssignOp::AddAssign => current.ok_or(())?.checked_add(right).ok_or(())?,
            AssignOp::SubtractAssign => current.ok_or(())?.checked_sub(right).ok_or(())?,
            AssignOp::MultiplyAssign => current.ok_or(())?.checked_mul(right).ok_or(())?,
            _ => return Err(()),
        };
        env.insert(name.clone(), result);
        Ok(Outcome::Value(result))
    }

    fn for_range(
        &mut self,
        range: &ForRangeStmt,
        env: &mut BTreeMap<String, i128>,
    ) -> Result<Outcome, ()> {
        let start = self.value(&range.start, env)?;
        let end = self.value(&range.end, env)?;
        let mut current = start;
        loop {
            let keep = if range.inclusive {
                current <= end
            } else {
                current < end
            };
            if !keep {
                return Ok(Outcome::Value(0));
            }
            env.insert(range.name.clone(), current);
            match self.block(&range.body, env)? {
                Outcome::Return(value) => return Ok(Outcome::Return(value)),
                Outcome::Break => return Ok(Outcome::Value(0)),
                Outcome::Continue | Outcome::Value(_) => {}
            }
            current = current.checked_add(1).ok_or(())?;
        }
    }

    fn for_c(&mut self, for_c: &ForCStmt, env: &mut BTreeMap<String, i128>) -> Result<Outcome, ()> {
        self.stmt(&for_c.init, env)?;
        loop {
            if self.value(&for_c.condition, env)? == 0 {
                return Ok(Outcome::Value(0));
            }
            match self.block(&for_c.body, env)? {
                Outcome::Return(value) => return Ok(Outcome::Return(value)),
                Outcome::Break => return Ok(Outcome::Value(0)),
                Outcome::Continue | Outcome::Value(_) => {}
            }
            self.stmt(&for_c.step, env)?;
        }
    }

    fn while_loop(
        &mut self,
        condition: &Expr,
        body: &Block,
        env: &mut BTreeMap<String, i128>,
    ) -> Result<Outcome, ()> {
        while self.value(condition, env)? != 0 {
            match self.block(body, env)? {
                Outcome::Return(value) => return Ok(Outcome::Return(value)),
                Outcome::Break => return Ok(Outcome::Value(0)),
                Outcome::Continue | Outcome::Value(_) => {}
            }
        }
        Ok(Outcome::Value(0))
    }

    fn loop_block(
        &mut self,
        body: &Block,
        env: &mut BTreeMap<String, i128>,
    ) -> Result<Outcome, ()> {
        loop {
            match self.block(body, env)? {
                Outcome::Return(value) => return Ok(Outcome::Return(value)),
                Outcome::Break => return Ok(Outcome::Value(0)),
                Outcome::Continue | Outcome::Value(_) => {}
            }
        }
    }
}
