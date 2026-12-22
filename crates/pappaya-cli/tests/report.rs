mod command;
mod common;

use std::panic::catch_unwind;
use std::path::Path;

use common::{Scratch, text};

use pappaya_cli::colour::Colour;
use pappaya_cli::report::{Excerpts, painted_block, painted_blocks, shown};
use pappaya_diag::{Code, Span, default_ignorable, diag, shown_as_it_is};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

fn at(line: u32, col: u32, end_col: u32) -> pappaya_diag::Diagnostic {
    diag(
        Code::TypeMismatch,
        Span {
            line,
            col,
            end_line: line,
            end_col,
            origin: 0,
            node: 0,
            sentence: None,
        },
        "m",
    )
}

fn marks(source: &str, line: u32, col: u32, end_col: u32) -> String {
    let block = painted_block(
        Path::new("a.papx"),
        source,
        &at(line, col, end_col),
        Colour::Plain,
    );
    block.lines().last().expect("a marks line").to_string()
}

#[test]
fn marks_line_up_under_double_width_characters() {
    assert_eq!(
        marks("let s = \"日本語\" + 1;", 1, 17, 18),
        "  |                    ^"
    );
    assert_eq!(
        marks("let s = \"日本語\";", 1, 9, 14),
        "  |         ^^^^^^^^"
    );
    assert_eq!(
        marks("let e = \"👍\" + 1;", 1, 15, 16),
        "  |                ^"
    );
}

#[test]
fn marks_measure_a_sequence_as_one_shape() {
    assert_eq!(
        marks("let s = \"\u{1f44d}\u{1f3fd}\" + 1;", 1, 16, 17),
        "  |                ^"
    );
    assert_eq!(
        marks("let s = \"\u{1f44d}\u{1f3fd}\";", 1, 9, 13),
        "  |         ^^^^"
    );
}

#[test]
fn marks_skip_characters_that_take_no_width() {
    assert_eq!(
        marks("let s = \"e\u{301}\" + 1;", 1, 16, 17),
        "  |               ^"
    );
}

#[test]
fn a_span_on_marks_with_no_width_is_marked_on_the_character_they_join() {
    assert_eq!(marks("a\u{65e5}\u{301}b", 1, 3, 4), "  |  ^^");
    assert_eq!(marks("ab\u{301}c", 1, 3, 4), "  |  ^");
    assert_eq!(marks("\u{231a}\u{fe0e}x", 1, 2, 3), "  | ^");
}

#[test]
fn a_mark_with_no_width_after_a_tab_or_at_the_start_is_marked_where_it_stands() {
    assert_eq!(marks("\treturn\t\u{301};", 1, 9, 10), "  | \t      \t^");
    assert_eq!(marks("\u{301}", 1, 1, 2), "  | ^");
}

#[test]
fn tabs_and_plain_text_keep_their_marks() {
    assert_eq!(marks("\tlet x = 1;", 1, 6, 7), "  | \t    ^");
    assert_eq!(marks("let x = 1;", 1, 5, 6), "  |     ^");
}

#[test]
fn every_block_in_a_report_shows_its_own_line() {
    let lines = 50_000;
    let source: String = (0..lines).map(|n| format!("let x{n} = 1;\n")).collect();
    let file = Path::new("big.papx");
    let wanted: Vec<u32> = (1..=lines).rev().collect();
    let diagnostics: Vec<_> = wanted.iter().map(|&line| at(line, 5, 6)).collect();
    let rendered: Vec<String> =
        painted_blocks(file, &source, &diagnostics, Colour::Plain).collect();
    assert_eq!(rendered.len(), wanted.len());
    for (block, line) in rendered.iter().zip(&wanted) {
        let number = line.to_string();
        let gutter = " ".repeat(number.len());
        assert_eq!(
            block,
            &format!(
                "big.papx:{line}:5: E0100 (R1) m\n{gutter} |\n{number} | let x{} = 1;\n{gutter} |     ^",
                line - 1
            )
        );
    }
    let mut excerpts = Excerpts::painted(file, &source, Colour::Plain);
    for diagnostic in [&diagnostics[0], &diagnostics[lines as usize / 2]] {
        assert_eq!(
            excerpts.block(diagnostic),
            painted_block(file, &source, diagnostic, Colour::Plain)
        );
    }
}

#[test]
fn no_diagnostics_make_no_blocks() {
    assert_eq!(
        painted_blocks(Path::new("a.papx"), "let x = 1;\n", &[], Colour::Plain).count(),
        0
    );
}

#[test]
fn a_span_that_ends_on_an_earlier_line_panics() {
    let reversed = pappaya_diag::Diagnostic {
        span: Span {
            line: 2,
            col: 1,
            end_line: 1,
            end_col: 1,
            origin: 0,
            node: 0,
            sentence: None,
        },
        ..at(2, 1, 1)
    };
    let caught =
        catch_unwind(|| painted_block(Path::new("a.papx"), "a\nb", &reversed, Colour::Plain));
    let message = caught.expect_err("a reversed span is a bug");
    assert_eq!(
        message.downcast_ref::<&str>(),
        Some(&"a span ends on or after the line it starts on")
    );
}

#[test]
fn a_c1_control_shows_as_its_code_point_and_the_marks_cover_it_whole() {
    let block = painted_block(
        Path::new("a.papx"),
        "a\u{85}b + 1",
        &at(1, 5, 6),
        Colour::Plain,
    );
    assert_eq!(block.lines().nth(2), Some("1 | a<U+0085>b + 1"));
    assert_eq!(block.lines().nth(3), Some("  |            ^"));
    let block = painted_block(
        Path::new("a.papx"),
        "a\u{85}b + 1",
        &at(1, 2, 3),
        Colour::Plain,
    );
    assert_eq!(block.lines().nth(3), Some("  |  ^^^^^^^^"));
}

#[test]
fn delete_shows_as_its_control_picture() {
    let block = painted_block(
        Path::new("a.papx"),
        "a\u{7f}b + 1",
        &at(1, 5, 6),
        Colour::Plain,
    );
    assert_eq!(block.lines().nth(2), Some("1 | a\u{2421}b + 1"));
    assert_eq!(block.lines().nth(3), Some("  |     ^"));
}

const LINE_SEPARATOR: char = '\u{2028}';
const PARAGRAPH_SEPARATOR: char = '\u{2029}';

const BIDI_CONTROLS_AND_SEPARATORS: [char; 14] = [
    '\u{61c}',
    '\u{200e}',
    '\u{200f}',
    '\u{202a}',
    '\u{202b}',
    '\u{202c}',
    '\u{202d}',
    '\u{202e}',
    '\u{2066}',
    '\u{2067}',
    '\u{2068}',
    '\u{2069}',
    LINE_SEPARATOR,
    PARAGRAPH_SEPARATOR,
];

#[test]
fn bidi_controls_and_line_and_paragraph_separators_show_as_a_replacement_character() {
    for raw in BIDI_CONTROLS_AND_SEPARATORS {
        let source = format!("a{raw}b + 1");
        let block = painted_block(Path::new("a.papx"), &source, &at(1, 5, 6), Colour::Plain);
        assert_eq!(block.lines().nth(2), Some("1 | a\u{fffd}b + 1"), "{raw:?}");
        assert_eq!(block.lines().nth(3), Some("  |     ^"), "{raw:?}");
        assert!(!block.contains(raw), "{raw:?}");
        assert_eq!(marks(&source, 1, 2, 3), "  |  ^", "{raw:?}");
    }
}

#[test]
fn program_text_in_the_heading_and_the_fix_is_shown_as_in_the_excerpt() {
    let controls = [
        ('\u{1b}', "\u{241b}"),
        ('\u{7}', "\u{2407}"),
        ('\u{9b}', "<U+009B>"),
        ('\u{85}', "<U+0085>"),
        ('\u{7f}', "\u{2421}"),
    ];
    let others = BIDI_CONTROLS_AND_SEPARATORS.map(|raw| (raw, "\u{fffd}"));
    for (raw, shown) in controls.into_iter().chain(others) {
        let mut diagnostic = at(1, 1, 2);
        diagnostic.message = format!("unknown character `{raw}`");
        diagnostic.fix = Some(pappaya_diag::Fix {
            message: format!("remove `{raw}`"),
            edits: Vec::new(),
        });
        let block = painted_block(
            Path::new("a.papx"),
            &raw.to_string(),
            &diagnostic,
            Colour::Plain,
        );
        let lines: Vec<&str> = block.lines().collect();
        assert!(
            lines[0].ends_with(&format!(") unknown character `{shown}`")),
            "{raw:?}: {}",
            lines[0]
        );
        assert_eq!(lines[2], format!("1 | {shown}"), "{raw:?}");
        assert_eq!(lines[4], format!("  = fix: remove `{shown}`"), "{raw:?}");
        assert!(!block.contains(raw), "{raw:?}");
    }
}

#[test]
fn check_shows_a_control_or_format_character_in_the_heading_as_in_the_excerpt() {
    for (raw, shown) in [
        ('\u{1b}', "\u{241b}"),
        ('\u{7}', "\u{2407}"),
        ('\u{9b}', "<U+009B>"),
        ('\u{e0041}', "\u{fffd}"),
        ('\u{200b}', "\u{fffd}"),
    ] {
        let (status, stderr) = diagnosed("check", &format!("let S = 1; {raw}[31m\n"));
        assert_eq!(status, Some(3), "{raw:?}");
        let code = format!("U+{:04X}", u32::from(raw));
        assert_eq!(
            stderr.lines().next(),
            Some(format!("cr.papx:1:12: P0003 (S1) unknown character `{shown}` ({code})").as_str()),
            "{raw:?}"
        );
        assert!(!stderr.contains(raw), "{raw:?}: {stderr:?}");
    }
}

#[test]
fn an_unknown_joiner_or_selector_is_named_by_its_code_point() {
    for (raw, code) in [
        ('\u{200c}', "U+200C"),
        ('\u{200d}', "U+200D"),
        ('\u{fe0e}', "U+FE0E"),
        ('\u{fe0f}', "U+FE0F"),
    ] {
        let (status, stderr) = diagnosed("check", &format!("let S = a{raw}b;\n"));
        assert_eq!(status, Some(3), "{raw:?}");
        let heading = stderr.lines().next().expect("a heading");
        assert!(
            heading.ends_with(&format!("P0003 (S1) unknown character `{raw}` ({code})")),
            "{raw:?}: {heading}"
        );
    }
}

#[test]
fn check_json_escapes_c1_bidi_and_format_characters_and_decodes_to_them() {
    let scratch = Scratch::new();
    for (raw, escaped) in [
        ('\u{e0041}', "\\udb40\\udc41"),
        ('\u{85}', "\\u0085"),
        ('\u{202e}', "\\u202e"),
        ('\u{200b}', "\\u200b"),
        ('\u{3164}', "\\u3164"),
        ('\u{115f}', "\\u115f"),
        ('\u{34f}', "\\u034f"),
        ('\u{180b}', "\\u180b"),
    ] {
        let file = scratch.file(
            &format!("unseen-{:x}.papx", u32::from(raw)),
            &format!("let S = 1; {raw}\n"),
        );
        let out = command::pappaya()
            .args(["check", "--json"])
            .arg(&file)
            .output()
            .expect("pappaya runs");
        assert_eq!(out.status.code(), Some(3), "{raw:?}");
        let document: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid JSON");
        assert_eq!(
            document["diagnostics"][0]["message"],
            format!("unknown character `{raw}` (U+{:04X})", u32::from(raw)),
            "{document}"
        );
        let written = String::from_utf8(out.stdout).expect("UTF-8");
        assert!(written.contains(&format!("`{escaped}`")), "{written:?}");
        assert!(!written.contains(raw), "{written:?}");
    }
}

const FORMAT_CHARACTERS: [(u32, u32); 21] = [
    (0xad, 0xad),
    (0x600, 0x605),
    (0x61c, 0x61c),
    (0x6dd, 0x6dd),
    (0x70f, 0x70f),
    (0x890, 0x891),
    (0x8e2, 0x8e2),
    (0x180e, 0x180e),
    (0x200b, 0x200f),
    (0x202a, 0x202e),
    (0x2060, 0x2064),
    (0x2066, 0x206f),
    (0xfeff, 0xfeff),
    (0xfff9, 0xfffb),
    (0x110bd, 0x110bd),
    (0x110cd, 0x110cd),
    (0x13430, 0x1343f),
    (0x1bca0, 0x1bca3),
    (0x1d173, 0x1d17a),
    (0xe0001, 0xe0001),
    (0xe0020, 0xe007f),
];

fn excerpt_of(raw: char) -> String {
    let block = painted_block(
        Path::new("a.papx"),
        &format!("a{raw}b + 1"),
        &at(1, 2, 3),
        Colour::Plain,
    );
    block.lines().nth(2).expect("an excerpt line").to_string()
}

const KEPT_FOR_EMOJI: [char; 4] = ['\u{200c}', '\u{200d}', '\u{fe0e}', '\u{fe0f}'];

fn in_ranges(ranges: &[(u32, u32)], c: char) -> bool {
    ranges
        .iter()
        .any(|&(first, last)| (first..=last).contains(&u32::from(c)))
}

fn every_character() -> impl Iterator<Item = char> {
    (0..=0x10ffff).filter_map(char::from_u32)
}

fn hidden(c: char) -> bool {
    in_ranges(&FORMAT_CHARACTERS, c) || default_ignorable(c)
}

fn beside_a_hidden_one(c: char) -> bool {
    [u32::from(c).checked_sub(1), u32::from(c).checked_add(1)]
        .into_iter()
        .flatten()
        .filter_map(char::from_u32)
        .any(hidden)
}

#[test]
fn default_ignorable_matches_every_unicode_17_scalar() {
    let data = include_str!("../../../spec/unicode-17/DerivedCoreProperties.txt");
    assert_eq!(
        pappaya_rust::inputs::digest_of(data.as_bytes()),
        "24c7fed1195c482faaefd5c1e7eb821c5ee1fb6de07ecdbaa64b56a99da22c08"
    );
    assert!(data.starts_with("# DerivedCoreProperties-17.0.0.txt\n"));
    let mut expected = vec![false; 0x110000];
    let mut rows = 0;
    for line in data.lines() {
        let fields = line.split('#').next().unwrap();
        let Some((points, property)) = fields.split_once(';') else {
            continue;
        };
        if property.trim() != "Default_Ignorable_Code_Point" {
            continue;
        }
        let points = points.trim();
        let (first, last) = points.split_once("..").unwrap_or((points, points));
        let first = usize::from_str_radix(first, 16).unwrap();
        let last = usize::from_str_radix(last, 16).unwrap();
        expected[first..=last].fill(true);
        rows += 1;
    }
    assert_eq!(rows, 27);
    assert_eq!(expected.iter().filter(|&&set| set).count(), 4174);
    for c in every_character() {
        assert_eq!(
            default_ignorable(c),
            expected[c as usize],
            "U+{:04X}",
            c as u32
        );
    }
}

#[test]
fn the_shared_default_ignorable_list_is_the_regex_crates() {
    let property = regex::Regex::new(r"^\p{Default_Ignorable_Code_Point}$").unwrap();
    for c in every_character() {
        assert_eq!(
            default_ignorable(c),
            property.is_match(c.encode_utf8(&mut [0; 4])),
            "{c:?}"
        );
    }
}

#[test]
fn every_format_and_default_ignorable_character_but_four_shows_as_a_replacement_character() {
    for raw in every_character().filter(|&c| hidden(c)) {
        let expected = if KEPT_FOR_EMOJI.contains(&raw) {
            format!("1 | a{raw}b + 1")
        } else {
            "1 | a\u{fffd}b + 1".to_string()
        };
        assert_eq!(excerpt_of(raw), expected, "{raw:?}");
    }
    for raw in every_character().filter(|&c| !hidden(c) && beside_a_hidden_one(c)) {
        if raw != PARAGRAPH_SEPARATOR && !raw.is_control() {
            assert_eq!(excerpt_of(raw), format!("1 | a{raw}b + 1"), "{raw:?}");
        }
    }
}

#[test]
fn format_characters_show_as_a_replacement_character_in_the_heading_and_the_excerpt() {
    for raw in [
        '\u{e0041}',
        '\u{200b}',
        '\u{feff}',
        '\u{ad}',
        '\u{180e}',
        '\u{2060}',
        '\u{fff9}',
        '\u{3164}',
        '\u{115f}',
        '\u{34f}',
        '\u{180b}',
    ] {
        let source = format!("a{raw}b + 1");
        let mut diagnostic = at(1, 2, 3);
        diagnostic.message = format!("unknown character `{raw}`");
        let block = painted_block(Path::new("a.papx"), &source, &diagnostic, Colour::Plain);
        let lines: Vec<&str> = block.lines().collect();
        assert!(
            lines[0].ends_with(") unknown character `\u{fffd}`"),
            "{raw:?}: {}",
            lines[0]
        );
        assert_eq!(lines[2], "1 | a\u{fffd}b + 1", "{raw:?}");
        assert_eq!(lines[3], "  |  ^", "{raw:?}");
        assert!(!block.contains(raw), "{raw:?}");
        assert_eq!(marks(&source, 1, 5, 6), "  |     ^", "{raw:?}");
    }
}

#[test]
fn a_span_past_the_end_of_its_line_is_marked_after_the_last_character() {
    for (col, end_col) in [(3, 5), (6, 7), (3, 4), (3, 3)] {
        assert_eq!(marks("ab", 1, col, end_col), "  |   ^", "{col}..{end_col}");
    }
    assert_eq!(marks("ab", 1, 2, 9), "  |  ^", "2..9");
}

fn diagnosed(command: &str, source: &str) -> (Option<i32>, String) {
    let scratch = Scratch::new();
    let file = scratch.file("cr.papx", source);
    let out = command::pappaya()
        .arg(command)
        .arg(&file)
        .output()
        .expect("pappaya runs");
    (
        out.status.code(),
        text(&out.stderr).replace(&*file.to_string_lossy(), "cr.papx"),
    )
}

#[test]
fn a_bare_carriage_return_at_the_end_of_a_file_is_reported_not_a_panic() {
    for (source, heading, wanted) in [
        ("function\r", "cr.papx:2:1: P0001", "  | ^"),
        ("function main() {\r", "cr.papx:2:1: P0001", "  | ^"),
        ("\"abc\r", "cr.papx:1:1: P0002", "  | ^^^^"),
    ] {
        for command in ["check", "run"] {
            let (status, stderr) = diagnosed(command, source);
            assert_eq!(status, Some(3), "{command} {source:?}: {stderr}");
            assert!(
                stderr.starts_with(heading),
                "{command} {source:?}: {stderr}"
            );
            assert_eq!(
                stderr.trim_end().lines().last(),
                Some(wanted),
                "{command} {source:?}: {stderr}"
            );
            assert!(
                !stderr.contains("panicked"),
                "{command} {source:?}: {stderr}"
            );
        }
    }
    assert_eq!(marks("function\r", 1, 10, 10), "  |         ^");
}

#[test]
fn a_mark_covers_the_whole_shape_its_span_starts_and_ends_in() {
    assert_eq!(marks("return \u{231a}\u{fe0e};", 1, 8, 9), "  |        ^");
    assert_eq!(marks("\u{231a}\u{fe0e}xy", 1, 2, 5), "  | ^^^");
    assert_eq!(marks("\u{644}\u{627}x", 1, 2, 4), "  |  ^^");
    assert_eq!(marks("\u{1f44d}\u{1f3fd}", 1, 2, 2), "  | ^");
    for (line, spans, wanted) in [
        (
            "return \u{1f44d}\u{1f3fd};",
            &[(8, 9), (9, 10)][..],
            "  |        ^^",
        ),
        (
            "\u{1f469}\u{200d}\u{1f4bb}",
            &[(1, 2), (2, 3), (3, 4)][..],
            "  | ^^",
        ),
        ("\u{1f1fa}\u{1f1f8}x", &[(1, 2), (2, 3)][..], "  | ^^"),
        ("\u{1f1fa}\u{1f1f8}x", &[(2, 4)][..], "  | ^^^"),
    ] {
        for &(col, end_col) in spans {
            assert_eq!(
                marks(line, 1, col, end_col),
                wanted,
                "{line} {col}..{end_col}"
            );
        }
    }
}

#[test]
fn check_marks_a_whole_emoji_when_the_lexer_reports_its_first_character() {
    for (source, heading, wanted) in [
        (
            "function main() -> Int {\nreturn \u{1f44d}\u{1f3fd};\n}\n",
            "cr.papx:2:8: P0003",
            "  |        ^^",
        ),
        (
            "\u{1f469}\u{200d}\u{1f4bb}\n",
            "cr.papx:1:1: P0003",
            "  | ^^",
        ),
        ("\u{1f1fa}\u{1f1f8}\n", "cr.papx:1:1: P0003", "  | ^^"),
    ] {
        let (status, stderr) = diagnosed("check", source);
        assert_eq!(status, Some(3), "{stderr}");
        assert!(stderr.starts_with(heading), "{stderr}");
        assert_eq!(stderr.trim_end().lines().last(), Some(wanted), "{stderr}");
    }
}

#[test]
fn check_marks_one_cell_for_each_arabic_or_lisu_letter_its_span_covers() {
    for source in ["x\u{644}\u{627}\n", "x\u{a4f9}\u{a4fc}\n"] {
        let (status, stderr) = diagnosed("check", source);
        assert_eq!(status, Some(3), "{stderr}");
        assert!(stderr.starts_with("cr.papx:1:1: P0003"), "{stderr}");
        assert_eq!(stderr.trim_end().lines().last(), Some("  | ^^"), "{stderr}");
        let excerpt = format!("1 | {}", source.trim_end());
        assert_eq!(stderr.lines().nth(2), Some(excerpt.as_str()), "{stderr}");
        let scratch = Scratch::new();
        let file = scratch.file("cr.papx", source);
        let out = command::pappaya()
            .args(["check", "--json"])
            .arg(&file)
            .output()
            .expect("pappaya runs");
        let document: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid JSON");
        let found = &document["diagnostics"][0];
        assert_eq!(found["code"], "P0003", "{document}");
        assert_eq!(
            (&found["span"]["col"], &found["span"]["end_col"]),
            (&serde_json::json!(1), &serde_json::json!(3)),
            "{document}"
        );
    }
}

#[test]
fn check_marks_both_cells_of_a_tifinagh_letter_and_its_joiner() {
    for source in [
        "\u{2d4f}\u{2d7f}\u{2d3e}\n",
        "\u{2d4f}\u{2d7f}\u{2d3e}x\n",
        "\u{2d4f}\u{2d7f}\u{2d3e}\u{2d7f}x\n",
    ] {
        let (status, stderr) = diagnosed("check", source);
        assert_eq!(status, Some(3), "{stderr}");
        assert!(stderr.starts_with("cr.papx:1:1: P0003"), "{stderr}");
        assert_eq!(stderr.trim_end().lines().last(), Some("  | ^^"), "{stderr}");
        let scratch = Scratch::new();
        let file = scratch.file("cr.papx", source);
        let out = command::pappaya()
            .args(["check", "--json"])
            .arg(&file)
            .output()
            .expect("pappaya runs");
        let document: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid JSON");
        let found = &document["diagnostics"][0];
        assert_eq!(found["code"], "P0003", "{document}");
        assert_eq!(
            (&found["span"]["col"], &found["span"]["end_col"]),
            (&serde_json::json!(1), &serde_json::json!(2)),
            "{document}"
        );
    }
}

fn caret_range(marked: &str) -> (usize, usize) {
    let marks = marked.strip_prefix("  | ").expect("the margin");
    let from = marks.find('^').expect("at least one caret");
    assert!(marks[..from].chars().all(|c| c == ' '), "{marked:?}");
    assert!(marks[from..].chars().all(|c| c == '^'), "{marked:?}");
    (from, marks.len())
}

#[test]
fn a_ligature_across_clusters_is_drawn_cluster_by_cluster() {
    let tifinagh = "\u{2d4f}\u{2d7f}\u{2d3e}";
    let watch = "\u{231a}\u{fe0e}";
    let mut cases: Vec<(String, u32, u32, &str)> = Vec::new();
    for (col, end, wanted) in [
        (1, 2, "  | ^^"),
        (2, 3, "  | ^^"),
        (3, 4, "  |   ^"),
        (1, 3, "  | ^^"),
        (2, 4, "  | ^^^"),
        (1, 4, "  | ^^^"),
    ] {
        cases.push((tifinagh.to_string(), col, end, wanted));
        cases.push((format!("{tifinagh}x"), col, end, wanted));
    }
    cases.push((format!("{tifinagh}x"), 4, 5, "  |    ^"));
    for (col, wanted) in [(1, "  | ^^^^"), (2, "  | ^^^^"), (3, "  |   ^^")] {
        cases.push((format!("{tifinagh}x"), col, 5, wanted));
    }
    for (col, end) in [(1, 2), (2, 3), (1, 3)] {
        cases.push((watch.to_string(), col, end, "  | ^"));
        cases.push((format!("{watch}x"), col, end, "  | ^"));
        cases.push((format!("x{watch}"), col + 1, end + 1, "  |  ^"));
    }
    cases.push((format!("{watch}x"), 3, 4, "  |  ^"));
    cases.push((format!("{watch}x"), 1, 4, "  | ^^"));
    cases.push((format!("{watch}x"), 2, 4, "  | ^^"));
    cases.push((format!("x{watch}"), 1, 2, "  | ^"));
    cases.push((format!("x{watch}"), 1, 3, "  | ^^"));
    cases.push((format!("x{watch}"), 1, 4, "  | ^^"));
    cases.push((
        "\u{2d4f}\u{2d7f}\u{2d3e}\u{2d7f}x".to_string(),
        1,
        2,
        "  | ^^",
    ));
    cases.push((
        "\u{2d4f}\u{2d7f}\u{2d3e}\u{2d7f}x".to_string(),
        3,
        4,
        "  |   ^^",
    ));
    cases.push((
        "\u{2d4f}\u{2d7f}\u{2d3e}\u{2d7f}x".to_string(),
        5,
        6,
        "  |     ^",
    ));
    cases.push(("\u{644}\u{627}".to_string(), 1, 3, "  | ^^"));
    cases.push(("\u{644}\u{627}".to_string(), 2, 3, "  |  ^"));
    cases.push(("x\u{644}\u{627}".to_string(), 1, 3, "  | ^^"));
    cases.push(("x\u{a4f9}\u{a4fc}".to_string(), 1, 3, "  | ^^"));
    cases.push(("x\u{a4f9}\u{a4fc}".to_string(), 3, 4, "  |   ^"));
    cases.push((
        "\u{1f1fa}\u{1f1f8}\u{1f1fa}\u{200d}\u{1f600}".to_string(),
        1,
        2,
        "  | ^^",
    ));
    cases.push((
        "\u{1f1fa}\u{1f1f8}\u{1f1fa}\u{200d}\u{1f600}".to_string(),
        3,
        5,
        "  |   ^",
    ));
    cases.push((
        "\u{1f1fa}\u{1f1f8}\u{1f1fa}\u{200d}\u{1f600}".to_string(),
        5,
        6,
        "  |    ^^",
    ));
    cases.push((
        "\u{1f600}\u{200d}\u{1f1fa}\u{1f1f8}\u{200d}\u{1f600}".to_string(),
        3,
        5,
        "  |   ^^",
    ));
    cases.push((
        "\u{1f600}\u{200d}\u{1f1fa}\u{1f1f8}\u{200d}\u{1f600}".to_string(),
        1,
        7,
        "  | ^^^^^^",
    ));
    for (line, col, end, wanted) in &cases {
        assert_eq!(marks(line, 1, *col, *end), *wanted, "{line:?} {col}..{end}");
    }
    assert_eq!(cases.len(), 44);
}

#[test]
fn every_touched_cluster_is_marked_by_its_own_width_and_an_empty_span_gets_one_mark() {
    let pieces = [
        "a",
        "\u{301}",
        "\u{1f469}\u{200d}\u{1f4bb}",
        "\u{1f1fa}\u{1f1f8}",
        "\u{644}",
        "\u{627}",
        "\u{65e5}",
        "\u{200d}",
        "\u{a4f9}",
        "\u{a4fc}",
        "\u{2d4f}\u{2d7f}\u{2d3e}",
        "\u{231a}\u{fe0e}",
        "\u{1f44d}\u{1f3fd}",
        "\u{263a}\u{fe0f}",
        "\u{201c}\u{fe01}",
        "\u{16d63}\u{16d67}",
        "\u{34f}",
        "\u{1a15}\u{1a17}\u{200d}\u{1a10}",
        "\u{5d0}",
        "\u{5dc}",
        "\u{1780}\u{17d2}\u{1780}",
        "\u{10c32}",
        "\u{10c03}",
        "\u{2d7f}",
        "\u{2d4f}\u{34f}\u{2d7f}\u{2d3e}",
    ];
    let mut empty = 0;
    let mut no_width = 0;
    let mut wide = 0;
    for first in pieces {
        for second in pieces {
            for third in pieces {
                let line = format!("{first}{second}{third}");
                let shown: String = line
                    .chars()
                    .map(|c| {
                        if ['\u{34f}', '\u{fe01}'].contains(&c) {
                            '\u{fffd}'
                        } else {
                            c
                        }
                    })
                    .collect();
                let mut bounds = vec![0];
                let mut edges = vec![0];
                for cluster in shown.graphemes(true) {
                    bounds.push(bounds.last().expect("a bound") + cluster.chars().count());
                    edges.push(edges.last().expect("an edge") + cluster.width());
                }
                let length = *bounds.last().expect("a bound");
                let cluster_of = |index: usize| bounds.iter().rposition(|&bound| bound <= index);
                for start in 0..=length {
                    for end in start..=length {
                        let col = u32::try_from(start + 1).expect("fits");
                        let end_col = u32::try_from(end + 1).expect("fits");
                        let marked = marks(&line, 1, col, end_col);
                        let case = format!("{line:?} {col}..{end_col}: {marked:?}");
                        let first_cluster = cluster_of(start).expect("a cluster");
                        let from = edges[first_cluster];
                        let wanted = if start == end {
                            empty += 1;
                            (from, from + 1)
                        } else {
                            let last_cluster = cluster_of(end - 1).expect("a cluster");
                            let to = edges[last_cluster + 1];
                            if to == from {
                                no_width += 1;
                                (from, from + 1)
                            } else {
                                wide += 1;
                                (from, to)
                            }
                        };
                        assert_eq!(caret_range(&marked), wanted, "{case}");
                    }
                }
            }
        }
    }
    assert_eq!((empty, no_width, wide), (96_250, 1_412, 268_513));
}

#[test]
fn a_line_beyond_the_file_prints_the_heading_alone() {
    let block = painted_block(Path::new("a.papx"), "a\n", &at(9, 0, 0), Colour::Plain);
    assert_eq!(block, "a.papx:9:0: E0100 (R1) m");
}

#[test]
fn a_span_that_runs_onto_a_later_line_is_marked_to_the_end_of_its_first() {
    let running = pappaya_diag::Diagnostic {
        span: Span {
            line: 1,
            col: 3,
            end_line: 2,
            end_col: 1,
            origin: 0,
            node: 0,
            sentence: None,
        },
        ..at(1, 3, 3)
    };
    let block = painted_block(Path::new("a.papx"), "abcd\nef", &running, Colour::Plain);
    assert_eq!(block.lines().last(), Some("  |   ^^"));
}

#[test]
fn a_column_of_zero_or_an_end_before_the_start_panics() {
    for (col, end_col, message) in [
        (0, 1, "lines and columns start at 1"),
        (1, 0, "lines and columns start at 1"),
        (3, 2, "a span on one line ends at or after its start"),
    ] {
        let caught = catch_unwind(|| marks("abcd", 1, col, end_col));
        let payload = caught.expect_err("a bad span is a bug");
        let text = payload
            .downcast_ref::<&str>()
            .map(ToString::to_string)
            .or_else(|| payload.downcast_ref::<String>().cloned());
        assert_eq!(text.as_deref(), Some(message), "{col}..{end_col}");
    }
    let caught = catch_unwind(|| marks("abcd", 0, 1, 2));
    let payload = caught.expect_err("a line of 0 is a bug");
    assert_eq!(
        payload.downcast_ref::<String>().map(String::as_str),
        Some("lines and columns start at 1")
    );
}

#[test]
fn a_report_renders_each_block_only_when_it_is_asked_for() {
    let diagnostics = [at(1, 1, 2), at(1, 0, 0)];
    let mut report = painted_blocks(Path::new("a.papx"), "ab\n", &diagnostics, Colour::Plain);
    assert_eq!(
        report.next().as_deref(),
        Some("a.papx:1:1: E0100 (R1) m\n  |\n1 | ab\n  | ^")
    );
}

#[test]
fn a_character_is_shown_as_it_is_exactly_when_the_shared_rule_says_so() {
    let differing: Vec<u32> = (0..=u32::from(char::MAX))
        .filter_map(char::from_u32)
        .filter(|c| {
            let written = c.to_string();
            (shown(&written) == written) != shown_as_it_is(*c)
        })
        .map(u32::from)
        .collect();
    assert!(differing.is_empty(), "{differing:x?}");
}
