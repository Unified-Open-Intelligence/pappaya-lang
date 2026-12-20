use std::collections::HashMap;

use pappaya_check::resolved::{
    Arg, Block, Builtin, Callee, Case, Expr, ExprKind, Function, LocalId, Operation, Pattern,
    Place, Program, Step, Stmt, Ty, Wrapper,
};

use crate::types::Types;

pub struct Settled<'f> {
    types: HashMap<*const Expr, Ty>,
    function: &'f Function,
}

impl<'f> Settled<'f> {
    pub fn each(program: &Program, functions: &'f [Function]) -> Vec<Settled<'f>> {
        functions
            .iter()
            .map(|function| Settled::of(program, function))
            .collect()
    }

    fn of(program: &Program, function: &'f Function) -> Settled<'f> {
        let mut settler = Settler {
            program,
            function,
            types: HashMap::new(),
        };
        settler.block(&function.body);
        Settled {
            types: settler.types,
            function,
        }
    }

    pub fn function(&self) -> &'f Function {
        self.function
    }

    pub fn slot(&self, local: LocalId) -> &'f Ty {
        &self.function.variables[local.0].ty
    }

    pub fn widest(&self) -> usize {
        self.types
            .values()
            .chain(self.function.variables.iter().map(|variable| &variable.ty))
            .chain([&self.function.ret])
            .map(Types::size)
            .max()
            .unwrap_or(0)
    }

    pub fn ty<'e>(&'e self, expr: &'e Expr) -> &'e Ty {
        self.types
            .get(&std::ptr::from_ref(expr))
            .unwrap_or(&expr.ty)
    }
}

struct Settler<'p> {
    program: &'p Program,
    function: &'p Function,
    types: HashMap<*const Expr, Ty>,
}

fn item_of(ty: &Ty) -> Ty {
    match ty {
        Ty::List(item) => (**item).clone(),
        _ => Ty::Unknown,
    }
}

fn wrapped(wrapper: Wrapper, around: &Ty, carried: Ty) -> Option<Ty> {
    match (wrapper, around) {
        (Wrapper::Some, _) => Some(Ty::option(carried)),
        (Wrapper::Ok, Ty::Result(_, err)) => Some(Ty::result(carried, (**err).clone())),
        (Wrapper::Err, Ty::Result(ok, _)) => Some(Ty::result((**ok).clone(), carried)),
        _ => None,
    }
}

fn synthesized(expr: &Expr) -> Ty {
    match &expr.kind {
        ExprKind::List(items) => items.iter().fold(expr.ty.clone(), |ty, item| {
            ty.fill(&Ty::list(synthesized(item)))
        }),
        ExprKind::Wrapped { wrapper, value } => {
            let made = wrapped(*wrapper, &expr.ty, synthesized(value)).unwrap_or(Ty::Unknown);
            expr.ty.fill(&made)
        }
        ExprKind::Try(inner) => match synthesized(inner) {
            Ty::Result(ok, _) => expr.ty.fill(&ok),
            _ => expr.ty.clone(),
        },
        _ => expr.ty.clone(),
    }
}

impl Settler<'_> {
    fn block(&mut self, block: &Block) {
        #[cfg(test)]
        if std::ptr::eq(block, &self.function.body) {
            tally::root_entered(&self.function.name);
        }
        for statement in block {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &Stmt) {
        match statement {
            Stmt::Let { local, value } => {
                let slot = self.slot(*local);
                self.expr(value, Some(&slot));
            }
            Stmt::Assign { target, value } => {
                let place = self.place(target);
                self.expr(value, Some(&place));
            }
            Stmt::Return { value, .. } => {
                if let Some(value) = value {
                    let function = self.function;
                    self.expr(value, Some(&function.ret));
                }
            }
            Stmt::If {
                arms, otherwise, ..
            } => {
                for (condition, body) in arms {
                    self.expr(condition, Some(&Ty::Bool));
                    self.block(body);
                }
                self.block(otherwise);
            }
            Stmt::While { condition, body } => {
                self.expr(condition, Some(&Ty::Bool));
                self.block(body);
            }
            Stmt::For { item, list, body } => {
                let slot = Ty::list(self.slot(*item));
                self.arriving(list, &slot);
                self.block(body);
            }
            Stmt::Match { scrutinee, cases } => {
                let matched = self.matched(cases);
                self.arriving(scrutinee, &matched);
                for case in cases {
                    self.block(&case.body);
                }
            }
            Stmt::Expr(expr) => {
                self.expr(expr, None);
            }
        }
    }

    fn matched(&self, cases: &[Case]) -> Ty {
        cases
            .iter()
            .fold(Ty::Unknown, |matched, case| match &case.pattern {
                Pattern::Wrapped {
                    wrapper,
                    bind: Some(local),
                } => {
                    let carried = self.slot(*local);
                    matched.fill(&match wrapper {
                        Wrapper::Some => Ty::option(carried),
                        Wrapper::Ok => Ty::result(carried, Ty::Unknown),
                        Wrapper::Err => Ty::result(Ty::Unknown, carried),
                    })
                }
                _ => matched,
            })
    }

    fn arriving(&mut self, expr: &Expr, expected: &Ty) {
        let arrives = synthesized(expr) != Ty::Unknown;
        self.expr(expr, arrives.then_some(expected));
    }

    fn slot(&self, local: LocalId) -> Ty {
        self.function.variables[local.0].ty.clone()
    }

    fn joined(&mut self, values: &[&Expr], expected: &Ty) -> Ty {
        let made = values.iter().fold(expected.clone(), |made, value| {
            made.fill(&self.expr(value, Some(expected)))
        });
        if made != *expected {
            for value in values {
                self.expr(value, Some(&made));
            }
        }
        made
    }

    fn place(&mut self, place: &Place) -> Ty {
        let mut ty = self.slot(place.root);
        for step in &place.steps {
            ty = match step {
                Step::Field(declared, field) => self.program.record(declared).types[*field].clone(),
                Step::Index(index) => {
                    self.expr(index, Some(&Ty::Int));
                    item_of(&ty)
                }
            };
        }
        ty
    }

    fn expr(&mut self, expr: &Expr, expected: Option<&Ty>) -> Ty {
        let mut ty = synthesized(expr);
        if let Some(expected) = expected {
            ty = ty.fill(expected);
        }
        let ty = self.children(expr, ty);
        self.types.insert(std::ptr::from_ref(expr), ty.clone());
        ty
    }

    fn children(&mut self, expr: &Expr, ty: Ty) -> Ty {
        match &expr.kind {
            ExprKind::Local(local) => ty.fill(&self.slot(*local)),
            ExprKind::Literal(_) | ExprKind::None => ty,
            ExprKind::Negate(_, inner) | ExprKind::Not(inner) => {
                self.expr(inner, Some(&ty));
                ty
            }
            ExprKind::Binary {
                operation,
                left,
                right,
            } => {
                let shared = match operation {
                    Operation::Compare(..) | Operation::Equality(_) => {
                        synthesized(left).fill(&synthesized(right))
                    }
                    Operation::IntArith(_) => Ty::Int,
                    Operation::FloatArith(_) => Ty::Float,
                    Operation::Concat => Ty::Str,
                    Operation::Logic(_) => Ty::Bool,
                };
                self.joined(&[left, right], &shared);
                ty
            }
            ExprKind::Field { record, .. } => {
                self.expr(record, None);
                ty
            }
            ExprKind::Index { list, index } => {
                self.expr(index, Some(&Ty::Int));
                let list = self.expr(list, Some(&Ty::list(ty.clone())));
                ty.fill(&item_of(&list))
            }
            ExprKind::Try(inner) => {
                let err = match &self.function.ret {
                    Ty::Result(_, err) => (**err).clone(),
                    _ => Ty::Unknown,
                };
                match self.expr(inner, Some(&Ty::result(ty.clone(), err))) {
                    Ty::Result(ok, _) => ty.fill(&ok),
                    _ => ty,
                }
            }
            ExprKind::Call { callee, args } => {
                let values = self.call(*callee, args, &ty);
                match (callee, values.first()) {
                    (Callee::Builtin(Builtin::Get), Some(list)) => {
                        ty.fill(&Ty::option(item_of(list)))
                    }
                    _ => ty,
                }
            }
            ExprKind::Record {
                declared, fields, ..
            } => {
                let types = &self.program.record(declared).types;
                for (field, value) in fields {
                    self.expr(value, Some(&types[*field]));
                }
                ty
            }
            ExprKind::Variant {
                declared,
                option,
                values,
                ..
            } => {
                let payloads = &self.program.choice(declared).payloads[*option];
                for (value, wanted) in values.iter().zip(payloads) {
                    self.expr(value, Some(wanted));
                }
                ty
            }
            ExprKind::Wrapped { wrapper, value } => {
                let wanted = match (wrapper, &ty) {
                    (Wrapper::Some, Ty::Option(inner)) => (**inner).clone(),
                    (Wrapper::Ok, Ty::Result(ok, _)) => (**ok).clone(),
                    (Wrapper::Err, Ty::Result(_, err)) => (**err).clone(),
                    _ => Ty::Unknown,
                };
                let carried = self.expr(value, Some(&wanted));
                wrapped(*wrapper, &ty, carried).unwrap_or(ty)
            }
            ExprKind::List(items) => {
                let items: Vec<&Expr> = items.iter().collect();
                Ty::list(self.joined(&items, &item_of(&ty)))
            }
        }
    }

    fn call(&mut self, callee: Callee, args: &[Arg], ty: &Ty) -> Vec<Ty> {
        let places: Vec<Ty> = args
            .iter()
            .filter_map(|arg| match arg {
                Arg::Inout(place) => Some(self.place(place)),
                Arg::Value(_) => None,
            })
            .collect();
        let wanted: Vec<Option<Ty>> = match callee {
            Callee::Function(id) => {
                let function = self.program.function(id);
                function.variables[..function.params]
                    .iter()
                    .map(|variable| Some(variable.ty.clone()))
                    .collect()
            }
            Callee::Builtin(Builtin::Get) => match ty {
                Ty::Option(item) => vec![Some(Ty::list((**item).clone())), Some(Ty::Int)],
                _ => Vec::new(),
            },
            Callee::Builtin(Builtin::Push) => match places.first() {
                Some(list) => vec![None, Some(item_of(list))],
                None => Vec::new(),
            },
            Callee::Builtin(_) => Vec::new(),
        };
        args.iter()
            .enumerate()
            .filter_map(|(position, arg)| match arg {
                Arg::Value(value) => {
                    let expected = wanted.get(position).cloned().flatten();
                    Some(self.expr(value, expected.as_ref()))
                }
                Arg::Inout(_) => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod tally {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    thread_local! {
        static ROOTS_ENTERED: RefCell<BTreeMap<String, usize>> = const { RefCell::new(BTreeMap::new()) };
    }

    pub(super) fn root_entered(function: &str) {
        ROOTS_ENTERED.with_borrow_mut(|entered| {
            *entered.entry(function.to_string()).or_default() += 1;
        });
    }

    pub(super) fn counted<T>(work: impl FnOnce() -> T) -> (T, BTreeMap<String, usize>) {
        ROOTS_ENTERED.with_borrow_mut(BTreeMap::clear);
        let done = work();
        (done, ROOTS_ENTERED.with_borrow_mut(std::mem::take))
    }
}

#[cfg(test)]
mod tests {
    use pappaya_check::check;
    use pappaya_syntax::parse;

    use super::tally;
    use crate::{Excerpt, lower};

    fn unmeasured(_: u32, line: &str) -> Excerpt {
        Excerpt {
            shown: line.to_string(),
            clusters: Vec::new(),
        }
    }

    #[test]
    fn lowering_enters_each_function_body_once() {
        let source = "function twice(n: Int) -> Int {\n    if n > 0 {\n        return n * 2;\n    }\n    return 0;\n}\n\nfunction main() -> Int {\n    var i = 0;\n    while i < 2 {\n        i = i + 1;\n    }\n    return twice(21 + i);\n}\n";
        let program = check(&parse(source).expect("the program parses")).expect("it checks");
        let (lowered, entered) = tally::counted(|| lower(&program, "two.papx", source, unmeasured));
        assert!(lowered.rust.contains("pub fn twice("), "{}", lowered.rust);
        assert!(lowered.rust.contains("pub fn main("), "{}", lowered.rust);
        let once: Vec<(String, usize)> = vec![("main".to_string(), 1), ("twice".to_string(), 1)];
        assert_eq!(entered.into_iter().collect::<Vec<_>>(), once);
    }
}
