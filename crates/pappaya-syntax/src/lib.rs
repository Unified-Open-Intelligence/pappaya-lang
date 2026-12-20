pub mod ast;
mod format;
mod layout;
pub mod lexer;
mod nesting;
mod parser;
mod shape;

pub use format::{FormatError, format, same_program};
pub use layout::{INDENT, WIDTH};
pub use nesting::{MAX_NESTING, deep};

pub use parser::{
    NameFault, is_lower_name, is_option_name, is_upper_name, lower_name_fault, parse, quote,
    render, render_expr,
};
pub use shape::{Shape, respanned, shape, spans_of};

pub const STRICT_EXTENSION: &str = "papx";

pub use nesting::{check_nesting, levels};
