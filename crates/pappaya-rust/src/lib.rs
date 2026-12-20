mod body;
pub mod build;
mod code;
mod excerpts;
mod exprs;
mod flow;
pub mod inputs;
mod items;
pub mod map;
mod moves;
mod names;
pub mod runtime;
mod settle;
mod types;
mod usage;
mod variables;
mod widen;

use pappaya_check::resolved::Program;
use pappaya_english::Origins;

pub use crate::excerpts::{Excerpt, ExcerptCluster, Measure};
use crate::map::{SourceMap, Writer};

pub const PROGRAM_CRATE: &str = "pappaya_program";
pub const PROGRAM_FILE: &str = "program.rs";
pub const MAP_FILE: &str = "program.map";
pub const SHIM_FILE: &str = "main.rs";
const NO_UNSAFE_CODE: &str = "#![forbid(unsafe_code)]";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustProgram {
    pub rust: String,
    pub map: SourceMap,
}

#[derive(Debug, Clone, Copy)]
pub enum Reported<'a> {
    InStrictCode {
        source: &'a str,
        measure: Measure,
    },
    AtSentences {
        origins: &'a Origins,
        shown: fn(&str) -> String,
    },
}

pub fn lower(program: &Program, path: &str, source: &str, measure: Measure) -> RustProgram {
    lower_reported(program, path, Reported::InStrictCode { source, measure })
}

pub fn lower_reported(program: &Program, path: &str, reported: Reported<'_>) -> RustProgram {
    let mut out = Writer::new();
    items::program(program, path, reported, &mut out);
    let (rust, mut map) = out.finish(path);
    if let Reported::AtSentences { origins, shown } = reported {
        map.name_sentences(origins, shown);
    }
    RustProgram { rust, map }
}

pub fn shim() -> String {
    format!(
        "{NO_UNSAFE_CODE}\nfn main() -> ::std::process::ExitCode {{\n    {PROGRAM_CRATE}::start_()\n}}\n"
    )
}
