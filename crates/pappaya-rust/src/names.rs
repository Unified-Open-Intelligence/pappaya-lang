const RUST_KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "Self", "static", "struct", "super", "trait", "true", "try", "type",
    "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

const NEVER_RAW: [&str; 4] = ["crate", "self", "Self", "super"];

pub fn rust_name(name: &str) -> String {
    if name.ends_with('_') || NEVER_RAW.contains(&name) {
        format!("{name}_")
    } else if RUST_KEYWORDS.contains(&name) {
        format!("r#{name}")
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::rust_name;

    #[test]
    fn names_never_end_in_one_underscore_unless_rust_reserves_them() {
        assert_eq!(rust_name("count"), "count");
        assert_eq!(rust_name("type"), "r#type");
        assert_eq!(rust_name("self"), "self_");
        assert_eq!(rust_name("Self"), "Self_");
        assert_eq!(rust_name("total_"), "total__");
        assert_eq!(rust_name("self_"), "self__");
        assert_eq!(rust_name("while"), "r#while");
    }
}
