use std::collections::HashSet;

use pappaya_diag::{Code, Span};
use pappaya_syntax::ast::{Case, Expr, Ident, Lit, NONE, Pattern, Wrapper};

use crate::body::Checker;
use crate::env::Binding;
use crate::expected::Expected;
use crate::rejected::{Lowered, Rejected, both};
use crate::resolved;
use crate::returns::always_returns;
use crate::types::{Declared, Ty};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Covered {
    Bool(bool),
    None,
    Wrapped(Wrapper),
    Option(usize),
}

enum Covers {
    Everything,
    One(Covered),
    Nothing,
}

enum Shape<'p> {
    Wildcard,
    Literal(Lit),
    None,
    Wrapped {
        wrapper: Wrapper,
        bind: Option<(&'p Ident, Ty)>,
    },
    Variant {
        declared: Declared,
        option: usize,
        binds: Vec<Option<(&'p Ident, Ty)>>,
    },
    Unfit {
        binds: Vec<&'p Ident>,
        rejected: Rejected,
    },
}

struct CaseShape<'p> {
    shape: Shape<'p>,
    covers: Covers,
}

fn unfit(binds: Vec<&Ident>, rejected: Rejected, covers: Covers) -> CaseShape<'_> {
    CaseShape {
        shape: Shape::Unfit { binds, rejected },
        covers,
    }
}

fn wrapper_family(wrapper: Wrapper) -> &'static str {
    match wrapper {
        Wrapper::Some => "an Option",
        Wrapper::Ok | Wrapper::Err => "a Result",
    }
}

impl Checker<'_> {
    pub(crate) fn check_match(
        &mut self,
        scrutinee: &Expr,
        cases: &[Case],
        span: Span,
    ) -> Lowered<resolved::Stmt> {
        let matched = self.infer(scrutinee, Expected::Free);
        let mut covered = HashSet::new();
        let mut everything = false;
        let mut lowered_cases = Vec::with_capacity(cases.len());
        self.branches(cases.iter().collect(), |checker, case| {
            let CaseShape { shape, covers } = checker.case_shape(&case.pattern, &matched.ty);
            match covers {
                Covers::Everything => everything = true,
                Covers::One(case) => {
                    covered.insert(case);
                }
                Covers::Nothing => {}
            }
            checker.locals.push_scope();
            let first_slot = checker.locals.next_slot();
            let pattern = checker.bind_shape(shape);
            let locals = first_slot..checker.locals.next_slot();
            let body = checker.block(&case.body);
            checker.locals.pop_scope();
            lowered_cases.push(both(pattern, body).map(|(pattern, body)| resolved::Case {
                pattern,
                locals,
                body,
                span: case.span,
            }));
            !always_returns(&case.body)
        });
        if !everything {
            self.check_coverage(&matched.ty, &covered, span);
        }
        let cases: Lowered<Vec<resolved::Case>> = lowered_cases.into_iter().collect();
        let (scrutinee, cases) = both(matched.expr, cases)?;
        Ok(resolved::Stmt::Match { scrutinee, cases })
    }

    fn bind(&mut self, bind: Option<(&Ident, Ty)>) -> Lowered<Option<resolved::LocalId>> {
        bind.map(|(name, ty)| self.declare(name, ty, Binding::CaseValue))
            .transpose()
    }

    fn bind_shape(&mut self, shape: Shape<'_>) -> Lowered<resolved::Pattern> {
        match shape {
            Shape::Wildcard => Ok(resolved::Pattern::Wildcard),
            Shape::Literal(literal) => Ok(resolved::Pattern::Literal(literal)),
            Shape::None => Ok(resolved::Pattern::None),
            Shape::Wrapped { wrapper, bind } => {
                let bind = self.bind(bind)?;
                Ok(resolved::Pattern::Wrapped { wrapper, bind })
            }
            Shape::Variant {
                declared,
                option,
                binds,
            } => {
                let binds: Vec<Lowered<Option<resolved::LocalId>>> =
                    binds.into_iter().map(|bind| self.bind(bind)).collect();
                let binds = binds.into_iter().collect::<Lowered<_>>()?;
                Ok(resolved::Pattern::Variant {
                    declared,
                    option,
                    binds,
                })
            }
            Shape::Unfit { binds, rejected } => {
                for name in binds {
                    self.declare(name, Ty::Unknown, Binding::CaseValue).ok();
                }
                Err(rejected)
            }
        }
    }

    fn check_coverage(&mut self, matched: &Ty, covered: &HashSet<Covered>, span: Span) {
        let globals = self.globals;
        let named = |case: Covered, label: &str| (case, format!("`{label}`"));
        let required: Vec<(Covered, String)> = match matched {
            Ty::Bool => vec![
                named(Covered::Bool(true), "true"),
                named(Covered::Bool(false), "false"),
            ],
            Ty::Option(_) => vec![
                named(Covered::Wrapped(Wrapper::Some), Wrapper::Some.name()),
                named(Covered::None, NONE),
            ],
            Ty::Result(_, _) => vec![
                named(Covered::Wrapped(Wrapper::Ok), Wrapper::Ok.name()),
                named(Covered::Wrapped(Wrapper::Err), Wrapper::Err.name()),
            ],
            Ty::Choice(declared) => globals
                .choice(declared)
                .nameable_options()
                .map(|(position, option)| {
                    let name = declared.name();
                    named(Covered::Option(position), &format!("{name}.{option}"))
                })
                .collect(),
            Ty::Unknown => return,
            other => {
                self.error(
                    Code::UncoveredCase,
                    span,
                    format!("a match on {other} needs a catch-all `_` case"),
                );
                return;
            }
        };
        let missing: Vec<String> = required
            .into_iter()
            .filter(|(case, _)| !covered.contains(case))
            .map(|(_, label)| label)
            .collect();
        if !missing.is_empty() {
            self.error(
                Code::UncoveredCase,
                span,
                format!(
                    "this match does not cover {}; add the missing case(s) or a `_` case",
                    missing.join(", ")
                ),
            );
        }
    }

    fn case_shape<'p>(&mut self, pattern: &'p Pattern, matched: &Ty) -> CaseShape<'p> {
        match pattern {
            Pattern::Wildcard(_) => CaseShape {
                shape: Shape::Wildcard,
                covers: Covers::Everything,
            },
            Pattern::Literal(literal, span) => self.literal_case(literal, *span, matched),
            Pattern::None(span) => self.none_case(*span, matched),
            Pattern::Wrapped {
                wrapper,
                bind,
                span,
            } => self.wrapped_case(*wrapper, bind.as_ref(), *span, matched),
            Pattern::Variant {
                choice,
                option,
                binds,
                span,
            } => self.choice_case(choice, option, binds, *span, matched),
        }
    }

    fn literal_case<'p>(&mut self, literal: &Lit, span: Span, matched: &Ty) -> CaseShape<'p> {
        let found = Ty::of_literal(literal);
        if !found.fits(matched) {
            self.error(
                Code::PatternMismatch,
                span,
                format!("this pattern is a {found}, but the matched value is {matched}"),
            );
        }
        let covers = match literal {
            Lit::Bool(value) => Covers::One(Covered::Bool(*value)),
            Lit::Int(_) | Lit::Float(_) | Lit::Str(_) | Lit::Unit => Covers::Nothing,
        };
        CaseShape {
            shape: Shape::Literal(literal.clone()),
            covers,
        }
    }

    fn none_case<'p>(&mut self, span: Span, matched: &Ty) -> CaseShape<'p> {
        if let Ty::Option(_) | Ty::Unknown = matched {
            return CaseShape {
                shape: Shape::None,
                covers: Covers::One(Covered::None),
            };
        }
        let rejected = self.error(
            Code::PatternMismatch,
            span,
            format!("`None` matches an Option, but the matched value is {matched}"),
        );
        unfit(Vec::new(), rejected, Covers::Nothing)
    }

    fn wrapped_case<'p>(
        &mut self,
        wrapper: Wrapper,
        bind: Option<&'p Ident>,
        span: Span,
        matched: &Ty,
    ) -> CaseShape<'p> {
        let carried = match (wrapper, matched) {
            (Wrapper::Some, Ty::Option(value))
            | (Wrapper::Ok, Ty::Result(value, _))
            | (Wrapper::Err, Ty::Result(_, value)) => Some(value.as_ref().clone()),
            (_, Ty::Unknown) => Some(Ty::Unknown),
            _ => None,
        };
        let Some(carried) = carried else {
            let rejected = self.error(
                Code::PatternMismatch,
                span,
                format!(
                    "`{}` matches {}, but the matched value is {matched}",
                    wrapper.name(),
                    wrapper_family(wrapper)
                ),
            );
            return unfit(bind.into_iter().collect(), rejected, Covers::Nothing);
        };
        CaseShape {
            shape: Shape::Wrapped {
                wrapper,
                bind: bind.map(|name| (name, carried)),
            },
            covers: Covers::One(Covered::Wrapped(wrapper)),
        }
    }

    fn choice_case<'p>(
        &mut self,
        choice: &Ident,
        option: &Ident,
        binds: &'p [Option<Ident>],
        span: Span,
        matched: &Ty,
    ) -> CaseShape<'p> {
        let globals = self.globals;
        let named: Vec<&Ident> = binds.iter().flatten().collect();
        let Some((declared, definition)) = globals.choice_named(&choice.text) else {
            let rejected = self.error(
                Code::UnknownType,
                choice.span,
                format!("unknown choice `{}`", choice.text),
            );
            return unfit(named, rejected, Covers::Nothing);
        };
        match matched {
            Ty::Choice(found) if found == declared => {}
            Ty::Unknown => {}
            other => {
                let rejected = self.error(
                    Code::PatternMismatch,
                    span,
                    format!(
                        "this pattern is an option of `{}`, but the matched value is {other}",
                        choice.text
                    ),
                );
                return unfit(named, rejected, Covers::Nothing);
            }
        }
        let Some((position, payload)) = definition.option(&option.text) else {
            let rejected = self.error(
                Code::UnknownOption,
                option.span,
                format!("choice `{}` has no option `{}`", choice.text, option.text),
            );
            return unfit(named, rejected, Covers::Nothing);
        };
        let covers = Covers::One(Covered::Option(position));
        if payload.len() != binds.len() {
            let rejected = self.error(
                Code::WrongOptionValueCount,
                span,
                format!(
                    "`{}.{}` carries {} value(s), but this pattern names {}",
                    choice.text,
                    option.text,
                    payload.len(),
                    binds.len()
                ),
            );
            return unfit(named, rejected, covers);
        }
        let binds = binds
            .iter()
            .zip(payload)
            .map(|(bind, ty)| bind.as_ref().map(|name| (name, ty.clone())))
            .collect();
        CaseShape {
            shape: Shape::Variant {
                declared: declared.clone(),
                option: position,
                binds,
            },
            covers,
        }
    }
}
