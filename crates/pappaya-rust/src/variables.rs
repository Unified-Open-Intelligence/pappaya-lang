use pappaya_check::resolved::{
    Arg, Block, Expr, ExprKind, Function, LocalId, Pattern, Place, Step, Stmt,
};

pub fn numbered(function: &Function) -> Function {
    let mut numbered = function.clone();
    let mut numbering = Numbering {
        live: (0..function.params).collect(),
        next: function.params,
    };
    numbering.block(&mut numbered.body);
    numbered
}

struct Numbering {
    live: Vec<usize>,
    next: usize,
}

impl Numbering {
    fn bind(&mut self, local: &mut LocalId) {
        self.live.truncate(local.0);
        self.live.push(self.next);
        *local = LocalId(self.next);
        self.next += 1;
    }

    fn read(&self, local: &mut LocalId) {
        *local = LocalId(self.live[local.0]);
    }

    fn block(&mut self, block: &mut Block) {
        for statement in &mut block.statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &mut Stmt) {
        match statement {
            Stmt::Let { local, value } => {
                self.expr(value);
                self.bind(local);
            }
            Stmt::Assign { target, value } => {
                self.place(target);
                self.expr(value);
            }
            Stmt::Return { value, .. } => {
                if let Some(value) = value {
                    self.expr(value);
                }
            }
            Stmt::If {
                arms, otherwise, ..
            } => {
                for (condition, body) in arms {
                    self.expr(condition);
                    self.block(body);
                }
                self.block(otherwise);
            }
            Stmt::While { condition, body } => {
                self.expr(condition);
                self.block(body);
            }
            Stmt::For { item, list, body } => {
                self.expr(list);
                self.bind(item);
                self.block(body);
            }
            Stmt::Match { scrutinee, cases } => {
                self.expr(scrutinee);
                for case in cases {
                    self.pattern(&mut case.pattern);
                    self.block(&mut case.body);
                }
            }
            Stmt::Expr(expr) => self.expr(expr),
        }
    }

    fn pattern(&mut self, pattern: &mut Pattern) {
        match pattern {
            Pattern::Wrapped { bind, .. } => {
                if let Some(local) = bind {
                    self.bind(local);
                }
            }
            Pattern::Variant { binds, .. } => {
                for local in binds.iter_mut().flatten() {
                    self.bind(local);
                }
            }
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::None => {}
        }
    }

    fn place(&mut self, place: &mut Place) {
        self.read(&mut place.root);
        for step in &mut place.steps {
            if let Step::Index(index) = step {
                self.expr(index);
            }
        }
    }

    fn expr(&mut self, expr: &mut Expr) {
        match &mut expr.kind {
            ExprKind::Local(local) => self.read(local),
            ExprKind::Negate(_, inner)
            | ExprKind::Not(inner)
            | ExprKind::Try(inner)
            | ExprKind::Wrapped { value: inner, .. }
            | ExprKind::Field { record: inner, .. } => self.expr(inner),
            ExprKind::Binary { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::Index { list, index } => {
                self.expr(list);
                self.expr(index);
            }
            ExprKind::Call { args, .. } => {
                for arg in args {
                    match arg {
                        Arg::Value(value) => self.expr(value),
                        Arg::Inout(place) => self.place(place),
                    }
                }
            }
            ExprKind::Record { fields, .. } => {
                for (_, value) in fields {
                    self.expr(value);
                }
            }
            ExprKind::Variant { values, .. } | ExprKind::List(values) => {
                for value in values {
                    self.expr(value);
                }
            }
            ExprKind::Literal(_) | ExprKind::None => {}
        }
    }
}
