mod body;
mod builtins;
pub mod env;
mod expected;
mod exprs;
mod later;
mod matches;
mod modes;
mod rejected;
mod returns;

pub use builtins::builtin_function_names;
pub use env::builtin_type_names;
pub use pappaya_resolved as resolved;
pub use pappaya_resolved::types;

use pappaya_diag::Diagnostic;
use pappaya_syntax::ast::Program;

pub use crate::builtins::{
    Callable, Returns as BuiltinReturns, Slot as BuiltinSlot, builtin_name, builtin_params,
    builtin_returns, builtin_takes_a_handle, callable_builtin, is_reserved_builtin,
};
use crate::env::Globals;
use crate::later::with_later_definitions;
#[cfg(feature = "test-names")]
pub use crate::later::{LaterBuiltin, with_later_builtins};
use crate::rejected::Lowered;

pub fn check(program: &Program) -> Result<resolved::Program, Vec<Diagnostic>> {
    let program = with_later_definitions(program);
    let program = program.as_ref();
    let mut diagnostics = Vec::new();
    let globals = Globals::collect(program, &mut diagnostics);
    let main = globals.main(&mut diagnostics);
    let functions: Vec<Lowered<resolved::Function>> = globals
        .definitions
        .iter()
        .map(|(function, signature)| {
            body::check_function(&globals, function, signature, &mut diagnostics)
        })
        .collect();
    diagnostics.sort_by_key(|d| d.span.reading_order());
    let functions: Lowered<Vec<resolved::Function>> = functions.into_iter().collect();
    match (main, functions) {
        (Ok(main), Ok(functions)) if diagnostics.is_empty() => Ok(resolved::Program::new(
            functions,
            main,
            globals.io_error_shape(),
            globals.definitions_of_types(),
        )
        .unwrap_or_else(|malformed| panic!("the checker built a malformed program: {malformed}"))),
        _ => Err(diagnostics),
    }
}
