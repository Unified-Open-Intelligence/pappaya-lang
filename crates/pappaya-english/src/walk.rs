use crate::ir::{Cond, Stmt, Val};

pub fn children<'v>(val: &'v Val, vals: &mut Vec<&'v Val>, conds: &mut Vec<&'v Cond>) {
    match val {
        Val::Int(_)
        | Val::Float(_)
        | Val::Text(_)
        | Val::Bool(_)
        | Val::Nothing
        | Val::Local(_)
        | Val::Constant(_)
        | Val::It
        | Val::Arguments
        | Val::NoValue
        | Val::Success(None)
        | Val::EmptyList(_)
        | Val::NextLine
        | Val::RestOfInput => {}
        Val::Option { args, .. }
        | Val::List(args)
        | Val::ResultOf(_, args, _)
        | Val::StoppingResultOf(_, args)
        | Val::OutcomeOf(_, args) => vals.extend(args.iter()),
        Val::AsText(v)
        | Val::ItemsIn(v, _)
        | Val::CharactersIn(v, _)
        | Val::Negative(v)
        | Val::Field(v, _)
        | Val::NumberWritten(v)
        | Val::Some(v)
        | Val::Success(Some(v))
        | Val::Failure(v)
        | Val::SuccessOf(v)
        | Val::Contents(v)
        | Val::OutcomeOfSaying { value: v, .. } => vals.push(v),
        Val::Op(_, a, b, _)
        | Val::Item(a, b)
        | Val::OutcomeOfWriting(a, b)
        | Val::OutcomeOfRenaming(a, b) => vals.extend([a.as_ref(), b.as_ref()]),
        Val::Part(a, b, c) => vals.extend([a.as_ref(), b.as_ref(), c.as_ref()]),
        Val::New { fields, .. } => vals.extend(fields.iter().map(|(_, v)| v)),
        Val::Whether(c) => conds.push(c),
    }
}

pub fn cond_children<'c>(cond: &'c Cond, vals: &mut Vec<&'c Val>, conds: &mut Vec<&'c Cond>) {
    match cond {
        Cond::Compare(_, a, b, _) => vals.extend([a, b]),
        Cond::Adjective(_, v) | Cond::Value(v) => vals.push(v),
        Cond::Test(_, vs) => vals.extend(vs.iter()),
        Cond::Not(c) => conds.push(c),
        Cond::And(a, b, _) | Cond::Or(a, b, _) => conds.extend([a.as_ref(), b.as_ref()]),
        Cond::Lit(_) => {}
    }
}

pub fn stmt_parts(stmt: &Stmt) -> (Vec<&Val>, Vec<&Cond>) {
    let mut vals: Vec<&Val> = Vec::new();
    let mut conds: Vec<&Cond> = Vec::new();
    match stmt {
        Stmt::Let { value, .. }
        | Stmt::WorkOut(value)
        | Stmt::GiveBack { value, .. }
        | Stmt::Say { value, .. } => vals.push(value),
        Stmt::NumberOr { text, fallback, .. } => vals.extend([text, fallback]),
        Stmt::Set { place, value } | Stmt::Add { value, place } => vals.extend([place, value]),
        Stmt::ForEach { list, .. } => vals.push(list),
        Stmt::Count { from, to, .. } => vals.extend([from, to]),
        Stmt::While { cond, .. } => conds.push(cond),
        Stmt::If { arms, .. } => conds.extend(arms.iter().map(|a| &a.cond)),
        Stmt::Depending { value, .. } => vals.push(value),
        Stmt::Call { args, .. } => vals.extend(args.iter()),
        Stmt::ReadFile { file, .. } => vals.push(file),
        Stmt::WriteFile { value, file } => vals.extend([value, file]),
        Stmt::RenameFile { from, to } => vals.extend([from, to]),
        Stmt::Stop
        | Stmt::DoNothing
        | Stmt::Ask { .. }
        | Stmt::ReadLine { .. }
        | Stmt::ReadRest { .. } => {}
    }
    (vals, conds)
}
