use std::ffi::OsStr;

use pappaya_cli::colour::{Colour, Environment, Style};

fn chosen(
    no_color: Option<&str>,
    force: Option<&str>,
    term: Option<&str>,
    terminal: bool,
) -> Colour {
    Colour::chosen(&Environment {
        no_color: no_color.map(OsStr::new),
        clicolor_force: force.map(OsStr::new),
        clicolor: None,
        term: term.map(OsStr::new),
        terminal,
    })
}

fn chosen_under_clicolor(clicolor: &str, force: Option<&str>, terminal: bool) -> Colour {
    Colour::chosen(&Environment {
        no_color: None,
        clicolor_force: force.map(OsStr::new),
        clicolor: Some(OsStr::new(clicolor)),
        term: Some(OsStr::new("xterm")),
        terminal,
    })
}

#[test]
fn a_terminal_gets_colour_and_a_pipe_does_not() {
    assert_eq!(
        chosen(None, None, Some("xterm-256color"), true),
        Colour::Ansi
    );
    assert_eq!(chosen(None, None, None, true), Colour::Ansi);
    assert_eq!(
        chosen(None, None, Some("xterm-256color"), false),
        Colour::Plain
    );
}

#[test]
fn a_dumb_terminal_gets_no_colour() {
    assert_eq!(chosen(None, None, Some("dumb"), true), Colour::Plain);
}

#[test]
fn clicolor_force_colours_a_pipe_unless_it_is_empty_or_zero() {
    assert_eq!(chosen(None, Some("1"), None, false), Colour::Ansi);
    assert_eq!(chosen(None, Some("1"), Some("dumb"), false), Colour::Ansi);
    assert_eq!(chosen(None, Some(""), None, false), Colour::Plain);
    assert_eq!(chosen(None, Some("0"), None, false), Colour::Plain);
}

#[test]
fn clicolor_zero_turns_colour_off_on_a_terminal_unless_clicolor_force_turns_it_on() {
    assert_eq!(chosen_under_clicolor("0", None, true), Colour::Plain);
    assert_eq!(chosen_under_clicolor("0", Some("1"), false), Colour::Ansi);
    assert_eq!(chosen_under_clicolor("1", None, true), Colour::Ansi);
    assert_eq!(chosen_under_clicolor("1", None, false), Colour::Plain);
    assert_eq!(chosen_under_clicolor("", None, true), Colour::Ansi);
}

#[test]
fn no_color_wins_over_everything_when_it_is_not_empty() {
    assert_eq!(
        chosen(Some("1"), Some("1"), Some("xterm"), true),
        Colour::Plain
    );
    assert_eq!(chosen(Some(""), None, Some("xterm"), true), Colour::Ansi);
}

#[test]
fn plain_paints_nothing_and_ansi_resets_after_each_piece() {
    assert_eq!(Colour::Plain.paint(Style::Error, "P0001"), "P0001");
    assert_eq!(
        Colour::Ansi.paint(Style::Error, "P0001"),
        "\x1b[1;31mP0001\x1b[0m"
    );
    assert_eq!(Colour::Ansi.paint(Style::Mark, ""), "");
}
