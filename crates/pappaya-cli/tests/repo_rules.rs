pub mod markdown;

use markdown::parse;
use pappaya_fixtures::comments::{self, Place, pappaya_markers};
use std::collections::BTreeSet;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;

use pappaya_cli::conformance::{Expectation, parse_expectation};
use pappaya_diag::Code;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use ra_ap_rustc_lexer::{FrontmatterAllowed, TokenKind, strip_shebang, tokenize};

const CODE_ROOTS: [&str; 6] = [
    "bench",
    "crates",
    "spec",
    "conformance",
    "examples",
    "editors",
];
const DOCUMENT_ROOTS: [&str; 4] = ["docs", "brand", ".github", "ci"];
const OUTSIDE_THE_README_RULE: [(&str, &str); 0] = [];
const SKIPPED_ENTRIES: [&str; 2] = ["README.md", ".DS_Store"];
const COMMUNITY_FILES: [&str; 6] = [
    "README.md",
    "CONTRIBUTING.md",
    "SECURITY.md",
    "GOVERNANCE.md",
    "TRADEMARKS.md",
    "CODE_OF_CONDUCT.md",
];
const CRATE_CODE_FOLDERS: [&str; 4] = ["src", "tests", "benches", "examples"];
const CHAPTER_FIXTURES_HOME: &str = "crates/pappaya-cli/tests";
const CHAPTER_FOLDER_PREFIX: &str = "chapter-";
const FIXTURE_EXTENSIONS: [&str; 2] = ["pap", "expect"];
const FRONT_DOOR_CLAIMS: &str = "crates/pappaya-cli/tests/front-door-claims.toml";
const GRAMMAR_FIXTURES_HOME: &str = "crates/pappaya-cli/tests/grammar-gap-programs";
const LIBRARY_LISTS_HOME: &str = "crates/pappaya-cli/tests/system-libraries";
const LIBRARY_LIST_EXTENSION: &str = "txt";
const FORBIDDEN_RUST_WORDS: [&str; 1] = ["include"];
const DOC_ATTRIBUTE: &str = "doc";
const MODULE_PATH_WORD: &str = "path";
const WRAPPING_ATTRIBUTES: [&str; 2] = ["cfg_attr", "unsafe"];
const PATH_SEPARATOR: &str = "::";
const JOINED_PUNCTUATION: [&str; 25] = [
    "::", "..", "...", "..=", "==", "=>", "!=", "<=", ">=", "<-", "->", "<<", ">>", "<<=", ">>=",
    "&&", "||", "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Language {
    Rust,
    Pappaya,
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn governed_dirs() -> Vec<PathBuf> {
    dirs_under(&repo_root(), CODE_ROOTS.iter().chain(&DOCUMENT_ROOTS))
}

fn dirs_under<'a>(repo: &Path, roots: impl IntoIterator<Item = &'a &'a str>) -> Vec<PathBuf> {
    dirs_from(roots.into_iter().map(|r| repo.join(r)).collect())
}

fn dirs_from(roots: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending: Vec<PathBuf> = roots.into_iter().filter(|p| p.is_dir()).collect();
    while let Some(dir) = pending.pop() {
        for entry in entries(&dir) {
            let entry_path = dir.join(&entry);
            if entry_path.is_dir() {
                pending.push(entry_path);
            }
        }
        found.push(dir);
    }
    found
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()))
        .map(|e| {
            e.expect("directory entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| !SKIPPED_ENTRIES.contains(&name.as_str()))
        .collect();
    names.sort();
    names
}

fn code_files() -> Vec<PathBuf> {
    code_files_in(&repo_root())
}

fn code_files_in(repo: &Path) -> Vec<PathBuf> {
    dirs_under(repo, &CODE_ROOTS)
        .into_iter()
        .flat_map(|dir| entries(&dir).into_iter().map(move |name| dir.join(name)))
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext == "rs" || ext == "papx")
        })
        .collect()
}

fn files_that_are_not_rust_in(repo: &Path) -> Vec<PathBuf> {
    let crates = repo.join("crates");
    let folders: Vec<PathBuf> = entries(&crates)
        .into_iter()
        .flat_map(|name| CRATE_CODE_FOLDERS.map(|folder| crates.join(&name).join(folder)))
        .collect();
    dirs_from(folders)
        .into_iter()
        .flat_map(|dir| entries(&dir).into_iter().map(move |name| dir.join(name)))
        .filter(|path| path.is_file() && path.extension().is_none_or(|ext| ext != "rs"))
        .filter(|path| {
            !is_chapter_fixture(repo, path)
                && !is_library_list(repo, path)
                && !is_grammar_fixture(repo, path)
        })
        .filter(|path| path != &repo.join(FRONT_DOOR_CLAIMS) || path.is_symlink())
        .collect()
}

fn is_grammar_fixture(repo: &Path, path: &Path) -> bool {
    path.parent() == Some(repo.join(GRAMMAR_FIXTURES_HOME).as_path())
        && !path.is_symlink()
        && (path
            .file_name()
            .is_some_and(|name| name == ".gitattributes")
            || matches!(
                path.extension().and_then(|ext| ext.to_str()),
                Some("papx" | "out" | "txt" | "json")
            ))
}

fn is_library_list(repo: &Path, path: &Path) -> bool {
    path.parent() == Some(repo.join(LIBRARY_LISTS_HOME).as_path())
        && path
            .extension()
            .is_some_and(|ext| ext == LIBRARY_LIST_EXTENSION)
}

fn is_chapter_folder(repo: &Path, folder: &Path) -> bool {
    folder.parent() == Some(repo.join(CHAPTER_FIXTURES_HOME).as_path())
        && folder
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix(CHAPTER_FOLDER_PREFIX))
            .is_some_and(|chapter| !chapter.is_empty())
}

fn is_chapter_fixture(repo: &Path, path: &Path) -> bool {
    path.parent()
        .is_some_and(|folder| is_chapter_folder(repo, folder))
        && path
            .extension()
            .is_some_and(|ext| FIXTURE_EXTENSIONS.iter().any(|allowed| ext == *allowed))
}

fn crate_roots_out_of_reach(metadata: &str, scanned: &[PathBuf]) -> Vec<String> {
    let metadata: serde_json::Value =
        serde_json::from_str(metadata).expect("cargo metadata prints JSON");
    metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|package| package["targets"].as_array().into_iter().flatten())
        .filter_map(|target| target["src_path"].as_str())
        .filter(|source| {
            let root = fs::canonicalize(source).unwrap_or_else(|_| PathBuf::from(source));
            !source.ends_with(".rs") || !scanned.contains(&root)
        })
        .map(str::to_string)
        .collect()
}

fn language_of(path: &Path) -> Language {
    if path.extension().is_some_and(|ext| ext == "papx") {
        Language::Pappaya
    } else {
        Language::Rust
    }
}

fn may_show_a_refusal(program: &Path) -> bool {
    language_of(program) == Language::Pappaya
        && program.starts_with(repo_root().join("conformance"))
}

fn excused_place(program: &Path, read: &mut impl FnMut(&Path) -> Option<String>) -> Option<Place> {
    if !may_show_a_refusal(program) {
        return None;
    }
    read(&program.with_extension("expect")).and_then(|sidecar| refusal_place(&sidecar))
}

fn refusal_place(sidecar: &str) -> Option<Place> {
    let header = parse_expectation(sidecar).ok()?;
    if header.expect != Expectation::Error(Code::CommentNotAllowed) {
        return None;
    }
    let (row, column) = header.at?;
    Some((usize::try_from(row).ok()?, usize::try_from(column).ok()?))
}

fn read_sidecar(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn offences(program: &Path, source: &str, excused: Option<Place>) -> Vec<Place> {
    let markers = comment_markers(source, language_of(program));
    let closing = excused.and_then(|opening| closing_of(source, &markers, opening));
    markers
        .into_iter()
        .filter(|&place| Some(place) != excused && Some(place) != closing)
        .collect()
}

fn closing_of(source: &str, markers: &[Place], opening: Place) -> Option<Place> {
    let text = source.lines().nth(opening.0.checked_sub(1)?)?;
    if !markers.contains(&opening) || marker_text(text, opening.1)? != "/*" {
        return None;
    }
    markers.iter().copied().find(|&(row, column)| {
        row == opening.0 && column > opening.1 && marker_text(text, column).as_deref() == Some("*/")
    })
}

fn marker_text(text: &str, column: usize) -> Option<String> {
    Some(text.chars().skip(column.checked_sub(1)?).take(2).collect())
}

fn comment_lines(source: &str, language: Language) -> Vec<usize> {
    match language {
        Language::Pappaya => comments::comment_lines(source),
        Language::Rust => {
            let mut lines: Vec<usize> = rust_markers(source)
                .into_iter()
                .map(|(row, _)| row)
                .collect();
            lines.dedup();
            lines
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    Word(String),
    Punct(char),
    Joined(&'static str),
    Literal(String),
    Other,
}

#[derive(Clone, Debug)]
struct Token {
    kind: Kind,
    at: usize,
}

fn comment_markers(source: &str, language: Language) -> Vec<Place> {
    match language {
        Language::Rust => rust_markers(source),
        Language::Pappaya => pappaya_markers(source),
    }
}

fn rust_markers(source: &str) -> Vec<Place> {
    let mut found = Vec::new();
    let mut tokens = Vec::new();
    let byte_order_mark = if source.starts_with('\u{FEFF}') {
        '\u{FEFF}'.len_utf8()
    } else {
        0
    };
    let mut start = byte_order_mark;
    if let Some(shebang) = strip_shebang(&source[byte_order_mark..]) {
        start += shebang;
    }
    while let Some(restart) = lex_rust_from(source, start, &mut found, &mut tokens) {
        start = restart;
    }
    found.extend(forbidden_words(&tokens));
    found.sort_unstable();
    found.dedup();
    byte_places(source, &found)
}

fn lex_rust_from(
    source: &str,
    start: usize,
    found: &mut Vec<usize>,
    tokens: &mut Vec<Token>,
) -> Option<usize> {
    let mut at = start;
    for token in tokenize(&source[start..], FrontmatterAllowed::No) {
        let end = at + token.len as usize;
        match token.kind {
            TokenKind::LineComment { .. } | TokenKind::BlockComment { .. } => found.push(at),
            TokenKind::Whitespace => {}
            TokenKind::GuardedStrPrefix => return Some(at + 1),
            kind => push_token(
                tokens,
                Token {
                    kind: kind_of(kind, &source[at..end]),
                    at,
                },
            ),
        }
        at = end;
    }
    None
}

fn push_token(tokens: &mut Vec<Token>, token: Token) {
    if let Some(last) = tokens.last_mut()
        && let Some(joined) = joined(last, &token)
    {
        last.kind = Kind::Joined(joined);
        return;
    }
    tokens.push(token);
}

fn joined(first: &Token, second: &Token) -> Option<&'static str> {
    let text = match &first.kind {
        Kind::Punct(sign) => sign.to_string(),
        Kind::Joined(signs) => (*signs).to_string(),
        _ => return None,
    };
    let Kind::Punct(next) = second.kind else {
        return None;
    };
    if first.at + text.len() != second.at {
        return None;
    }
    let glued = format!("{text}{next}");
    JOINED_PUNCTUATION
        .into_iter()
        .find(|joined| *joined == glued)
}

fn kind_of(kind: TokenKind, text: &str) -> Kind {
    match kind {
        TokenKind::Ident => Kind::Word(text.to_string()),
        TokenKind::RawIdent => Kind::Word(text.trim_start_matches("r#").to_string()),
        TokenKind::Semi
        | TokenKind::Comma
        | TokenKind::Dot
        | TokenKind::OpenParen
        | TokenKind::CloseParen
        | TokenKind::OpenBrace
        | TokenKind::CloseBrace
        | TokenKind::OpenBracket
        | TokenKind::CloseBracket
        | TokenKind::At
        | TokenKind::Pound
        | TokenKind::Tilde
        | TokenKind::Question
        | TokenKind::Colon
        | TokenKind::Dollar
        | TokenKind::Eq
        | TokenKind::Bang
        | TokenKind::Lt
        | TokenKind::Gt
        | TokenKind::Minus
        | TokenKind::And
        | TokenKind::Or
        | TokenKind::Plus
        | TokenKind::Star
        | TokenKind::Slash
        | TokenKind::Caret
        | TokenKind::Percent => text.chars().next().map_or(Kind::Other, Kind::Punct),
        TokenKind::Literal { .. } => Kind::Literal(text.to_string()),
        _ => Kind::Other,
    }
}

fn byte_places(source: &str, offsets: &[usize]) -> Vec<Place> {
    let mut places = Vec::new();
    let (mut row, mut column) = (1, 1);
    let mut pending = offsets.iter().peekable();
    for (offset, c) in source.char_indices() {
        while pending.next_if(|&&wanted| wanted <= offset).is_some() {
            places.push((row, column));
        }
        if c == '\n' {
            row += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    places.extend(pending.map(|_| (row, column)));
    places
}

fn forbidden_words(tokens: &[Token]) -> Vec<usize> {
    let mut found = Vec::new();
    for (k, token) in tokens.iter().enumerate() {
        let refused = match &token.kind {
            Kind::Word(name) => {
                FORBIDDEN_RUST_WORDS.contains(&name.as_str())
                    || (name == MODULE_PATH_WORD && sets_a_value(tokens, k + 1))
            }
            Kind::Punct('$') => {
                matches!(kind_at(tokens, k + 1), Some(Kind::Word(_)))
                    && (sets_a_value(tokens, k + 2)
                        || matches!(kind_at(tokens, k + 2), Some(Kind::Punct('[' | '$'))))
            }
            Kind::Punct('#') => refuses_an_attribute(tokens, k),
            Kind::Punct('[') => {
                opens_with_a_value(&tokens[k + 1..])
                    || holds_a_fragment_and_a_value(&tokens[k + 1..closing_bracket(tokens, k)])
            }
            _ => false,
        };
        if refused {
            found.push(token.at);
        }
    }
    found
}

fn refuses_an_attribute(tokens: &[Token], hash: usize) -> bool {
    let open = match kind_at(tokens, hash + 1) {
        Some(Kind::Punct('!')) => hash + 2,
        _ => hash + 1,
    };
    if kind_at(tokens, open) != Some(&Kind::Punct('[')) {
        return true;
    }
    let item = &tokens[open + 1..closing_bracket(tokens, open)];
    item.iter().any(|token| token.kind == Kind::Punct('$')) || refuses_an_attribute_item(item)
}

fn refuses_an_attribute_item(item: &[Token]) -> bool {
    let item = without_a_leading_path_separator(item);
    match item.first().map(|token| &token.kind) {
        Some(Kind::Word(name))
            if WRAPPING_ATTRIBUTES.contains(&name.as_str())
                && kind_at(item, 1) == Some(&Kind::Punct('(')) =>
        {
            let close = closing_bracket(item, 1);
            let skipped = usize::from(name == "cfg_attr");
            top_level_parts(&item[2..close])
                .into_iter()
                .skip(skipped)
                .any(refuses_an_attribute_item)
        }
        Some(Kind::Word(name)) if name == DOC_ATTRIBUTE => true,
        Some(Kind::Word(_)) => sets_a_value(item, path_end(item)),
        _ => false,
    }
}

fn opens_with_a_value(group: &[Token]) -> bool {
    let group = without_a_leading_path_separator(group);
    matches!(kind_at(group, 0), Some(Kind::Word(_))) && {
        let end = path_end(group);
        sets_a_value(group, end) || kind_at(group, end) == Some(&Kind::Punct('$'))
    }
}

fn holds_a_fragment_and_a_value(group: &[Token]) -> bool {
    let outside = outside_braces(group);
    [Kind::Punct('$'), Kind::Punct('=')]
        .iter()
        .all(|wanted| outside.contains(&wanted))
}

fn outside_braces(group: &[Token]) -> Vec<&Kind> {
    let mut depth = 0usize;
    let mut kinds = Vec::new();
    for token in group {
        match &token.kind {
            Kind::Punct('{') => depth += 1,
            Kind::Punct('}') => depth = depth.saturating_sub(1),
            kind if depth == 0 => kinds.push(kind),
            _ => {}
        }
    }
    kinds
}

fn without_a_leading_path_separator(item: &[Token]) -> &[Token] {
    match item {
        [first, rest @ ..] if first.kind == Kind::Joined(PATH_SEPARATOR) => rest,
        _ => item,
    }
}

fn path_end(item: &[Token]) -> usize {
    let mut end = 1;
    while kind_at(item, end) == Some(&Kind::Joined(PATH_SEPARATOR))
        && matches!(kind_at(item, end + 1), Some(Kind::Word(_)))
    {
        end += 2;
    }
    end
}

fn sets_a_value(tokens: &[Token], k: usize) -> bool {
    kind_at(tokens, k) == Some(&Kind::Punct('='))
}

fn kind_at(tokens: &[Token], k: usize) -> Option<&Kind> {
    tokens.get(k).map(|token| &token.kind)
}

fn closing_bracket(tokens: &[Token], open: usize) -> usize {
    let mut depth = 0usize;
    for (k, token) in tokens.iter().enumerate().skip(open) {
        match token.kind {
            Kind::Punct('(' | '[' | '{') => depth += 1,
            Kind::Punct(')' | ']' | '}') => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return k;
                }
            }
            _ => {}
        }
    }
    tokens.len()
}

fn top_level_parts(tokens: &[Token]) -> Vec<&[Token]> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0usize, 0);
    for (k, token) in tokens.iter().enumerate() {
        match token.kind {
            Kind::Punct('(' | '[' | '{') => depth += 1,
            Kind::Punct(')' | ']' | '}') => depth = depth.saturating_sub(1),
            Kind::Punct(',') if depth == 0 => {
                parts.push(&tokens[start..k]);
                start = k + 1;
            }
            _ => {}
        }
    }
    parts.push(&tokens[start..]);
    parts
}

fn github_files() -> Vec<PathBuf> {
    dirs_under(&repo_root(), &[".github"])
        .into_iter()
        .flat_map(|dir| {
            let readme = dir.join("README.md");
            entries(&dir)
                .into_iter()
                .map(move |name| dir.join(name))
                .chain([readme])
        })
        .filter(|path| path.is_file())
        .collect()
}

fn has_markup_comment(path: &Path, text: &str) -> bool {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("md") => text.contains("<!--") || has_reference_definition(text),
        Some("yml" | "yaml") => yaml_has_comment(text),
        _ => false,
    }
}

fn has_reference_definition(text: &str) -> bool {
    !parse(text).definitions.is_empty()
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn block_scalar_parent(line: &str) -> usize {
    let mut column = indent(line);
    let mut rest = line.trim_start();
    while let Some(after) = rest.strip_prefix("- ") {
        let inner = after.trim_start();
        if !inner.contains(": ") {
            break;
        }
        column += rest.len() - inner.len();
        rest = inner;
    }
    column
}

fn block_scalar_header(line: &str) -> Option<&str> {
    let value = line
        .split_once(": ")
        .map_or(line.trim(), |(_, value)| value.trim());
    let value = value.strip_prefix("- ").unwrap_or(value);
    let header = value.strip_prefix(['|', '>'])?;
    header
        .chars()
        .all(|c| c.is_ascii_digit() || c == '-' || c == '+')
        .then_some(header)
}

fn opens_block_scalar(line: &str) -> Option<BlockScalar> {
    block_scalar_header(line).map(|_| BlockScalar::Opened(block_scalar_parent(line)))
}

fn yaml_line_has_unsupported_style(line: &str) -> bool {
    let explicit_indent = block_scalar_header(line)
        .is_some_and(|header| header.contains(|c: char| c.is_ascii_digit()));
    let mut rest = line.trim_start();
    while let Some(after) = rest.strip_prefix("- ") {
        rest = after.trim_start();
    }
    let complex_key = rest == "?" || rest.starts_with("? ");
    explicit_indent || complex_key
}

enum BlockScalar {
    Opened(usize),
    Content(usize),
}

fn inside_block_scalar(block: &mut Option<BlockScalar>, line: &str) -> bool {
    let inside = match *block {
        None => false,
        Some(_) if line.trim().is_empty() => true,
        Some(BlockScalar::Opened(parent)) => indent(line) > parent,
        Some(BlockScalar::Content(content)) => indent(line) >= content,
    };
    match (inside, &*block) {
        (true, Some(BlockScalar::Opened(_))) if !line.trim().is_empty() => {
            *block = Some(BlockScalar::Content(indent(line)))
        }
        (false, _) => *block = None,
        _ => {}
    }
    inside
}

fn yaml_line_has_comment(line: &str) -> bool {
    let mut previous = ' ';
    line.chars().any(|c| {
        let starts = c == '#' && previous.is_whitespace();
        previous = c;
        starts
    })
}

fn yaml_line_leaves_a_quote_open(line: &str) -> bool {
    let mut open: Option<char> = None;
    let mut previous = ' ';
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match open {
            Some('"') if c == '\\' => {
                chars.next();
            }
            Some('\'') if c == '\'' && chars.peek() == Some(&'\'') => {
                chars.next();
            }
            Some(quote) if c == quote => open = None,
            Some(_) => {}
            None if (c == '"' || c == '\'') && !previous.is_alphanumeric() => open = Some(c),
            None => {}
        }
        previous = c;
    }
    open.is_some()
}

fn yaml_key(line: &str) -> Option<&str> {
    let mut rest = line.trim_start();
    while let Some(after) = rest.strip_prefix("- ") {
        rest = after.trim_start();
    }
    rest.split_once(':').map(|(key, _)| key.trim())
}

fn shell_has_comment(script: &Option<String>) -> bool {
    script
        .as_deref()
        .is_some_and(|body| !shell_comment_lines(body, 1).is_empty())
}

fn yaml_has_comment(text: &str) -> bool {
    let mut block = None;
    let mut script: Option<String> = None;
    for line in text.lines() {
        if inside_block_scalar(&mut block, line) {
            if let Some(body) = script.as_mut() {
                body.push_str(line);
                body.push('\n');
            }
            continue;
        }
        if shell_has_comment(&script.take())
            || yaml_line_has_comment(line)
            || yaml_line_leaves_a_quote_open(line)
            || yaml_line_has_unsupported_style(line)
        {
            return true;
        }
        block = opens_block_scalar(line);
        if block.is_some() && yaml_key(line) == Some("run") {
            script = Some(String::new());
        }
    }
    shell_has_comment(&script)
}

#[test]
fn no_comments_in_rust_or_pappaya_code() {
    let offenders: Vec<String> = code_files()
        .into_iter()
        .flat_map(|path| {
            let source = fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            let excused = excused_place(&path, &mut read_sidecar);
            offences(&path, &source, excused)
                .into_iter()
                .map(move |(row, column)| format!("{}:{row}:{column}", path.display()))
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "comments are not allowed in code; the code is the comment:\n{}",
        offenders.join("\n")
    );
}

#[test]
fn no_rust_code_owns_or_closes_a_descriptor_it_did_not_open() {
    let operations = [
        concat!("from_raw", "_fd"),
        concat!("into_raw", "_fd"),
        concat!("Owned", "Fd"),
        concat!("libc::", "close"),
        concat!("libc::", "dup"),
        concat!("libc::", "fcntl"),
        concat!("fn close(", "fd"),
        concat!("fn dup(", "fd"),
        concat!("fn dup2(", "fd"),
    ];
    let offenders: Vec<String> = code_files()
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .filter_map(|path| {
            let source = fs::read_to_string(&path).expect("readable source");
            let found: Vec<&str> = operations
                .iter()
                .copied()
                .filter(|operation| source.contains(operation))
                .collect();
            (!found.is_empty()).then(|| format!("{}: {}", path.display(), found.join(", ")))
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "borrow the standard streams with BorrowedFd instead of owning them:\n{}",
        offenders.join("\n")
    );
}

#[test]
fn only_the_build_starts_a_process() {
    let starts = [
        concat!("process", "::Command"),
        concat!("Command", "::new("),
    ];
    let root = repo_root();
    let mut starting: Vec<String> = code_files()
        .into_iter()
        .filter(|path| {
            let relative = path.strip_prefix(&root).expect("a path in the repository");
            path.extension().is_some_and(|ext| ext == "rs")
                && relative.components().any(|part| part.as_os_str() == "src")
        })
        .filter(|path| {
            let source = fs::read_to_string(path).expect("readable source");
            starts.iter().any(|start| source.contains(start))
        })
        .map(|path| {
            path.strip_prefix(&root)
                .expect("a path in the repository")
                .display()
                .to_string()
        })
        .collect();
    starting.sort();
    assert_eq!(
        starting,
        [
            "crates/pappaya-bench/src/host.rs",
            "crates/pappaya-rust/src/build.rs"
        ]
    );
}

#[test]
fn the_benchmark_tool_is_not_part_of_pappaya() {
    let output = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string()))
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(repo_root())
        .output()
        .expect("cargo metadata runs");
    assert!(output.status.success(), "cargo metadata failed");
    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("cargo metadata prints JSON");
    let users: Vec<String> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|package| {
            package["dependencies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|dependency| {
                    dependency["name"] == "pappaya-bench" && dependency["kind"] != "dev"
                })
                .map(move |_| package["name"].as_str().unwrap_or("?").to_string())
        })
        .collect();
    assert!(
        users.is_empty(),
        "pappaya-bench starts processes, so only tests may depend on it: {users:?}"
    );
}

#[test]
fn every_governed_folder_has_a_readme_naming_each_entry() {
    let mut problems = Vec::new();
    for dir in governed_dirs() {
        let readme = dir.join("README.md");
        let text = match fs::read_to_string(&readme) {
            Ok(text) => text,
            Err(e) => {
                problems.push(format!("cannot read {}: {e}", readme.display()));
                continue;
            }
        };
        for name in entries(&dir) {
            if !text.contains(&format!("`{name}`")) && !text.contains(&format!("]({name})")) {
                problems.push(format!("{} does not name `{name}`", readme.display()));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_comment_scanner_sees_through_strings() {
    assert_eq!(
        comment_lines(
            "let a = \"// not a comment\";\nlet b = 1; // a comment",
            Language::Rust
        ),
        vec![2]
    );
    assert_eq!(
        comment_lines(
            "let r = r#\"// raw \"quoted\"\"#;\n/* block */",
            Language::Rust
        ),
        vec![2]
    );
    assert_eq!(
        comment_lines("let c = '\"'; let d = '/'; // x", Language::Rust),
        vec![1]
    );
    assert_eq!(
        comment_lines("fn f<'a>(x: &'a str) {}\n//! doc", Language::Rust),
        vec![2]
    );
    assert_eq!(
        comment_lines("let q = \"a \\\" // b\";", Language::Rust),
        Vec::<usize>::new()
    );
    assert_eq!(
        comment_lines(
            "let half = 4 / 2;\nlet url = \"https://uoi.ai/*\";",
            Language::Rust
        ),
        Vec::<usize>::new()
    );
}

#[test]
fn only_cases_that_expect_p0009_may_hold_a_comment() {
    let cases = repo_root().join("conformance/s1-lexical");
    for (refused, at_line, at_column) in [
        ("comment-line", 4, 1),
        ("comment-after-code", 2, 15),
        ("block-comment", 2, 5),
        ("comment-end", 2, 15),
    ] {
        let program = cases.join(format!("{refused}.papx"));
        let source = fs::read_to_string(&program).expect("program");
        let excused = excused_place(&program, &mut read_sidecar);
        assert_eq!(excused, Some((at_line, at_column)), "{refused}");
        assert_eq!(
            comment_lines(&source, Language::Pappaya),
            vec![at_line],
            "{refused}"
        );
        assert_eq!(
            offences(&program, &source, excused),
            Vec::<Place>::new(),
            "{refused}"
        );
    }
    for plain in ["slashes-in-string", "unknown-character"] {
        let program = cases.join(format!("{plain}.papx"));
        assert_eq!(excused_place(&program, &mut read_sidecar), None, "{plain}");
    }
}

fn excused_with_reads(program: &Path) -> (Option<Place>, Vec<PathBuf>) {
    let mut reads = Vec::new();
    let excused = excused_place(program, &mut |path: &Path| {
        reads.push(path.to_path_buf());
        read_sidecar(path)
    });
    (excused, reads)
}

#[test]
fn only_a_conformance_program_has_its_sidecar_read() {
    let cases = repo_root().join("conformance/s1-lexical");
    assert_eq!(
        excused_with_reads(&cases.join("comment-line.rs")),
        (None, Vec::new())
    );
    assert_eq!(
        excused_with_reads(&repo_root().join("examples/comment-line.papx")),
        (None, Vec::new())
    );
    assert_eq!(
        excused_with_reads(&cases.join("comment-line.papx")),
        (Some((4, 1)), vec![cases.join("comment-line.expect")])
    );
}

#[test]
fn a_refusal_case_excuses_only_the_marker_it_tests() {
    let program = repo_root().join("conformance/s1-lexical/comment-line.papx");
    let sidecar = fs::read_to_string(program.with_extension("expect")).expect("sidecar");
    let source = fs::read_to_string(&program).expect("program");
    let excused = refusal_place(&sidecar);
    assert_eq!(excused, Some((4, 1)));
    let prose_line = source.lines().count() + 1;
    assert_eq!(
        offences(&program, &format!("{source}// prose\n"), excused),
        vec![(prose_line, 1)]
    );
    assert_eq!(
        offences(&program, &format!("// prose\n{source}"), excused),
        vec![(1, 1), (5, 1)]
    );
    let without_place: String = sidecar
        .lines()
        .filter(|line| !line.starts_with("at: "))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(refusal_place(&without_place), None);
    assert_eq!(offences(&program, &source, None), vec![(4, 1)]);
    assert_eq!(offences(&program, &source, Some((4, 2))), vec![(4, 1)]);
    let cases = repo_root().join("conformance/s1-lexical");
    let block = cases.join("block-comment.papx");
    let block_source = fs::read_to_string(&block).expect("block-comment");
    assert_eq!(
        offences(
            &block,
            &block_source.replace("/* one */", "/* one */ /* x */"),
            Some((2, 5))
        ),
        vec![(2, 15), (2, 20)]
    );
    let after_code = cases.join("comment-after-code.papx");
    let after_code_source = fs::read_to_string(&after_code).expect("comment-after-code");
    assert_eq!(
        offences(
            &after_code,
            &after_code_source.replace("// one", "// one /* x */"),
            Some((2, 15))
        ),
        vec![(2, 22), (2, 27)]
    );
}

#[test]
fn a_closing_marker_is_excused_only_after_a_scanned_opening() {
    let program = repo_root().join("conformance/s1-lexical/block-comment.papx");
    let sidecar = fs::read_to_string(program.with_extension("expect")).expect("sidecar");
    let placed_at = |(row, column): Place| -> String {
        sidecar
            .lines()
            .map(|line| {
                if line.starts_with("at:") {
                    format!("at: {row}:{column}\n")
                } else {
                    format!("{line}\n")
                }
            })
            .collect()
    };
    for (source, excused, expected) in [
        ("let s = \"/*\"; */\n", (1, 10), vec![(1, 15)]),
        ("let s = \"/*\"; /* x */\n", (1, 15), vec![]),
    ] {
        let read = refusal_place(&placed_at(excused));
        assert_eq!(read, Some(excused), "{source:?}");
        assert_eq!(offences(&program, source, read), expected, "{source:?}");
    }
}

#[test]
fn a_label_or_lifetime_is_a_name_not_a_literal_prefix() {
    assert_eq!(
        comment_lines(r#"'r: { break 'r"\""; } // hidden"#, Language::Rust),
        vec![1]
    );
    assert_eq!(
        comment_lines(r#"'r: { break 'r"\"" /* hidden */ }"#, Language::Rust),
        vec![1]
    );
    assert_eq!(
        comment_lines(r#"'r: { break 'r"\" // text" }"#, Language::Rust),
        Vec::<usize>::new()
    );
    assert_eq!(
        comment_lines("fn f<'br>(x: &'br str) {} // after", Language::Rust),
        vec![1]
    );
}

#[test]
fn pappaya_strings_follow_s1_8_not_rust() {
    for (source, expected) in [
        (r#"return r"\"*/";"#, vec![]),
        (r#"return r"\""*/;"#, vec![1]),
        ("return \"abc\n// x\n", vec![2]),
        ("return \"abc\\\n// x\n", vec![2]),
        ("return \"abc\r\n// x\r\n", vec![2]),
        ("return \"a\r// x\";\n", vec![]),
        ("return \"a\\\\\"; // x\n", vec![1]),
        ("let c = '/'; // x\n", vec![1]),
        ("let a = '\\x;\n// x\nlet b = 'y';\n", vec![2]),
    ] {
        assert_eq!(
            comment_lines(source, Language::Pappaya),
            expected,
            "{source:?}"
        );
    }
    assert_eq!(
        comment_lines("let s = \"a\\\nb\";\n// x\n", Language::Rust),
        vec![3]
    );
}

#[test]
fn a_comment_after_any_rust_literal_is_found() {
    for literal in [
        r##"r"\""##,
        r##"br"\""##,
        r##"br#"x"#"##,
        r##"cr"\""##,
        r##"cr#"x"#"##,
        r##"b"\"""##,
        r##"c"\"""##,
        r##"b'\''"##,
        r##"b'"'"##,
        r##"'\''"##,
        r##"'"'"##,
        r##"'\u{2f}'"##,
    ] {
        assert_eq!(
            comment_lines(
                &format!("fn f() {{ let _ = {literal}; }} // after\nfn g() {{}}\n"),
                Language::Rust
            ),
            vec![1],
            "{literal}"
        );
        assert_eq!(
            comment_lines(&format!("let _ = {literal};\n// after\n"), Language::Rust),
            vec![2],
            "{literal}"
        );
    }
    assert_eq!(
        comment_lines(r#"let _ = ['\'','"']; // after"#, Language::Rust),
        vec![1]
    );
}

#[test]
fn a_closing_marker_is_a_comment_in_pappaya_and_star_slash_in_rust() {
    assert_eq!(
        comment_lines("    return 1; */", Language::Pappaya),
        vec![1]
    );
    assert_eq!(
        comment_lines(
            "function f() -> Text {\n    return \"*/\";\n}\n",
            Language::Pappaya
        ),
        Vec::<usize>::new()
    );
    assert_eq!(
        comment_lines("let x = a * / b;", Language::Pappaya),
        Vec::<usize>::new()
    );
    assert_eq!(
        comment_lines("let x = a*/b;", Language::Rust),
        Vec::<usize>::new()
    );
    let cases = repo_root().join("conformance/s1-lexical");
    let comment_end = fs::read_to_string(cases.join("comment-end.papx")).expect("comment-end");
    assert!(comment_lines(&comment_end, Language::Pappaya).contains(&2));
    let unknown = fs::read_to_string(cases.join("unknown-character.papx")).expect("fixture");
    let appended_line = unknown.lines().count() + 1;
    assert_eq!(
        comment_lines(&format!("{unknown}*/\n"), Language::Pappaya),
        vec![appended_line]
    );
}

#[test]
fn the_sidecar_position_is_read_by_the_runner() {
    let program = repo_root().join("conformance/s1-lexical/comment-line.papx");
    let source = fs::read_to_string(&program).expect("program");
    let header = fs::read_to_string(program.with_extension("expect")).expect("sidecar");
    let without_place: String = header
        .lines()
        .filter(|line| !line.starts_with("at:"))
        .map(|line| format!("{line}\n"))
        .collect();
    for (place, expected) in [
        ("at: 4:1", Some((4, 1))),
        ("at:4:1", Some((4, 1))),
        ("at: 4 : 1", Some((4, 1))),
        ("at: 4", None),
        ("at: 4:typo", None),
    ] {
        let sidecar = format!("{without_place}{place}\n");
        let excused = refusal_place(&sidecar);
        assert_eq!(excused, expected, "{place}");
        let offences_left = if expected.is_some() {
            vec![]
        } else {
            vec![(4, 1)]
        };
        assert_eq!(
            offences(&program, &source, excused),
            offences_left,
            "{place}"
        );
    }
    assert_eq!(refusal_place(&without_place), None);
}

#[test]
fn a_literal_prefix_needs_a_word_boundary() {
    for source in [
        "let _ = 1r#\"x\"; // hidden\n",
        "let _ = 1br\"\\\"\"; // hidden\n",
        "let _ = 1.0cr\"\\\"\"; // hidden\n",
    ] {
        assert_eq!(comment_lines(source, Language::Rust), vec![1], "{source:?}");
    }
}

#[test]
fn a_word_right_after_a_literal_is_its_suffix() {
    for (source, expected) in [
        ("stringify!(\"x\"r\"\\\"\"); // hidden\n", vec![1]),
        ("stringify!('x'r\"\\\"\"); // hidden\n", vec![1]),
        ("stringify!(b\"x\"br\"\\\"\"); // hidden\n", vec![1]),
        ("stringify!(r\"x\"c\"\\\"\"); // hidden\n", vec![1]),
        ("stringify!(\"x\"br\"\\\"\"); // hidden\n", vec![1]),
        ("stringify!('x'br\"\\\"\"); // hidden\n", vec![1]),
        ("stringify!('r#br\"\\\"\"); // hidden\n", vec![1]),
        ("let _ = (\"x\", r\"a // b\");\n", vec![]),
    ] {
        assert_eq!(
            comment_lines(source, Language::Rust),
            expected,
            "{source:?}"
        );
    }
}

#[test]
fn an_unclosed_escaped_char_does_not_hide_a_comment() {
    for (source, expected) in [
        ("let _ = '\\; // hidden\n", vec![1]),
        ("let _ = b'\\; // hidden\n", vec![1]),
    ] {
        assert_eq!(
            comment_lines(source, Language::Rust),
            expected,
            "{source:?}"
        );
    }
}

#[test]
fn a_clean_shebang_line_is_not_an_offence() {
    for (source, expected) in [
        ("#!/usr/bin/env rust-script\npub fn f() {}\n", vec![]),
        (
            "\u{FEFF}#!/usr/bin/env rust-script\npub fn f() {}\n",
            vec![],
        ),
        ("#!prose\npub fn a() {}\n", vec![]),
        ("\u{FEFF}#!prose\npub fn a() {}\n", vec![]),
        ("#!\"prose\npub fn a() {} // hidden\n", vec![2]),
        ("\u{FEFF}#!\"prose\npub fn a() {} // hidden\n", vec![2]),
        ("\u{FEFF}#![allow(dead_code)]\npub fn a() {}\n", vec![]),
        ("#![doc = \"x\"]\npub fn a() {}\n", vec![1]),
        ("\u{FEFF}#![doc = \"x\"]\npub fn a() {}\n", vec![1]),
    ] {
        assert_eq!(
            comment_lines(source, Language::Rust),
            expected,
            "{source:?}"
        );
    }
}

#[test]
fn rust_may_not_include_code_or_set_a_module_path() {
    for (source, expected) in [
        ("use std::include as inc;\ninc!(\"notes.txt\");\n", vec![1]),
        (
            "macro_rules! m { (; $($r:tt)*) => { #[$($r)*] mod x; }; }\nm!(; path = \"notes.txt\");\n",
            vec![1, 2],
        ),
        ("#[path = \"x.rs\"]\nmod m;\n", vec![1]),
        ("#[path = \"notes.txt\"]\nmod m;\n", vec![1]),
        ("#[cfg_attr(test, path = \"notes.txt\")]\nmod m;\n", vec![1]),
        ("include!(\"generated.rs\");\n", vec![1]),
        ("std::include!(\"x.in\");\n", vec![1]),
        ("let path = \"notes.txt\";\n", vec![1]),
        ("assert!(path == e);\n", vec![]),
        ("f(1, path == 2);\n", vec![]),
        ("let v = vec![path == 2];\n", vec![]),
        ("match x { path => 1 }\n", vec![]),
        ("let p = path;\nlet q = paths;\n", vec![]),
        ("const S: &str = include_str!(\"x\");\n", vec![]),
        ("const B: &[u8] = include_bytes!(\"x\");\n", vec![]),
    ] {
        assert_eq!(
            comment_lines(source, Language::Rust),
            expected,
            "{source:?}"
        );
    }
}
#[test]
fn doc_is_refused_only_as_an_attribute_name() {
    for (source, expected) in [
        (
            "macro_rules! m { ($h:tt $($r:tt)*) => { $h[$($r)*] pub fn e() {} }; }\nm!(# doc = \"hidden prose\");\n",
            vec![1, 2],
        ),
        (
            "macro_rules! m { ($h:tt $d:ident) => { $h[$d = \"hidden prose\"] pub fn e() {} }; }\nm!(# doc);\n",
            vec![1, 2],
        ),
        (
            "macro_rules! m { ($h:tt $b:tt $($r:tt)*) => { $h $b [$($r)*] }; }\nm!(# ! doc = \"hidden prose\");\n",
            vec![1, 2],
        ),
        ("#![r#doc = \"x\"]\npub fn a() {}\n", vec![1]),
        ("#[cfg(doc = \"html\")]\npub fn a() {}\n", vec![]),
        ("#[cfg(doc)]\npub fn a() {}\n", vec![]),
        ("pub fn f(doc: u8) {}\n", vec![]),
        (
            "pub fn ordinary_array(doc: u8) -> [u8; 1] { [doc] }\n",
            vec![],
        ),
        ("stringify!(#[doc = \"only data\"]);\n", vec![1]),
        (
            "macro_rules! strip { (#[doc = $d:expr] $i:item) => { $i }; }\n",
            vec![1],
        ),
        (
            "macro_rules! eq { ($e:tt) => { #[doc $e \"x\"] pub fn c() {} }; }\neq!(=);\n",
            vec![1],
        ),
        (
            "macro_rules! hash { ($b:tt) => { # $b pub fn d() {} }; }\nhash!([doc = \"x\"]);\n",
            vec![1, 2],
        ),
        ("#[doc(hidden)]\npub fn a() {}\n", vec![1]),
        (
            "#[r#cfg_attr(all(), r#doc = \"x\")]\npub fn a() {}\n",
            vec![1],
        ),
        ("#\n!\n[\ndoc = \"x\"]\npub fn a() {}\n", vec![1, 3]),
        ("#\u{200E}!\u{200F}[doc = \"x\"]\npub fn a() {}\n", vec![1]),
        ("let r#doc = 1;\n", vec![]),
        ("#[::doc(hidden)]\npub fn a() {}\n", vec![1]),
        ("#[unsafe(doc(hidden))]\npub fn a() {}\n", vec![1]),
        ("#[cfg_attr(test, doc(hidden))]\npub fn a() {}\n", vec![1]),
        ("let s = \"doc\";\n", vec![]),
        (
            "let docs = 1;\nlet doc_x = docs;\nlet r#docs = doc_x;\n",
            vec![],
        ),
        ("let p = \"doc/mod.rs\";\n", vec![]),
        ("pub const ALL: &[Code] = &[$(Code::$name),+];\n", vec![]),
    ] {
        assert_eq!(
            comment_lines(source, Language::Rust),
            expected,
            "{source:?}"
        );
    }
}

#[test]
fn a_shebang_cannot_hide_a_doc_comment() {
    let witness =
        "#!/usr/bin/env -S rust-script --flag=\"\n/// docs that rustc retains\npub fn f() {}\n";
    assert_eq!(comment_markers(witness, Language::Rust), vec![(2, 1)]);
    assert_eq!(
        comment_markers(&format!("\u{FEFF}{witness}"), Language::Rust),
        vec![(2, 1)]
    );
}

#[test]
fn a_metavariable_cannot_name_an_attribute_or_set_a_value() {
    for (source, expected) in [
        (
            "macro_rules! m { ($p:ident) => { #[$p = \"other.txt\"] mod x; }; }\nm!(path);\n",
            vec![1],
        ),
        ("macro_rules! m { ($p:ident) => { #![$p] }; }\n", vec![1]),
        (
            "macro_rules! m { ($v:ident) => { let w = 1; $v = \"x\"; }; }\n",
            vec![1],
        ),
        (
            "macro_rules! m { ($h:tt $($r:tt)*) => { $h[$($r)*] mod x; }; }\nm!(# deprecated = \"prose\");\n",
            vec![1, 2],
        ),
        (
            "macro_rules! m { ($v:ident) => { $v == 1 && matches!($v, _x => true) }; }\n",
            vec![],
        ),
        ("pub const ALL: &[Code] = &[$(Code::$name),+];\n", vec![]),
    ] {
        assert_eq!(
            comment_lines(source, Language::Rust),
            expected,
            "{source:?}"
        );
    }
}

#[test]
fn an_attribute_may_not_carry_a_value() {
    for (source, expected) in [
        ("#[deprecated = \"prose\"]\npub fn a() {}\n", vec![1]),
        ("#[must_use = \"prose\"]\npub fn a() -> u8 { 1 }\n", vec![1]),
        ("#![crate_name = \"prose\"]\n", vec![1]),
        ("#[serde::rename = \"x\"]\npub struct S;\n", vec![1]),
        (
            "#[cfg_attr(test, deprecated = \"prose\")]\npub fn a() {}\n",
            vec![1],
        ),
        ("#[cfg(feature = \"x\")]\npub fn a() {}\n", vec![]),
        ("#[deprecated(note = \"x\")]\npub fn a() {}\n", vec![]),
        ("#[derive(Debug)]\n#[must_use]\npub struct S;\n", vec![]),
        ("#![allow(dead_code)]\n", vec![]),
    ] {
        assert_eq!(
            comment_lines(source, Language::Rust),
            expected,
            "{source:?}"
        );
    }
}

#[test]
fn an_attribute_may_not_hold_a_macro_fragment() {
    for (source, expected) in [
        (
            "macro_rules! m { ($($r:tt)*) => { #[path $($r)*] mod x; }; }\nm!(= \"notes.txt\");\n",
            vec![1],
        ),
        (
            "macro_rules! m { ($($r:tt)*) => { #[deprecated $($r)*] pub fn a() {} }; }\nm!(= \"prose\");\n",
            vec![1],
        ),
        (
            "macro_rules! m { ($e:tt $v:tt) => { #[deprecated $e $v] pub fn a() {} }; }\nm!(= \"prose\");\n",
            vec![1],
        ),
        (
            "macro_rules! m { ($($r:tt)*) => { #[cfg_attr(all(), path $($r)*)] mod x; }; }\nm!(= \"notes.txt\");\n",
            vec![1],
        ),
        (
            "macro_rules! m { ($($r:tt)*) => { #[unsafe(export_name $($r)*)] pub fn a() {} }; }\n",
            vec![1],
        ),
        (
            "macro_rules! m { ($(#[$a:meta])* $i:item) => { $(#[$a])* $i }; }\n",
            vec![1],
        ),
        (
            "macro_rules! m { ($x:ident) => { let $x = 1; }; }\n",
            vec![1],
        ),
        (
            "macro_rules! m { ($x:ident, $y:expr) => { $x = $y; }; }\n",
            vec![1],
        ),
        (
            "macro_rules! m { ($x:expr) => { #[inline] pub fn a() -> bool { $x == 1 } }; }\n",
            vec![],
        ),
    ] {
        assert_eq!(
            comment_lines(source, Language::Rust),
            expected,
            "{source:?}"
        );
    }
}

#[test]
fn a_value_inside_unsafe_or_after_a_leading_separator_is_refused() {
    for (source, expected) in [
        (
            "#[unsafe(export_name = \"prose\")]\npub fn a() {}\n",
            vec![1],
        ),
        (
            "#[cfg_attr(test, unsafe(export_name = \"x\"))]\npub fn a() {}\n",
            vec![1],
        ),
        ("#[::deprecated = \"x\"]\npub fn a() {}\n", vec![1]),
        ("#[unsafe(no_mangle)]\npub fn a() {}\n", vec![]),
        (
            "#[expect(dead_code, reason = \"kept for the next stage\")]\nfn a() {}\n",
            vec![],
        ),
    ] {
        assert_eq!(
            comment_lines(source, Language::Rust),
            expected,
            "{source:?}"
        );
    }
}

#[test]
fn a_macro_fragment_may_not_open_an_attribute_or_a_valued_group() {
    for (source, expected) in [
        (
            "macro_rules! m { ($h:tt [$i:ident] $e:tt) => { $h [path $e \"notes.txt\"] mod x; }; }\nm!(#[x] =);\n",
            vec![1],
        ),
        (
            "macro_rules! m { ($h:tt [$i:ident] $g:tt) => { $h $g pub fn old() {} }; }\nm!(#[x] [deprecated = \"prose\"]);\n",
            vec![1, 2],
        ),
        ("macro_rules! m { ($a:expr) => { $a[0] }; }\n", vec![1]),
        (
            "macro_rules! m { ($t:ty) => { let v: $t = 1; }; }\n",
            vec![1],
        ),
        ("let a = [x = 1];\n", vec![1]),
        ("let a = [::path = 1];\n", vec![1]),
        (
            "let a = [x, y];\nlet b = [x == y];\nlet c = [0; 4];\nlet d = [Code::A, Code::B];\n",
            vec![],
        ),
        (
            "macro_rules! m { ($v:vis $n:ident) => { $v struct $n; }; }\n",
            vec![],
        ),
    ] {
        assert_eq!(
            comment_lines(source, Language::Rust),
            expected,
            "{source:?}"
        );
    }
}

#[test]
fn a_bracket_group_may_not_hold_a_fragment_and_a_single_value() {
    for (source, expected) in [
        (
            "macro_rules! m { ($($h:tt)? [$i:ident] $($n:ident)*) => { $($h)? [$($n)..=+ = \"hidden prose\"] pub fn old() {} }; }\nm!(#[x] deprecated);\n",
            vec![(1, 66)],
        ),
        (
            "macro_rules! m { ($($h:tt)? [$i:ident] $($n:ident)*) => { $($h)? [$($n)...+ = \"hidden prose\"] pub fn old() {} }; }\nm!(#[x] deprecated);\n",
            vec![(1, 66)],
        ),
        (
            "macro_rules! m { ($($h:tt)? [$i:ident] $($n:ident)*) => { $($h)? [$($n)<<=+ = \"hidden prose\"] pub fn old() {} }; }\nm!(#[x] deprecated);\n",
            vec![(1, 66)],
        ),
        (
            "macro_rules! m { ($($h:tt)? [$i:ident] $($n:ident)*) => { $($h)? [$($n)>>=+ = \"hidden prose\"] pub fn old() {} }; }\nm!(#[x] deprecated);\n",
            vec![(1, 66)],
        ),
        (
            "macro_rules! m { ($($h:tt)? [$i:ident] $($v:expr)?) => { $($h)? [$(deprecated = $v)?] pub fn old() {} }; }\nm!(#[x] \"hidden prose\");\n",
            vec![(1, 65)],
        ),
        (
            "macro_rules! m { ($($h:tt)? [$i:ident] $($n:ident)* $(, $v:expr)?) => { $($h)? [$($n)* $(= $v)?] pub fn old() {} }; }\nm!(#[x] deprecated, \"hidden prose\");\n",
            vec![(1, 80)],
        ),
        (
            "macro_rules! m { ($($h:tt)? [$i:ident] $($n:ident)*) => { $($h)? [$($n)*::example = \"witness\"] pub fn old() {} }; }\nm!(#[x] rustfmt);\n",
            vec![(1, 66)],
        ),
        (
            "macro_rules! m { ($($h:tt)? [$i:ident] $($n:ident)*) => { $($h)? [$($n)* = \"hidden prose\"] pub fn old() {} }; }\nm!(#[x] deprecated);\n",
            vec![(1, 66)],
        ),
        (
            "macro_rules! m { ($($h:tt)? [$i:ident] $($n:ident)*) => { $($h)? [$($n),+ = \"hidden prose\"] pub fn old() {} }; }\nm!(#[x] deprecated);\n",
            vec![(1, 66)],
        ),
        (
            "macro_rules! m { ($($h:tt)? [$i:ident] $($n:tt)*) => { $($h)? [$($n)=*] pub fn old() {} }; }\nm!(#[x] deprecated \"hidden prose\");\n",
            vec![(1, 63)],
        ),
        (
            "macro_rules! m { ($($h:tt)? [$i:ident] $($n:ident)*) => { $($h)? [$($n)::+ = \"hidden prose\"] pub fn old() {} }; }\nm!(#[x] deprecated);\n",
            vec![(1, 66)],
        ),
        (
            "macro_rules! m { ($($h:tt)? [$i:ident] $($n:ident)?) => { $($h)? [cfg_attr(all(), $($n)? = \"hidden prose\")] pub fn old() {} }; }\nm!(#[x] deprecated);\n",
            vec![(1, 66)],
        ),
        (
            "macro_rules! m { ([$($n:ident)* = $v:expr]) => {}; }\n",
            vec![(1, 19)],
        ),
    ] {
        assert_eq!(
            comment_markers(source, Language::Rust),
            expected,
            "{source:?}"
        );
    }
}

#[test]
fn a_bracket_group_with_a_fragment_may_hold_joined_signs_and_braced_values() {
    for source in [
        "macro_rules! m { ($($x:ident),*) => { [$($x)*=*] }; }\n",
        "macro_rules! m { ($($x:expr),*) => { [$($x),*] }; }\n",
        "macro_rules! m { ($($x:ident),*) => { let [$($x),*] = [0; 2]; }; }\n",
        "macro_rules! m { ($($x:expr),*) => { [$($x),* == false] }; }\n",
        "macro_rules! m { ($($name:ident = $id:literal),+) => { pub fn id(code: Code) -> &'static str { [match code { $(Code::$name => $id),+ }][0] } }; }\n",
        "macro_rules! m { ($x:expr) => { [$x, { let a = 1; a }] }; }\n",
    ] {
        assert_eq!(
            comment_markers(source, Language::Rust),
            Vec::<Place>::new(),
            "{source:?}"
        );
    }
}

#[test]
fn only_the_build_output_at_the_repository_root_is_skipped() {
    let repo = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("repo-rules-target-fixture");
    let nested = repo.join("crates/x/src/target");
    let output = repo.join("target/debug");
    fs::create_dir_all(&nested).expect("fixture folders");
    fs::create_dir_all(&output).expect("fixture folders");
    fs::write(nested.join("mod.rs"), "pub fn a() {}\n").expect("fixture file");
    fs::write(output.join("built.rs"), "pub fn a() {}\n").expect("fixture file");
    let scanned = code_files_in(&repo);
    assert!(scanned.contains(&nested.join("mod.rs")));
    assert!(!scanned.contains(&output.join("built.rs")));
}

#[test]
fn a_crate_root_must_be_a_scanned_rust_file() {
    let fixture = r#"{"packages": [{"targets": [
        {"kind": ["lib"], "src_path": "/fixture/crates/a/src/lib.txt"},
        {"kind": ["custom-build"], "src_path": "/fixture/crates/a/build.rs"},
        {"kind": ["bin"], "src_path": "/fixture/crates/a/src/main.rs"}
    ]}]}"#;
    assert_eq!(
        crate_roots_out_of_reach(fixture, &[PathBuf::from("/fixture/crates/a/src/main.rs")]),
        vec![
            "/fixture/crates/a/src/lib.txt".to_string(),
            "/fixture/crates/a/build.rs".to_string(),
        ]
    );
}

#[test]
fn every_crate_root_in_the_workspace_is_scanned() {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(cargo)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(repo_root())
        .output()
        .expect("cargo metadata runs");
    assert!(output.status.success(), "cargo metadata failed");
    let scanned: Vec<PathBuf> = code_files()
        .iter()
        .map(|path| fs::canonicalize(path).expect("scanned file exists"))
        .collect();
    let metadata = String::from_utf8(output.stdout).expect("cargo metadata prints UTF-8");
    assert!(metadata.contains("crates/pappaya-cli/src/main.rs"));
    assert_eq!(
        crate_roots_out_of_reach(&metadata, &scanned),
        Vec::<String>::new()
    );
}

#[test]
fn a_crate_code_folder_holds_only_rust_files() {
    let repo = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("repo-rules-file-fixture");
    let krate = repo.join("crates/x");
    for folder in ["src/inner", "tests/data", "benches", "examples"] {
        fs::create_dir_all(krate.join(folder)).expect("fixture folders");
    }
    for (file, text) in [
        ("Cargo.toml", "[package]\n"),
        ("README.md", "x\n"),
        ("src/README.md", "x\n"),
        ("src/lib.rs", "pub mod inner;\n"),
        ("src/inner/mod.rs", "pub fn a() {}\n"),
        ("src/notes.txt", "prose\n"),
        ("src/inner/rs", "prose\n"),
        ("tests/data/case.json", "{}\n"),
        ("benches/speed.rs", "fn main() {}\n"),
        ("examples/demo.md", "prose\n"),
    ] {
        fs::write(krate.join(file), text).expect("fixture file");
    }
    let mut found = files_that_are_not_rust_in(&repo);
    found.sort();
    assert_eq!(
        found,
        [
            "examples/demo.md",
            "src/inner/rs",
            "src/notes.txt",
            "tests/data/case.json"
        ]
        .map(|file| krate.join(file))
    );
}

#[test]
fn only_the_guide_chapter_folders_may_hold_their_fixtures() {
    let repo = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("repo-rules-chapter-fixtures");
    if let Err(error) = fs::remove_dir_all(&repo)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        panic!("cannot clear {}: {error}", repo.display());
    }
    let cli = repo.join("crates/pappaya-cli");
    let other = repo.join("crates/other");
    for folder in [
        cli.join("tests/chapter-one/inner"),
        cli.join("tests/chapter-two"),
        cli.join("tests/chapter-"),
        cli.join("tests/chapters"),
        cli.join("tests/elsewhere"),
        cli.join("src/chapter-one"),
        other.join("tests/chapter-one"),
    ] {
        fs::create_dir_all(folder).expect("fixture folders");
    }
    for (file, text) in [
        (cli.join("tests/chapter-one/README.md"), "x\n"),
        (cli.join("tests/chapter-one/sum.pap"), "Say 1.\n"),
        (cli.join("tests/chapter-one/sum.expect"), "expect: accept\n"),
        (cli.join("tests/chapter-one/notes.txt"), "prose\n"),
        (cli.join("tests/chapter-one/inner/deep.pap"), "Say 1.\n"),
        (cli.join("tests/chapter-two/loop.pap"), "Say 1.\n"),
        (
            cli.join("tests/chapter-two/loop.expect"),
            "expect: accept\n",
        ),
        (cli.join("tests/chapter-/blank.pap"), "Say 1.\n"),
        (cli.join("tests/chapters/plural.pap"), "Say 1.\n"),
        (cli.join("tests/elsewhere/stray.pap"), "Say 1.\n"),
        (cli.join("tests/loose.pap"), "Say 1.\n"),
        (cli.join("tests/loose.expect"), "expect: accept\n"),
        (cli.join("src/chapter-one/source.pap"), "Say 1.\n"),
        (other.join("tests/chapter-one/sum.pap"), "Say 1.\n"),
    ] {
        fs::write(file, text).expect("fixture file");
    }
    let mut found = files_that_are_not_rust_in(&repo);
    found.sort();
    assert_eq!(
        found,
        [
            other.join("tests/chapter-one/sum.pap"),
            cli.join("src/chapter-one/source.pap"),
            cli.join("tests/chapter-/blank.pap"),
            cli.join("tests/chapter-one/inner/deep.pap"),
            cli.join("tests/chapter-one/notes.txt"),
            cli.join("tests/chapters/plural.pap"),
            cli.join("tests/elsewhere/stray.pap"),
            cli.join("tests/loose.expect"),
            cli.join("tests/loose.pap"),
        ]
    );
}

#[test]
fn only_the_system_library_lists_may_be_text_files_beside_rust() {
    let repo = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("repo-rules-library-lists");
    if let Err(error) = fs::remove_dir_all(&repo)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        panic!("cannot clear {}: {error}", repo.display());
    }
    let lists = repo.join(LIBRARY_LISTS_HOME);
    let other = repo.join("crates/other/tests/system-libraries");
    for folder in [lists.join("inner"), other.clone()] {
        fs::create_dir_all(folder).expect("fixture folders");
    }
    for file in [
        lists.join("README.md"),
        lists.join("aarch64-apple-darwin.txt"),
        lists.join("list.pap"),
        lists.join("inner/deep.txt"),
        other.join("aarch64-apple-darwin.txt"),
    ] {
        fs::write(file, "/usr/lib/libSystem.B.dylib\n").expect("fixture file");
    }
    let mut found = files_that_are_not_rust_in(&repo);
    found.sort();
    assert_eq!(
        found,
        [
            other.join("aarch64-apple-darwin.txt"),
            lists.join("inner/deep.txt"),
            lists.join("list.pap"),
        ]
    );
}

#[test]
fn grammar_fixtures_are_confined_to_their_folder_and_file_types() {
    let work = pappaya_cli::conformance::Workspace::create_in(&std::env::temp_dir()).unwrap();
    let root = work.folder();
    let home = root.join("crates/pappaya-cli/tests/grammar-gap-programs");
    let allowed = [
        ".gitattributes",
        "task.papx",
        "task.out",
        "settings.txt",
        "orders.json",
    ]
    .map(|name| home.join(name));
    let denied = [
        root.join("crates/other/tests/grammar-gap-programs/task.papx"),
        home.join("nested/task.papx"),
        home.join("task.pap"),
        home.join("tool.sh"),
    ];
    for path in allowed.iter().chain(&denied) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
    let mut found = files_that_are_not_rust_in(root);
    found.sort();
    assert_eq!(found, denied);
    assert!(code_files_in(root).contains(&home.join("task.papx")));
    #[cfg(unix)]
    {
        let link = home.join("alias.json");
        std::os::unix::fs::symlink(home.join("orders.json"), &link).unwrap();
        assert!(files_that_are_not_rust_in(root).contains(&link));
    }
}

#[test]
fn only_the_front_door_inventory_may_be_toml_beside_rust() {
    let work = pappaya_cli::conformance::Workspace::create_in(&std::env::temp_dir()).unwrap();
    let root = work.folder();
    let allowed = root.join("crates/pappaya-cli/tests/front-door-claims.toml");
    let denied = [
        root.join("crates/other/tests/front-door-claims.toml"),
        root.join("crates/pappaya-cli/src/front-door-claims.toml"),
        root.join("crates/pappaya-cli/tests/front-door.toml"),
        root.join("crates/pappaya-cli/tests/nested/front-door-claims.toml"),
    ];
    for path in std::iter::once(&allowed).chain(&denied) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
    let mut found = files_that_are_not_rust_in(root);
    found.sort();
    assert_eq!(found, denied);
}

#[test]
fn every_file_in_a_crate_code_folder_is_rust() {
    assert_eq!(
        files_that_are_not_rust_in(&repo_root()),
        Vec::<PathBuf>::new()
    );
}

#[test]
fn no_comments_in_the_github_or_community_files() {
    let offenders: Vec<String> = github_files()
        .into_iter()
        .chain(COMMUNITY_FILES.iter().map(|name| repo_root().join(name)))
        .filter(|path| {
            let text = fs::read_to_string(path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            has_markup_comment(path, &text)
        })
        .map(|path| path.display().to_string())
        .collect();
    assert!(offenders.is_empty(), "comments found in {offenders:?}");
}

const SHELL_OPERATORS: [char; 7] = [';', '&', '|', '(', ')', '<', '>'];

fn hash_comment_lines(text: &str) -> Vec<usize> {
    match text.strip_prefix("#!") {
        Some(_) => shell_comment_lines(text.find('\n').map_or("", |at| &text[at..]), 1),
        None => shell_comment_lines(text, 1),
    }
}

fn runs_shell_code(flag: &str) -> bool {
    flag.strip_prefix('-').is_some_and(|letters| {
        !letters.is_empty()
            && letters.ends_with('c')
            && letters.chars().all(|c| c.is_ascii_alphabetic())
    })
}

struct ShellScan {
    found: Vec<usize>,
    line: usize,
    quote: Option<char>,
    escaped: bool,
    comment: bool,
    previous: Option<char>,
    word: String,
    last_word: String,
    nested: Option<(usize, String)>,
}

impl ShellScan {
    fn end_word(&mut self) {
        if !self.word.is_empty() {
            self.last_word = std::mem::take(&mut self.word);
        }
    }

    fn keep(&mut self, c: char) {
        if let Some((_, body)) = self.nested.as_mut() {
            body.push(c);
        }
    }

    fn quoted(&mut self, open: char, c: char) {
        if c == open {
            self.quote = None;
            if let Some((start, body)) = self.nested.take() {
                self.found.extend(shell_comment_lines(&body, start));
            }
        } else if open == '"' && c == '\\' {
            self.escaped = true;
        } else {
            self.keep(c);
        }
    }

    fn unquoted(&mut self, c: char) {
        let starts_word = self
            .previous
            .is_none_or(|p| p.is_whitespace() || SHELL_OPERATORS.contains(&p));
        if c == '\\' {
            self.escaped = true;
            self.word.push(c);
        } else if c == '\'' || c == '"' {
            if starts_word && runs_shell_code(&self.last_word) {
                self.nested = Some((self.line, String::new()));
            }
            self.quote = Some(c);
            self.word.push(c);
        } else if c == '#' && starts_word {
            self.found.push(self.line);
            self.comment = true;
        } else if c.is_whitespace() || SHELL_OPERATORS.contains(&c) {
            self.end_word();
        } else {
            self.word.push(c);
        }
    }

    fn take(&mut self, c: char) {
        if self.comment {
            self.comment = c != '\n';
        } else if self.escaped {
            self.escaped = false;
            self.keep(c);
        } else if let Some(open) = self.quote {
            self.quoted(open, c);
        } else {
            self.unquoted(c);
        }
        if c == '\n' {
            self.line += 1;
        }
        self.previous = Some(c);
    }
}

fn shell_comment_lines(text: &str, first_line: usize) -> Vec<usize> {
    let mut scan = ShellScan {
        found: Vec::new(),
        line: first_line,
        quote: None,
        escaped: false,
        comment: false,
        previous: None,
        word: String::new(),
        last_word: String::new(),
        nested: None,
    };
    for c in text.chars() {
        scan.take(c);
    }
    scan.found
}

fn script_and_config_files() -> Vec<String> {
    tracked_files()
        .into_iter()
        .filter(|path| {
            (path.starts_with("ci/") && !path.ends_with(".md"))
                || path == "justfile"
                || path == "rust-toolchain.toml"
        })
        .collect()
}

#[test]
fn no_comments_in_the_scripts_and_their_config() {
    let files = script_and_config_files();
    for expected in [
        "ci/gate.sh",
        "ci/container.sh",
        "ci/steps.sh",
        "ci/Containerfile",
        "ci/required-tests.txt",
        "ci/osv-scanner.sh",
        "ci/osv-scanner.txt",
        "ci/freshness.sh",
        "ci/freshness-report.sh",
        "ci/osv-scanner.toml",
        "ci/fixtures/advisory.lock",
        "ci/fixtures/formatting.lock",
        "ci/fixtures/pre-release.lock",
        "ci/fixtures/runtime-dependency/Cargo.toml",
        "justfile",
        "rust-toolchain.toml",
    ] {
        assert!(
            files.iter().any(|path| path == expected),
            "{expected} is not scanned"
        );
    }
    let offenders: Vec<String> = files
        .iter()
        .flat_map(|path| {
            let text = fs::read_to_string(repo_root().join(path))
                .unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
            hash_comment_lines(&text)
                .into_iter()
                .map(move |line| format!("{path}:{line}"))
        })
        .collect();
    assert!(offenders.is_empty(), "comments found at {offenders:?}");
}

#[test]
fn the_hash_comment_finder_knows_shell_quoting() {
    let none = Vec::<usize>::new();
    assert_eq!(hash_comment_lines("#!/usr/bin/env bash\nset -e\n"), none);
    assert_eq!(hash_comment_lines("#!/usr/bin/env bash\n# a note\n"), [2]);
    assert_eq!(hash_comment_lines("set -e\n# a note\n"), [2]);
    assert_eq!(hash_comment_lines("  # indented\n"), [1]);
    assert_eq!(hash_comment_lines("run x # trailing\n"), [1]);
    assert_eq!(hash_comment_lines("FROM rust\n# note\nRUN x\n"), [2]);
    assert_eq!(hash_comment_lines("channel = \"1.100.1\" # pin\n"), [1]);
    assert_eq!(hash_comment_lines("echo ${#list} $#\n"), none);
    assert_eq!(hash_comment_lines("echo 'a # b'\necho \"c # d\"\n"), none);
    assert_eq!(hash_comment_lines("echo \\# x\n"), none);
    assert_eq!(hash_comment_lines("echo \"a \\\" # b\"\n# c\n"), [2]);
    assert_eq!(hash_comment_lines("echo a#b\n"), none);
}

#[test]
fn a_comment_after_a_shell_operator_is_found() {
    for (text, line) in [
        ("a;# b\n", 1),
        ("a &&# b\n", 1),
        ("a ||# b\n", 1),
        ("a |# b\n", 1),
        ("(a)# b\n", 1),
        ("x\na >#b\n", 2),
        ("a <# b\n", 1),
        ("RUN a \\\n    &&# b\n", 2),
    ] {
        assert_eq!(hash_comment_lines(text), [line], "{text:?}");
    }
}

#[test]
fn a_comment_inside_shell_passed_to_bash_c_is_found() {
    assert_eq!(
        hash_comment_lines("bash -c '\n  x=${y#z}\n  # a note\n'\n"),
        [3]
    );
    assert_eq!(hash_comment_lines("sh -c 'a; # b'\n"), [1]);
    assert_eq!(hash_comment_lines("bash -euc \"a\n# b\"\n"), [2]);
    assert_eq!(
        hash_comment_lines("docker run img bash -c 'a\n  b # c\n'\n"),
        [2]
    );
    assert_eq!(
        hash_comment_lines("bash -c \"echo \\\" # x\\\"\"\n"),
        Vec::<usize>::new()
    );
    assert_eq!(
        hash_comment_lines("bash -c 'echo ${#a} \"# not\"'\n"),
        Vec::<usize>::new()
    );
    assert_eq!(
        hash_comment_lines("printf -- '%s # x'\n"),
        Vec::<usize>::new()
    );
    assert_eq!(
        hash_comment_lines("bash -c 'a' '# argument'\n"),
        Vec::<usize>::new()
    );
}

#[test]
fn the_markup_comment_finder_knows_markdown_and_yaml() {
    let md = Path::new("a.md");
    assert!(has_markup_comment(md, "text <!-- x -->"));
    assert!(!has_markup_comment(md, "# Heading"));
    assert!(!has_markup_comment(md, "See [the guide](#guide).\n"));
    for definition in [
        "Text.\n\n[//]: # (internal)\n",
        "[note]: #\n",
        "Text.\n\n[comment]: <> (internal)\n",
        "Text.\n\n[c]: <> (shown)\n",
        "Text.\n\n[todo]: /README.md \"internal: fix later\"\n",
        "Read [the guide][guide].\n\n[guide]: /docs/README.md\n",
        "[a]: /README.md \"[b]\"\n[b]: /README.md \"[a] note\"\n",
        "> quoted\n\n   [x]: /README.md\n",
        "```\ncode\n```\n[x]: /README.md\n",
        "> [x]: /README.md\n",
        "> > [x]: /README.md\n",
        "[a\nlabel]: /README.md\n",
        "> ```\n\n[x]: /README.md\n",
        "- a\n   ```\n[x]: /README.md\n",
    ] {
        assert!(has_markup_comment(md, definition), "{definition}");
    }
    for clean in [
        "```text\n[c]: <> (shown)\n```\n",
        "> ```\n> [c]: <> (shown)\n> ```\n",
        "- a\n\n   ```\n   [c]: <> (shown)\n   ```\n",
        "~~~~\n[x]: /README.md\n~~~\n~~~~\n",
        "A [link](/README.md): see it.\n",
        "``` a`b\n[x]: /README.md\n",
        "     [x]: /README.md\n",
        "    [x]: /README.md\n",
        "See a[b]: c.\n",
        "> ```\nText\n[x]: /README.md\n",
        "```\n[x]: /README.md\n",
    ] {
        assert!(!has_markup_comment(md, clean), "{clean}");
    }
    for name in ["a.yml", "a.yaml"] {
        let file = Path::new(name);
        for comment in [
            "# x\n",
            "on: push\n  # x\n",
            "on: push\n# internal\n",
            "key: value # x\n",
            "name: Demo # note\n",
            "key: it's here # x\n",
            "key: 'a # b'\n",
            "\"key\": 'v # w'\n",
            "key: &a \"v # w\"\n",
            "list: [a, 'b # c']\n",
            "value: \"one\n  # Heading\"\n",
            "description: this is a plain\n  'scalar # hidden\nname: x'\n",
            "value: |\n  # A heading\nname: x # after the block\n",
            "value: |\n    # Heading\n  # editorial note\n",
            "value: |2\n    indented\n# after the block\n",
            "value: |2\n    indented\n  # scalar text\nname: x\n",
            "- value: |2\n      text\n    # text\n",
            "description: |0\n# hidden\n",
            "key: |10\n # hidden\n",
            "key: >3\n   text\n",
            "? key: |2\n    text\n  # editorial note\n: x\n",
            "? key\n: x\n",
            "- ? key\n  : x\n",
            "- value: |2\n      text\n  # hidden\n",
            "  - run: |\n      echo\n    # hidden\n",
            "key: !!str |\n  text # not\n",
            "value: \"a\n  b: |\n    c\"\n    # real comment\nname: x\n",
            "value: \"one\n  two\"\n",
            "value: 'it''s\n  more'\n",
            "label: say \"hi\n",
            "  - run: |\n      echo # text\n",
            "  - run: |\n      echo a\n      # a note\n    name: x\n",
            "run: |\n  a;# b\n",
            "run: |\n  bash -c '\n    # inside\n  '\n",
            "- name: x\n  run: >\n    a # b\n",
            "run: |-\n  a\n\n  # last\n",
        ] {
            assert!(has_markup_comment(file, comment), "{name}: {comment}");
        }
        for clean in [
            "on: push\n",
            "name: \"#1\"\n",
            "url: https://x.dev/#top\n",
            "value: |\n  # A heading\n\n  text # more\nname: x\n",
            "  - value: >-\n      # folded\n",
            "key: ?value\n",
            "key: it's here\n",
            "name: \"a \\\" b\"\n",
            "name: 'it''s'\n",
            "value: |\n  say \"hi\n",
            "  - run: |\n      echo \"a # b\" ${#x}\n",
            "  - run: |\n      echo 'c # d'\n    name: x\n",
        ] {
            assert!(!has_markup_comment(file, clean), "{name}: {clean}");
        }
    }
}

fn layout_names(readme: &str) -> Vec<String> {
    readme
        .lines()
        .skip_while(|line| line.trim() != "## Repository layout")
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .filter_map(|line| line.strip_prefix("| "))
        .filter_map(|row| row.split(" | ").next())
        .flat_map(|cell| {
            cell.split('`')
                .skip(1)
                .step_by(2)
                .map(|name| name.trim_end_matches('/').to_owned())
                .collect::<Vec<_>>()
        })
        .collect()
}

fn tracked_files() -> Vec<String> {
    let output = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(repo_root())
        .output()
        .expect("git runs");
    assert!(output.status.success(), "git ls-files fails");
    output
        .stdout
        .split(|b| *b == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect()
}

fn tracked_root_entries() -> Vec<String> {
    let names: BTreeSet<String> = tracked_files()
        .iter()
        .map(|path| path.split('/').next().unwrap_or_default().to_owned())
        .collect();
    names.into_iter().collect()
}

#[test]
fn the_readme_layout_names_every_tracked_root_entry() {
    let readme = fs::read_to_string(repo_root().join("README.md")).expect("README.md");
    let named = layout_names(&readme);
    let missing: Vec<String> = tracked_root_entries()
        .into_iter()
        .filter(|entry| !named.contains(entry))
        .collect();
    assert!(
        missing.is_empty(),
        "the README layout does not name {missing:?}"
    );
    assert!(
        !layout_names(&readme.replace("| `Cargo.toml`, `Cargo.lock` |", "| `Cargo.lock` |"))
            .contains(&"Cargo.toml".to_owned())
    );
}

const REFUSED_NOTE_FIXTURES: [&str; 1] = ["spec/english-conformance/e1-slash-note-refused.pap"];

fn english_comment_lines(source: &str) -> Vec<usize> {
    let mut lines = Vec::new();
    let mut inside_text = false;
    for (number, line) in source.lines().enumerate() {
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        let mut found = false;
        while i < chars.len() {
            match (chars[i], inside_text) {
                ('"', _) => inside_text = !inside_text,
                ('\\', true) => i += 1,
                ('/', false) if matches!(chars.get(i + 1), Some('/' | '*')) => found = true,
                _ => {}
            }
            i += 1;
        }
        if found {
            lines.push(number + 1);
        }
    }
    lines
}

fn english_files() -> Vec<PathBuf> {
    dirs_under(&repo_root(), &CODE_ROOTS)
        .into_iter()
        .flat_map(|dir| entries(&dir).into_iter().map(move |name| dir.join(name)))
        .filter(|file| file.extension().is_some_and(|ext| ext == "pap"))
        .collect()
}

#[test]
fn no_notes_in_exact_english_code() {
    let mut offenders = Vec::new();
    for file in english_files() {
        let source = fs::read_to_string(&file)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", file.display()));
        let lines = english_comment_lines(&source);
        let fixture = REFUSED_NOTE_FIXTURES
            .iter()
            .any(|f| file == repo_root().join(f));
        match (fixture, lines.is_empty()) {
            (true, true) => offenders.push(format!(
                "{} is kept as a note the reader refuses, but holds none",
                file.display()
            )),
            (true, false) => {}
            (false, _) => {
                offenders.extend(
                    lines
                        .iter()
                        .map(|line| format!("{}:{line}", file.display())),
                );
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "comments are not allowed in code; the code is the comment:\n{}",
        offenders.join("\n")
    );
}

const PROOF_WORDS: [&str; 5] = ["prove", "proves", "proved", "proven", "proof"];
const PROOF_FREE_FOLDERS: [&str; 1] = ["spec"];
const PROOF_FREE_FILE: &str = "SECURITY.md";

fn proof_words(text: &str) -> Vec<(usize, String)> {
    text.lines()
        .enumerate()
        .flat_map(|(index, line)| {
            line.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .filter(|word| PROOF_WORDS.contains(&word.to_lowercase().as_str()))
                .map(move |word| (index + 1, word.to_owned()))
        })
        .collect()
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()))
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    files
}

fn proof_free_files(repo: &Path) -> Vec<PathBuf> {
    dirs_under(repo, &PROOF_FREE_FOLDERS)
        .into_iter()
        .flat_map(|dir| files_in(&dir))
        .chain([repo.join(PROOF_FREE_FILE)])
        .collect()
}

fn shown_from(repo: &Path, path: &Path) -> String {
    path.strip_prefix(repo)
        .unwrap_or(path)
        .display()
        .to_string()
}

#[test]
fn the_spec_and_the_security_policy_claim_no_proof() {
    let repo = repo_root();
    let found: Vec<String> = proof_free_files(&repo)
        .into_iter()
        .flat_map(|path| {
            let bytes =
                fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            let shown = shown_from(&repo, &path);
            proof_words(&String::from_utf8_lossy(&bytes))
                .into_iter()
                .map(move |(line, word)| format!("{shown}:{line}: {word}"))
        })
        .collect();
    assert!(
        found.is_empty(),
        "the checker checks a program and makes no proof; say checks, accepts or tests:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_proof_word_finder_matches_whole_words_in_any_case() {
    let text = "The checker proves it.\nProof-of-concept, PROVEN, proved.\nimproves prover proofs prove_it disproved\nprove";
    let found = proof_words(text);
    assert_eq!(
        found,
        [
            (1, "proves".to_owned()),
            (2, "Proof".to_owned()),
            (2, "PROVEN".to_owned()),
            (2, "proved".to_owned()),
            (4, "prove".to_owned()),
        ]
    );
}

#[test]
fn the_proof_word_scan_reads_every_tracked_spec_file_and_the_security_policy() {
    let repo = repo_root();
    let scanned: BTreeSet<String> = proof_free_files(&repo)
        .iter()
        .map(|path| shown_from(&repo, path))
        .collect();
    let missed: Vec<String> = tracked_files()
        .into_iter()
        .filter(|path| {
            path == PROOF_FREE_FILE
                || PROOF_FREE_FOLDERS
                    .iter()
                    .any(|folder| path.starts_with(&format!("{folder}/")))
        })
        .filter(|path| !scanned.contains(path))
        .collect();
    assert!(missed.is_empty(), "the proof word scan misses {missed:?}");
    assert!(scanned.contains("spec/README.md"));
}

const ENTRY_HEADERS: [&str; 5] = ["File", "Files", "Entry", "Folder", "Crate"];

fn cells(row: &str) -> Vec<&str> {
    row.trim()
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

fn entries_named_in_tables(readme: &str) -> Vec<String> {
    let mut named = Vec::new();
    let mut listing: Option<usize> = None;
    let mut header_next = true;
    for line in readme.lines() {
        if !line.starts_with('|') {
            header_next = true;
            listing = None;
            continue;
        }
        let row = cells(line);
        if header_next {
            listing = row.iter().position(|cell| ENTRY_HEADERS.contains(cell));
            header_next = false;
            continue;
        }
        let Some(cell) = listing.and_then(|column| row.get(column)) else {
            continue;
        };
        if !cell.starts_with("---") {
            named.extend(
                cell.split('`')
                    .skip(1)
                    .step_by(2)
                    .map(|name| name.trim_end_matches('/').to_string())
                    .chain(linked_entries(cell))
                    .collect::<BTreeSet<_>>(),
            );
        }
    }
    named
}

fn linked_entries(cell: &str) -> Vec<String> {
    cell.split("](")
        .skip(1)
        .filter_map(|rest| rest.split(')').next())
        .filter(|target| !target.contains("://") && !target.starts_with(['#', '.']))
        .filter_map(|target| target.split(['/', '#']).next())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

const RUNTIME_SOURCES: &str = "crates/pappaya-rt/src";
const UNSAFE_HEADING: &str = "## `unsafe` code";

fn relative_rust_files(folder: &Path) -> Vec<String> {
    let mut files: Vec<String> = dirs_from(vec![folder.to_path_buf()])
        .into_iter()
        .flat_map(|dir| entries(&dir).into_iter().map(move |name| dir.join(name)))
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "rs"))
        .map(|path| {
            path.strip_prefix(folder)
                .expect("a file under the folder walked")
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect();
    files.sort();
    files
}

fn unsafe_places(folder: &Path) -> Vec<String> {
    let mut places = Vec::new();
    for file in relative_rust_files(folder) {
        let source = fs::read_to_string(folder.join(&file)).expect("a runtime source");
        let mut at = 0;
        for token in tokenize(&source, FrontmatterAllowed::No) {
            let end = at + token.len as usize;
            if matches!(token.kind, TokenKind::Ident) && &source[at..end] == "unsafe" {
                places.push(format!("{file}:{}", source[..at].matches('\n').count() + 1));
            }
            at = end;
        }
    }
    places
}

fn listed_unsafe_places(readme: &str) -> Vec<String> {
    readme
        .split_once(UNSAFE_HEADING)
        .map_or("", |(_, after)| after)
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .skip(2)
        .filter_map(|row| {
            cells(row)
                .first()
                .map(|place| place.trim_matches('`').to_string())
        })
        .collect()
}

#[test]
fn every_unsafe_in_the_runtime_has_one_row_in_its_readme() {
    let folder = repo_root().join(RUNTIME_SOURCES);
    let found = unsafe_places(&folder);
    let readme = fs::read_to_string(folder.join("README.md")).expect("the runtime's README");
    let listed = listed_unsafe_places(&readme);
    assert_eq!(
        found,
        listed,
        "{} `unsafe` in {RUNTIME_SOURCES}, {} rows under {UNSAFE_HEADING:?} in its README",
        found.len(),
        listed.len()
    );
}

#[test]
fn each_integration_test_is_listed_exactly_once_in_its_readme() {
    for folder in [
        "crates/pappaya-bench/tests",
        "crates/pappaya-cases/tests",
        "crates/pappaya-check/tests",
        "crates/pappaya-cli/tests",
        "crates/pappaya-english/tests",
        "crates/pappaya-interp/tests",
        "crates/pappaya-resolved/tests",
        "crates/pappaya-rt/tests",
        "crates/pappaya-rust/tests",
        "crates/pappaya-syntax/tests",
    ] {
        let dir = repo_root().join(folder);
        let readme = fs::read_to_string(dir.join("README.md")).unwrap();
        let mut listed = entries_named_in_tables(&readme);
        listed.retain(|name| name.ends_with(".rs"));
        listed.sort();
        let mut tests = entries(&dir);
        tests.retain(|name| name.ends_with(".rs"));
        assert_eq!(listed, tests, "{folder}/README.md");
    }
}

#[test]
fn every_readme_names_only_entries_that_exist() {
    let mut problems = Vec::new();
    for dir in governed_dirs() {
        let Ok(text) = fs::read_to_string(dir.join("README.md")) else {
            continue;
        };
        let present = entries(&dir);
        for name in entries_named_in_tables(&text) {
            if name != "README.md" && !present.contains(&name) {
                problems.push(format!(
                    "{} names `{name}`, which is not in its folder",
                    dir.join("README.md").display()
                ));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn a_link_label_and_its_target_name_one_entry_per_row() {
    let readme = "| File | What |\n|---|---|\n| [`a.rs`](a.rs) | x |\n| `a.rs` | y |\n";
    assert_eq!(entries_named_in_tables(readme), ["a.rs", "a.rs"]);
}

#[test]
fn a_linked_entry_is_an_entry_named() {
    let readme = "| File | What |\n|---|---|\n| [ghost.rs](ghost.rs) | x |\n| [docs](docs/README.md), `a.rs` | y |\n| [web](https://x.org/a) | z |\n";
    assert_eq!(
        entries_named_in_tables(readme),
        ["ghost.rs", "a.rs", "docs"]
    );
}

#[test]
fn the_english_comment_scanner_sees_through_texts() {
    assert_eq!(
        english_comment_lines("Say \"a // b\".\n// a note\nSay \"\\\"\". /* x */\n"),
        vec![2, 3]
    );
}

#[test]
fn every_tracked_top_level_folder_is_governed_or_excluded_with_its_issue() {
    let governed: BTreeSet<&str> = CODE_ROOTS
        .iter()
        .chain(&DOCUMENT_ROOTS)
        .copied()
        .filter(|root| !root.contains('/'))
        .collect();
    let excluded: BTreeSet<&str> = OUTSIDE_THE_README_RULE
        .iter()
        .map(|(root, _)| *root)
        .collect();
    let folders: BTreeSet<String> = tracked_root_entries()
        .into_iter()
        .filter(|entry| repo_root().join(entry).is_dir())
        .collect();
    let named: BTreeSet<String> = governed
        .union(&excluded)
        .map(|root| (*root).to_owned())
        .collect();
    assert_eq!(folders, named);
    let readme = fs::read_to_string(repo_root().join("README.md")).expect("the root README");
    for (root, issue) in OUTSIDE_THE_README_RULE {
        let folder = format!("| `{root}/` | ");
        let reason = format!("Outside the README rule ({issue}). |");
        assert!(
            readme
                .lines()
                .any(|row| row.starts_with(&folder) && row.ends_with(&reason)),
            "the root README must name `{root}/` and {issue} in one row"
        );
    }
}

fn string_literals(source: &str) -> Vec<String> {
    let mut literals = Vec::new();
    let mut offset = 0;
    for token in tokenize(source, FrontmatterAllowed::No) {
        let length = token.len as usize;
        if matches!(token.kind, TokenKind::Literal { .. }) {
            literals.push(source[offset..offset + length].to_string());
        }
        offset += length;
    }
    literals
}

fn names_cargo_fmt_or_clippy(literal: &str) -> bool {
    let banned = ["cargo", "fmt", "clippy", "rustfmt"];
    literal
        .to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|word| banned.contains(&word))
}

fn gates_problems(source: &str) -> Vec<String> {
    let mut problems: Vec<String> = string_literals(source)
        .into_iter()
        .filter(|literal| names_cargo_fmt_or_clippy(literal))
        .map(|literal| format!("names {literal}"))
        .collect();
    if source.contains("env!(\"CARGO\")") || source.contains("var(\"CARGO") {
        problems.push("reads the CARGO variable, so it can start cargo".to_string());
    }
    let starts = source.matches("Command::new(").count();
    let starts_git = source.matches("Command::new(\"git\")").count();
    if starts != 1 || starts_git != 1 {
        problems.push(format!(
            "starts {starts} process(es), {starts_git} of them git; it may start only git, in one place"
        ));
    }
    problems
}

const GATES_FILE: &str = "crates/pappaya-cli/tests/gates.rs";

const REMOVED_FORMAT_CHECK: &str = r#"
fn cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

#[test]
fn the_code_is_formatted() {
    let output = Command::new(cargo()).args(["fmt", "--all", "--", "--check"]).output().unwrap();
    assert!(output.status.success());
}
"#;

const REMOVED_CLIPPY_CHECK: &str = r#"
#[test]
fn clippy_finds_nothing() {
    let args = ["clippy", "--quiet", "--workspace", "--all-targets", "--", "-D", "warnings"];
    let output = Command::new(env!("CARGO")).env("CARGO_TARGET_DIR", repo_root().join("target/gates")).args(args).output().unwrap();
    assert!(output.status.success());
}
"#;

#[test]
fn the_gates_test_starts_only_git_and_never_cargo() {
    let source = fs::read_to_string(repo_root().join(GATES_FILE)).expect("gates.rs is readable");
    assert_eq!(
        gates_problems(&source),
        Vec::<String>::new(),
        "{GATES_FILE}: fmt and Clippy run once, in ci/steps.sh, not inside cargo test"
    );
}

#[test]
fn restoring_either_removed_cargo_check_in_the_gates_test_fails() {
    let source = fs::read_to_string(repo_root().join(GATES_FILE)).expect("gates.rs is readable");
    for (what, restored) in [
        ("cargo fmt", REMOVED_FORMAT_CHECK),
        ("cargo clippy", REMOVED_CLIPPY_CHECK),
    ] {
        let problems = gates_problems(&format!("{source}{restored}"));
        assert!(!problems.is_empty(), "restoring {what} is not caught");
    }
    let shelled = source.replace("Command::new(\"git\")", "Command::new(\"sh\")");
    assert!(
        !gates_problems(&shelled).is_empty(),
        "starting sh is not caught"
    );
}

#[test]
fn the_string_literal_scan_finds_cargo_fmt_and_clippy() {
    let found =
        string_literals(r#"run(&cargo(), &["fmt", "--all"]); let c = "clippy"; let n = 1;"#);
    assert_eq!(found, ["\"fmt\"", "\"--all\"", "\"clippy\"", "1"]);
    let flagged: Vec<&str> = [
        "\"fmt\"",
        "\"cargo-clippy\"",
        "\"rustfmt\"",
        "\"cargo fmt\"",
    ]
    .into_iter()
    .filter(|literal| names_cargo_fmt_or_clippy(literal))
    .collect();
    assert_eq!(flagged.len(), 4);
    assert!(!names_cargo_fmt_or_clippy("\"CARGO_MANIFEST_DIR\""));
    assert!(!names_cargo_fmt_or_clippy("\"--check\""));
}

fn markdown(text: &str) -> impl Iterator<Item = (Event<'_>, Range<usize>)> {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_TASKLISTS;
    Parser::new_ext(text, options).into_offset_iter()
}

fn cells_written(row: &str) -> usize {
    let row = row.trim_end();
    let row = row.strip_prefix('|').unwrap_or(row);
    let mut cells = 1;
    let mut after_backslash = false;
    let mut last_was_pipe = false;
    for c in row.chars() {
        last_was_pipe = c == '|' && !after_backslash;
        if last_was_pipe {
            cells += 1;
        }
        after_backslash = c == '\\';
    }
    cells - usize::from(last_was_pipe)
}

fn starts_its_line_with_a_pipe(text: &str, at: usize) -> bool {
    let line_start = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
    line_start == at && text[at..].starts_with('|')
}

fn refused_table_rows(text: &str) -> Vec<usize> {
    let line_of = |at: usize| text[..at].matches('\n').count() + 1;
    let mut columns = 0;
    let mut in_head = false;
    let mut refused = Vec::new();
    for (event, range) in markdown(text) {
        match event {
            Event::Start(Tag::TableHead) => {
                in_head = true;
                columns = 0;
                let delimiter = text[range.start..]
                    .find('\n')
                    .map_or(text.len(), |newline| range.start + newline + 1);
                for line in [range.start, delimiter] {
                    if !starts_its_line_with_a_pipe(text, line.min(text.len())) {
                        refused.push(line_of(line.min(text.len())));
                    }
                }
            }
            Event::End(TagEnd::TableHead) => in_head = false,
            Event::Start(Tag::TableCell) if in_head => columns += 1,
            Event::Start(Tag::TableRow)
                if !starts_its_line_with_a_pipe(text, range.start)
                    || cells_written(&text[range.clone()]) > columns =>
            {
                refused.push(line_of(range.start));
            }
            _ => {}
        }
    }
    refused
}

fn rendered_cells(text: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for (event, _) in markdown(text) {
        match event {
            Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(Vec::new()),
            Event::Start(Tag::TableCell) => rows
                .last_mut()
                .expect("a cell sits in a row")
                .push(String::new()),
            Event::Text(piece) | Event::Code(piece) => {
                if let Some(cell) = rows.last_mut().and_then(|row| row.last_mut()) {
                    cell.push_str(&piece);
                }
            }
            _ => {}
        }
    }
    rows
}

#[test]
fn a_pipe_inside_a_readme_table_cell_is_escaped() {
    assert_eq!(
        refused_table_rows(
            "| a | b |\n| --- | --- |\n| x | `p|q` |\n| x | `p\\|q` |\n| x | y |\n| z |\n"
        ),
        [3]
    );
    let doubled = "| a | b |\n| --- | --- |\n| x | a\\\\|b |\n| x | a\\\\\\|b |\n";
    assert_eq!(refused_table_rows(doubled), [] as [usize; 0]);
    assert_eq!(
        rendered_cells(doubled),
        [["a", "b"], ["x", "a|b"], ["x", "a\\|b"]]
    );
    let truncated = "| a | b |\n| --- | --- |\n| x | a|b |\n";
    assert_eq!(refused_table_rows(truncated), [3]);
    assert_eq!(rendered_cells(truncated), [["a", "b"], ["x", "a"]]);
    let trailing = "| a | b |\n| --- | --- |\n| x | y |\u{a0}\n";
    assert_eq!(refused_table_rows(trailing), [] as [usize; 0]);
    assert_eq!(rendered_cells(trailing), [["a", "b"], ["x", "y"]]);
    let nonbreaking = "| a | b |\n| --- | --- |\n\u{a0}| x | y |\n";
    assert_eq!(refused_table_rows(nonbreaking), [3]);
    assert_eq!(rendered_cells(nonbreaking), [["a", "b"], ["\u{a0}", "x"]]);
    for lead in [" ", "   ", "    ", "\t"] {
        let row = format!("| a | b |\n| --- | --- |\n{lead}| x | y |\n");
        assert_eq!(refused_table_rows(&row), [3], "{lead:?}");
    }
    let quoted = "> | a | b |\n> |---|---|\n>     | x | y |\n";
    assert_eq!(refused_table_rows(quoted), [1, 2, 3]);
    let listed = "- item\n\n  | a | b |\n  | --- | --- |\n  | x | y |\n";
    assert_eq!(refused_table_rows(listed), [3, 4, 5]);
    let unpiped = "a | b\n--- | ---\nx | y\n";
    assert_eq!(refused_table_rows(unpiped), [1, 2, 3]);
    let readmes = governed_dirs()
        .into_iter()
        .map(|dir| dir.join("README.md"))
        .chain([repo_root().join("README.md")]);
    let problems: Vec<String> = readmes
        .filter_map(|readme| {
            let text = fs::read_to_string(&readme)
                .unwrap_or_else(|err| panic!("{}: {err}", readme.display()));
            let rows = refused_table_rows(&text);
            (!rows.is_empty()).then(|| format!("{}: {rows:?}", readme.display()))
        })
        .collect();
    assert_eq!(problems, [] as [String; 0]);
}

#[test]
fn hostile_readmes_get_a_report_and_never_a_panic() {
    let readme = fs::read_to_string(repo_root().join("README.md")).expect("README.md");
    let pieces = [
        "https://example.org/~",
        "www.x/",
        "https://\u{e9}.example/",
        "]",
        "[",
        "(",
        ")",
        "`",
        "*",
        "<",
        ">",
        "\u{a0}",
        "\\",
        "&amp;",
        "    ",
        "\t",
        "> ",
        "| a | b |\n| --- | --- |\n",
        "```\n",
        "\n",
    ];
    let places: Vec<usize> = (0..readme.len())
        .step_by(readme.len() / 40 + 1)
        .filter(|at| readme.is_char_boundary(*at))
        .collect();
    let mut checked = 0;
    for at in &places {
        for piece in pieces {
            let hostile = format!("{}{piece}{}", &readme[..*at], &readme[*at..]);
            let tables = std::panic::catch_unwind(|| refused_table_rows(&hostile));
            assert!(
                tables.is_ok(),
                "the README gate panicked at {at} with {piece:?}"
            );
            checked += 1;
        }
    }
    assert!(checked > 0, "no README mutations ran");
    assert_eq!(checked, places.len() * pieces.len());
}
