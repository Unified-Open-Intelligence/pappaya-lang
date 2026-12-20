use pappaya_check::resolved::{Choice, Function, Input, LocalId, Program, Record, Ty};
use pappaya_diag::Span;

use crate::body::Body;
use crate::code::{site, string_literal};
use crate::excerpts::lines;
use crate::map::Writer;
use crate::names::rust_name;
use crate::settle::Settled;
use crate::types::{Definition, RUNTIME as RT, Types};
use crate::variables::numbered;
use crate::{NO_UNSAFE_CODE, Reported};

const RECURSION_FLOOR: usize = 128;
const RECURSION_PER_TYPE_PART: usize = 2;
const DERIVED: &str = "#[derive(Clone, PartialEq)]";
const SHOW_HEAD: &str = "fn show(&self, out_: &mut String) {";

fn shown_part(value: &str) -> String {
    format!("{RT}::Show::show({value}, out_);")
}

fn pushing(text: &str) -> String {
    format!("out_.push_str({})", string_literal(text))
}

fn pushed(text: &str) -> String {
    format!("{};", pushing(text))
}

pub fn record(types: &Types, position: usize, record: &Record, out: &mut Writer) {
    let name = rust_name(&record.name);
    out.map_to(record.span);
    out.line(DERIVED);
    if record.types.is_empty() {
        out.line(&format!("pub struct {name} {{}}"));
    } else {
        out.open(&format!("pub struct {name} {{"));
        for (field, (field_name, ty)) in record.fields().enumerate() {
            let boxed = types.is_boxed(Definition::Record(position), 0, field);
            out.line(&format!(
                "pub {}: {},",
                rust_name(field_name),
                types.part(ty, boxed)
            ));
        }
        out.close("}");
    }
    out.line("");
    out.open(&format!("impl {RT}::Show for {name} {{"));
    out.open(SHOW_HEAD);
    if record.types.is_empty() {
        out.line(&pushed(&format!("{} {{}}", record.name)));
    } else {
        for (field, (field_name, _)) in record.fields().enumerate() {
            let before = if field == 0 {
                format!("{} {{ {field_name}: ", record.name)
            } else {
                format!(", {field_name}: ")
            };
            out.line(&pushed(&before));
            out.line(&shown_part(&format!("&self.{}", rust_name(field_name))));
        }
        out.line(&pushed(" }"));
    }
    out.close("}");
    out.close("}");
    out.line("");
}

pub fn choice(types: &Types, position: usize, choice: &Choice, out: &mut Writer) {
    let name = rust_name(&choice.name);
    out.map_to(choice.span);
    out.line(DERIVED);
    out.open(&format!("pub enum {name} {{"));
    for (option, (option_name, payload)) in choice.options.iter().zip(&choice.payloads).enumerate()
    {
        if payload.is_empty() {
            out.line(&format!("{},", rust_name(option_name)));
        } else {
            let parts: Vec<String> = payload
                .iter()
                .enumerate()
                .map(|(value, ty)| {
                    types.part(
                        ty,
                        types.is_boxed(Definition::Choice(position), option, value),
                    )
                })
                .collect();
            out.line(&format!(
                "{}({}),",
                rust_name(option_name),
                parts.join(", ")
            ));
        }
    }
    out.close("}");
    out.line("");
    out.open(&format!("impl {RT}::Show for {name} {{"));
    out.open(SHOW_HEAD);
    out.open("match self {");
    for (option_name, payload) in choice.options.iter().zip(&choice.payloads) {
        let rust_path = format!("{name}::{}", rust_name(option_name));
        let shown = format!("{}.{option_name}", choice.name);
        if payload.is_empty() {
            out.line(&format!("{rust_path} => {},", pushing(&shown)));
            continue;
        }
        let values: Vec<String> = (0..payload.len())
            .map(|value| format!("v{value}_"))
            .collect();
        out.open(&format!("{rust_path}({}) => {{", values.join(", ")));
        out.line(&pushed(&format!("{shown}(")));
        for (position, value) in values.iter().enumerate() {
            if position > 0 {
                out.line(&pushed(", "));
            }
            out.line(&shown_part(value));
        }
        out.line("out_.push(')');");
        out.close("}");
    }
    out.close("}");
    out.close("}");
    out.close("}");
    out.line("");
}

pub fn function<'p>(types: &Types<'p>, settled: Settled<'p>, out: &mut Writer) {
    let function = settled.function();
    let body = Body::new(types, settled);
    let mut parameters: Vec<String> = (0..function.params)
        .map(|position| body.parameter(LocalId(position), function.modes[position]))
        .collect();
    let context = if body.usage.calls() { "mut cx_" } else { "_" };
    parameters.push(format!("{context}: {RT}::Cx<'_>"));
    let result = match &function.ret {
        Ty::Unit => String::new(),
        ty => format!(" -> {}", types.rust(ty)),
    };
    out.map_to(Some(function.span));
    out.open(&format!(
        "pub fn {}({}){result} {{",
        rust_name(&function.name),
        parameters.join(", ")
    ));
    body.block(out, &function.body);
    out.close("}");
    out.line("");
}

fn reported_source(path: &str, reported: Reported<'_>, out: &mut Writer) {
    out.open(&format!("{RT}::Source {{"));
    out.line(&format!("path: {},", string_literal(path)));
    match reported {
        Reported::InStrictCode { source, measure } => {
            out.line(&format!("text: {},", string_literal(source)));
            lines(source, measure, out);
            out.line("sentences: None,");
        }
        Reported::AtSentences { origins, shown } => {
            out.line("text: \"\",");
            out.line("lines: &[],");
            out.open("sentences: Some(const { &[");
            for (said, (end_line, end_col)) in origins.sentences_with_ends() {
                let place = &said.place;
                let chapter = place.chapter.as_deref().map_or_else(
                    || "None".to_string(),
                    |title| format!("Some({})", string_literal(title)),
                );
                out.open(&format!("{RT}::Sentence {{"));
                out.line(&format!(
                    "shown: {},",
                    string_literal(&shown(&said.to_string()))
                ));
                out.line(&format!("file: {},", string_literal(&place.file)));
                out.line(&format!("chapter: {chapter},"));
                out.line(&format!("number: {},", place.number));
                out.line(&format!(
                    "range: {RT}::site({}, {}, {end_line}, {end_col}),",
                    place.line, place.col
                ));
                out.close("},");
            }
            out.close("] }),");
        }
    }
    out.close("},");
}

pub fn start(program: &Program, path: &str, reported: Reported<'_>, out: &mut Writer) {
    let main = program.function(program.main());
    let at = site(Span {
        sentence: None,
        ..main.span
    });
    let mut inputs: Vec<String> = program
        .inputs()
        .iter()
        .map(|input| match input {
            Input::Handle(handle) => format!("{RT}::{}", handle.name()),
            Input::Arguments => "&cx_.arguments()".into(),
        })
        .collect();
    inputs.push(format!("cx_.entered({at})"));
    let finish = match main.ret {
        Ty::Result(..) => "finish_result",
        _ => "finish_value",
    };
    out.map_to(match reported {
        Reported::InStrictCode { .. } => Some(main.span),
        Reported::AtSentences { .. } => None,
    });
    out.open("pub fn start_() -> ::std::process::ExitCode {");
    out.open(&format!("{RT}::run("));
    reported_source(path, reported, out);
    out.open("|cx_| {");
    out.line(&format!(
        "let value_ = crate::{}({});",
        rust_name(&main.name),
        inputs.join(", ")
    ));
    out.line(&format!("{RT}::{finish}(&value_, {at})"));
    out.close("},");
    out.close(")");
    out.close("}");
}

pub fn program(program: &Program, path: &str, reported: Reported<'_>, out: &mut Writer) {
    let types = Types::new(program);
    let functions: Vec<Function> = program.functions().iter().map(numbered).collect();
    let settled = Settled::each(program, &functions);
    let widest = settled.iter().map(Settled::widest).max().unwrap_or(0);
    out.line(NO_UNSAFE_CODE);
    out.line(&format!(
        "#![recursion_limit = \"{}\"]",
        RECURSION_FLOOR + RECURSION_PER_TYPE_PART * (types.declared_size() + widest)
    ));
    out.line(&format!("use ::pappaya_rt as {RT};"));
    out.line("");
    for (position, record_definition) in program.records().iter().enumerate() {
        record(&types, position, record_definition, out);
    }
    for (position, choice_definition) in program.choices().iter().enumerate() {
        if !program.is_io_error_at(position) {
            choice(&types, position, choice_definition, out);
        }
    }
    for each in settled {
        function(&types, each, out);
    }
    start(program, path, reported, out);
}
