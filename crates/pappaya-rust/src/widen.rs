use pappaya_check::resolved::Ty;

use crate::types::Types;

pub fn widened(types: &Types, value: &str, from: &Ty, to: &Ty) -> String {
    format!(
        "{{ let r_: &{} = {value}; let v_: {} = {}; v_ }}",
        types.rust(from),
        types.rust(to),
        made(types, from, to)
    )
}

fn made(types: &Types, from: &Ty, to: &Ty) -> String {
    match (from, to) {
        _ if from == to => "r_.clone()".to_string(),
        (Ty::Unknown, _) => "match *r_ {}".to_string(),
        (Ty::List(from), Ty::List(to)) => format!(
            "r_.iter().map(|r_| -> {} {{ {} }}).collect()",
            types.rust(to),
            made(types, from, to)
        ),
        (Ty::Option(from), Ty::Option(to)) => format!(
            "r_.as_ref().map(|r_| -> {} {{ {} }})",
            types.rust(to),
            made(types, from, to)
        ),
        (Ty::Result(from_ok, from_err), Ty::Result(to_ok, to_err)) => format!(
            "match r_ {{ Ok(r_) => Ok({}), Err(r_) => Err({}) }}",
            made(types, from_ok, to_ok),
            made(types, from_err, to_err)
        ),
        _ => "r_.clone()".to_string(),
    }
}
