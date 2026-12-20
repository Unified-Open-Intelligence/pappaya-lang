mod random;

use std::num::NonZeroU64;

use pappaya_cli::colour::Colour;
use pappaya_cli::diff::{Destination, file_patch, unified};
use random::Random;

fn plain(old: &str, new: &str) -> String {
    unified(old, new, "f.papx", Destination::Patch)
}

#[test]
fn no_change_prints_nothing() {
    assert_eq!(plain("a\nb\n", "a\nb\n"), "");
    assert_eq!(plain("", ""), "");
}

#[test]
fn a_changed_line_shows_removal_before_addition_with_three_lines_of_context() {
    let old = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
    let new = "1\n2\n3\n4\nfive\n6\n7\n8\n9\n";
    assert_eq!(
        plain(old, new),
        "--- f.papx\n+++ f.papx\t(formatted)\n@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+five\n 6\n 7\n 8\n"
    );
}

fn numbered(changed: &[usize]) -> String {
    (1..=20)
        .map(|n| {
            if changed.contains(&n) {
                format!("changed {n}\n")
            } else {
                format!("{n}\n")
            }
        })
        .collect()
}

#[test]
fn distant_changes_make_separate_hunks_and_near_ones_merge() {
    let shown = plain(&numbered(&[]), &numbered(&[2, 19]));
    assert_eq!(shown.matches("@@ ").count(), 2, "{shown}");
    assert!(
        shown.contains("@@ -1,5 +1,5 @@\n 1\n-2\n+changed 2\n 3\n"),
        "{shown}"
    );
    assert!(shown.contains("@@ -16,5 +16,5 @@\n"), "{shown}");
    let near = plain(&numbered(&[]), &numbered(&[2, 8]));
    assert_eq!(near.matches("@@ ").count(), 1, "{near}");
    assert!(near.contains("@@ -1,11 +1,11 @@\n"), "{near}");
}

#[test]
fn single_line_ranges_drop_the_count_and_empty_ranges_say_zero() {
    assert_eq!(
        plain("", "a\n"),
        "--- f.papx\n+++ f.papx\t(formatted)\n@@ -0,0 +1 @@\n+a\n"
    );
    assert_eq!(
        plain("a\n", ""),
        "--- f.papx\n+++ f.papx\t(formatted)\n@@ -1 +0,0 @@\n-a\n"
    );
}

#[test]
fn a_missing_final_newline_is_marked() {
    assert_eq!(
        plain("a", "a\n"),
        "--- f.papx\n+++ f.papx\t(formatted)\n@@ -1 +1 @@\n-a\n\\ No newline at end of file\n+a\n"
    );
}

#[test]
fn colour_paints_headers_hunks_and_changed_lines_but_not_context() {
    let shown = unified(
        "a\nb\n",
        "a\nc\n",
        "f.papx",
        Destination::Display(Colour::Ansi),
    );
    assert_eq!(
        shown,
        "\x1b[1m--- f.papx\x1b[0m\n\x1b[1m+++ f.papx (formatted)\x1b[0m\n\x1b[36m@@ -1,2 +1,2 @@\x1b[0m\n a\n\x1b[31m-b\x1b[0m\n\x1b[32m+c\x1b[0m\n"
    );
}

#[test]
fn a_patch_carries_no_colour_and_keeps_control_characters_as_they_are() {
    let patch = unified("a\n\tb\n", "a\n\tc\n", "f.papx", Destination::Patch);
    assert!(!patch.contains('\x1b'), "{patch:?}");
    assert!(patch.contains("-\tb\n+\tc\n"), "{patch:?}");
}

fn lines(random: &mut Random) -> Vec<String> {
    let count = random.below(12);
    (0..count)
        .map(|_| ["a", "b", "c"][random.below(3)].to_owned())
        .collect()
}

fn longest_common(old: &[String], new: &[String]) -> usize {
    let mut table = vec![vec![0; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            table[i][j] = if old[i] == new[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    table[0][0]
}

fn range(text: &str) -> (usize, usize) {
    match text.split_once(',') {
        Some((start, count)) => (start.parse().unwrap(), count.parse().unwrap()),
        None => (text.parse().unwrap(), 1),
    }
}

fn first_line(start: usize, count: usize) -> usize {
    if count == 0 { start } else { start - 1 }
}

fn check_hunks(shown: &str, old: &[String], new: &[String]) -> usize {
    let mut changed = 0;
    let mut lines = shown.lines().skip(2).peekable();
    while let Some(header) = lines.next() {
        let inner = header
            .strip_prefix("@@ -")
            .and_then(|rest| rest.strip_suffix(" @@"))
            .unwrap_or_else(|| panic!("a hunk header, got {header:?}"));
        let (before, after) = inner.split_once(" +").expect("two ranges");
        let (old_start, old_count) = range(before);
        let (new_start, new_count) = range(after);
        let (mut was, mut now) = (Vec::new(), Vec::new());
        while let Some(line) = lines.next_if(|line| !line.starts_with("@@")) {
            let (sign, body) = line.split_at(1);
            match sign {
                " " => {
                    was.push(body.to_owned());
                    now.push(body.to_owned());
                }
                "-" => {
                    was.push(body.to_owned());
                    changed += 1;
                }
                "+" => {
                    now.push(body.to_owned());
                    changed += 1;
                }
                _ => panic!("an unexpected line {line:?}"),
            }
        }
        let from = first_line(old_start, old_count);
        assert_eq!(was, old[from..from + old_count]);
        let from = first_line(new_start, new_count);
        assert_eq!(now, new[from..from + new_count]);
    }
    changed
}

#[test]
fn every_diff_is_minimal_and_its_hunks_match_both_texts() {
    let mut random =
        Random::new(NonZeroU64::new(0x9e37_79b9_7f4a_7c15).expect("a seed that is not zero"));
    for _ in 0..5_000 {
        let (old, new) = (lines(&mut random), lines(&mut random));
        let joined = |lines: &[String]| {
            lines
                .iter()
                .map(|line| format!("{line}\n"))
                .collect::<String>()
        };
        let shown = plain(&joined(&old), &joined(&new));
        let changed = if shown.is_empty() {
            0
        } else {
            check_hunks(&shown, &old, &new)
        };
        assert_eq!(
            changed,
            old.len() + new.len() - 2 * longest_common(&old, &new),
            "{old:?} -> {new:?}:\n{shown}"
        );
    }
}

#[test]
fn a_long_file_with_scattered_changes_is_diffed_without_a_size_limit() {
    let old: String = (0..20_000).map(|n| format!("line {n}\n")).collect();
    let new = old
        .replace("line 5000\n", "changed\n")
        .replace("line 15000\n", "changed\n");
    let shown = plain(&old, &new);
    assert_eq!(shown.matches("@@ ").count(), 2);
    let removed = shown
        .lines()
        .filter(|line| line.starts_with('-') && !line.starts_with("---"));
    assert_eq!(removed.count(), 2);
}

#[test]
fn a_terminal_sees_control_characters_as_pictures_and_a_patch_keeps_their_bytes() {
    let old = "say(\"\u{7}\");\n";
    let new = "say( \"\u{7}\" );\n";
    let terminal = unified(old, new, "f.papx", Destination::Display(Colour::Plain));
    assert!(terminal.contains("-say(\"\u{2407}\");\n"), "{terminal:?}");
    assert!(!terminal.contains('\u{7}'));
    let patch = unified(old, new, "f.papx", Destination::Patch);
    assert!(patch.contains("-say(\"\u{7}\");\n"), "{patch:?}");
}

#[test]
fn a_display_diff_shows_every_control_character_but_the_newline_as_a_picture() {
    let old = "a\n\tb \u{1b}\r\u{7f}\n";
    let new = "a\n\tc \u{1b}\r\u{7f}\n";
    let display = unified(old, new, "f\tg.papx", Destination::Display(Colour::Plain));
    assert_eq!(
        display,
        "--- f\u{2409}g.papx\n+++ f\u{2409}g.papx (formatted)\n@@ -1,3 +1,3 @@\n a\n-\u{2409}b \u{241b}\u{240d}\n+\u{2409}c \u{241b}\u{240d}\n \u{2421}\n"
    );
    assert!(
        !display.chars().any(|c| c.is_control() && c != '\n'),
        "{display:?}"
    );
    let patch = unified(old, new, "f.papx", Destination::Patch);
    assert_eq!(
        patch,
        format!(
            "--- f.papx\n+++ f.papx\t(formatted)\n@@ -1,2 +1,2 @@\n a\n-{}+{}",
            &old[2..],
            &new[2..]
        )
    );
}

#[test]
fn a_display_diff_ends_lines_where_check_does_and_a_patch_only_at_a_newline() {
    let old = "a\rb\rc\r";
    let new = "a\rB\rc\r";
    assert_eq!(
        unified(old, new, "f.papx", Destination::Display(Colour::Plain)),
        "--- f.papx\n+++ f.papx (formatted)\n@@ -1,3 +1,3 @@\n a\u{240d}\n-b\u{240d}\n+B\u{240d}\n c\u{240d}\n"
    );
    assert_eq!(
        unified(old, new, "f.papx", Destination::Patch),
        format!(
            "--- f.papx\n+++ f.papx\t(formatted)\n@@ -1 +1 @@\n-{old}\n\\ No newline at end of file\n+{new}\n\\ No newline at end of file\n"
        )
    );
    assert_eq!(
        unified(
            "a\r\nb\n",
            "a\nb",
            "f.papx",
            Destination::Display(Colour::Plain)
        ),
        "--- f.papx\n+++ f.papx (formatted)\n@@ -1,2 +1,2 @@\n-a\u{240d}\n-b\n+a\n+b\n\\ No newline at end of file\n"
    );
}

#[test]
fn a_c1_control_shows_as_its_code_point_in_a_display_diff_and_keeps_its_bytes_in_a_patch() {
    let old = "a\u{85}b\n";
    let new = "c\u{85}d\n";
    assert_eq!(
        unified(
            old,
            new,
            "f\u{85}g.papx",
            Destination::Display(Colour::Plain)
        ),
        "--- f<U+0085>g.papx\n+++ f<U+0085>g.papx (formatted)\n@@ -1 +1 @@\n-a<U+0085>b\n+c<U+0085>d\n"
    );
    let patch = unified(old, new, "f\u{85}g.papx", Destination::Patch);
    assert_eq!(
        patch,
        "--- \"f\\302\\205g.papx\"\n+++ \"f\\302\\205g.papx\"\t(formatted)\n@@ -1 +1 @@\n-a\u{85}b\n+c\u{85}d\n"
    );
    assert!(!patch.contains('\u{fffd}'));
}

#[test]
fn a_display_diff_keeps_the_two_joiners_and_shows_every_other_format_character_as_a_replacement() {
    let old = "a\u{200c}b\u{200d}c\u{200e}d\n";
    let new = "\u{1f469}\u{200d}\u{1f4bb}\u{200e}\n";
    assert_eq!(
        unified(
            old,
            new,
            "j\u{200c}k\u{200d}l\u{200e}m.papx",
            Destination::Display(Colour::Plain)
        ),
        "--- j\u{200c}k\u{200d}l\u{fffd}m.papx\n+++ j\u{200c}k\u{200d}l\u{fffd}m.papx (formatted)\n@@ -1 +1 @@\n-a\u{200c}b\u{200d}c\u{fffd}d\n+\u{1f469}\u{200d}\u{1f4bb}\u{fffd}\n"
    );
    assert_eq!(
        unified(old, new, "j\u{200c}k.papx", Destination::Patch),
        format!(
            "--- \"j\\342\\200\\214k.papx\"\n+++ \"j\\342\\200\\214k.papx\"\t(formatted)\n@@ -1 +1 @@\n-{old}+{new}"
        )
    );
}

#[test]
fn a_display_diff_shows_default_ignorable_characters_as_a_replacement_but_the_emoji_selectors() {
    let old = "a\u{3164}b\u{115f}c\n";
    let new = "\u{34f}d\u{180b}\u{263a}\u{fe0f}\u{231a}\u{fe0e}\n";
    assert_eq!(
        unified(
            old,
            new,
            "h\u{3164}i\u{34f}.papx",
            Destination::Display(Colour::Plain)
        ),
        "--- h\u{fffd}i\u{fffd}.papx\n+++ h\u{fffd}i\u{fffd}.papx (formatted)\n@@ -1 +1 @@\n-a\u{fffd}b\u{fffd}c\n+\u{fffd}d\u{fffd}\u{263a}\u{fe0f}\u{231a}\u{fe0e}\n"
    );
}

#[test]
fn a_patch_quotes_every_byte_of_a_name_beyond_ascii_as_git_does() {
    for (name, quoted) in [
        (
            "n\u{85}\u{202e}.papx",
            "\"n\\302\\205\\342\\200\\256.papx\"",
        ),
        ("n\u{85}\u{e9}.papx", "\"n\\302\\205\\303\\251.papx\""),
        ("caf\u{e9}.papx", "\"caf\\303\\251.papx\""),
        ("\u{754c}.papx", "\"\\347\\225\\214.papx\""),
    ] {
        let patch = unified("a\n", "b\n", name, Destination::Patch);
        assert!(
            patch.starts_with(&format!("--- {quoted}\n+++ {quoted}\t(formatted)\n")),
            "{patch:?}"
        );
    }
}

#[test]
fn an_unusual_file_name_is_quoted_so_it_cannot_split_a_header() {
    let shown = unified("a\n", "b\n", "odd\nname.papx", Destination::Patch);
    assert!(
        shown.starts_with("--- \"odd\\nname.papx\"\n+++ \"odd\\nname.papx\"\t(formatted)\n"),
        "{shown:?}"
    );
}

#[test]
fn a_name_with_a_tab_or_a_unicode_line_separator_is_pictured_on_a_terminal_and_quoted_in_a_patch() {
    for (name, picture, quoted) in [
        ("a\tb.papx", "a\u{2409}b.papx", "\"a\\tb.papx\""),
        (
            "a\u{2028}b.papx",
            "a\u{2424}b.papx",
            "\"a\\342\\200\\250b.papx\"",
        ),
        (
            "a\u{2029}b.papx",
            "a\u{00b6}b.papx",
            "\"a\\342\\200\\251b.papx\"",
        ),
    ] {
        let terminal = unified("a\n", "b\n", name, Destination::Display(Colour::Plain));
        assert!(
            terminal.starts_with(&format!("--- {picture}\n+++ {picture} (formatted)\n")),
            "{terminal:?}"
        );
        let patch = unified("a\n", "b\n", name, Destination::Patch);
        assert!(
            patch.starts_with(&format!("--- {quoted}\n+++ {quoted}\t(formatted)\n")),
            "{patch:?}"
        );
    }
}

#[test]
fn a_quoted_file_name_uses_the_escapes_git_and_patch_read() {
    let shown = unified(
        "a\n",
        "b\n",
        "a\u{7}b\\c\"d\u{1}e\u{9b}f.papx",
        Destination::Patch,
    );
    assert!(
        shown.starts_with("--- \"a\\ab\\\\c\\\"d\\001e\\302\\233f.papx\"\n"),
        "{shown:?}"
    );
}

#[test]
fn a_line_ending_conversion_of_a_long_file_is_one_hunk() {
    let old: String = (0..20_000).map(|n| format!("line {n}\r\n")).collect();
    let new = old.replace("\r\n", "\n");
    let (finished, outcome) = std::sync::mpsc::channel();
    std::thread::spawn(move || finished.send(unified(&old, &new, "f.papx", Destination::Patch)));
    let shown = outcome
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("the diff finishes within the 60 s hang bound");
    assert_eq!(shown.matches("\n@@ ").count(), 1);
    assert_eq!(
        shown.lines().filter(|line| line.starts_with('-')).count(),
        20_001
    );
    assert_eq!(
        shown.lines().filter(|line| line.starts_with('+')).count(),
        20_001
    );
}

#[cfg(unix)]
#[test]
fn a_file_name_that_is_not_utf8_is_quoted_byte_for_byte() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let shown = unified(
        "a\n",
        "b\n",
        OsStr::from_bytes(b"bad\xffname.papx"),
        Destination::Patch,
    );
    assert!(
        shown.starts_with("--- \"bad\\377name.papx\"\n+++ \"bad\\377name.papx\"\t(formatted)\n"),
        "{shown:?}"
    );
}

#[test]
fn every_header_of_many_separate_hunks_names_its_lines() {
    let lines = 20_000;
    let old: String = (0..lines).map(|n| format!("line {n}\n")).collect();
    let new: String = (0..lines)
        .map(|n| match n % 20 {
            0 => format!("changed {n}\n"),
            _ => format!("line {n}\n"),
        })
        .collect();
    let shown = unified(&old, &new, "f.papx", Destination::Patch);
    let headers: Vec<&str> = shown
        .lines()
        .filter(|line| line.starts_with("@@"))
        .collect();
    let expected: Vec<String> = (0..lines / 20)
        .map(|hunk| match hunk {
            0 => "@@ -1,4 +1,4 @@".to_owned(),
            _ => format!("@@ -{0},7 +{0},7 @@", hunk * 20 - 2),
        })
        .collect();
    assert_eq!(headers, expected);
}

fn every_text(lines: usize) -> Vec<String> {
    let mut texts = vec![String::new()];
    let mut last = vec![String::new()];
    for _ in 0..lines {
        last = last
            .iter()
            .flat_map(|text| ["a\n", "b\n", "c\n"].map(|line| format!("{text}{line}")))
            .collect();
        texts.extend(last.iter().cloned());
        texts.extend(
            last.iter()
                .map(|text| text.trim_end_matches('\n').to_owned()),
        );
    }
    texts
}

fn adds_before_a_removal(patch: &str) -> bool {
    let mut added = false;
    for line in patch
        .lines()
        .filter(|line| !line.starts_with("---") && !line.starts_with("+++"))
    {
        match line.as_bytes().first() {
            Some(b'+') => added = true,
            Some(b'-') if added => return true,
            Some(b'\\') => {}
            _ => added = false,
        }
    }
    false
}

#[test]
fn within_each_run_of_changed_lines_every_removal_comes_before_every_addition() {
    assert!(adds_before_a_removal(
        "@@ -1 +1 @@\n+a\n\\ No newline at end of file\n-b\n"
    ));
    let shown = unified("a\na\n", "b\na\nb\n", "f.papx", Destination::Patch);
    assert!(!adds_before_a_removal(&shown), "{shown}");
    let texts = every_text(4);
    for old in &texts {
        for new in &texts {
            let shown = unified(old, new, "f.papx", Destination::Patch);
            assert!(
                !adds_before_a_removal(&shown),
                "{old:?} to {new:?}:\n{shown}"
            );
        }
    }
}

#[test]
fn a_file_patch_names_the_file_for_git_only_when_a_patch_empties_it() {
    assert_eq!(file_patch("", "", "f.papx", Destination::Patch), "");
    assert_eq!(file_patch("x\n", "x\n", "f.papx", Destination::Patch), "");
    assert_eq!(
        file_patch("a\n", "b\n", "f.papx", Destination::Patch),
        unified("a\n", "b\n", "f.papx", Destination::Patch)
    );
    assert_eq!(
        file_patch("\r", "", "my file.papx", Destination::Patch),
        "diff --git my file.papx my file.papx\n--- my file.papx\n+++ my file.papx\t(formatted)\n@@ -1 +0,0 @@\n-\r\n\\ No newline at end of file\n"
    );
    assert_eq!(
        file_patch("\r", "", "f.papx", Destination::Display(Colour::Plain)),
        unified("\r", "", "f.papx", Destination::Display(Colour::Plain))
    );
}
