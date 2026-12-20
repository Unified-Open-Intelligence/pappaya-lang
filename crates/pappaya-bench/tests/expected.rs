use pappaya_bench::clock::{seconds_since_1970, utc_date, utc_stamp};
use pappaya_bench::expected::{Check, CheckError, check_output, input_text, parse_check};
use pappaya_bench::generate::{LengthError, MIN_LINES, nested_negatives, program_of_lines};
use pappaya_bench::row::{LineText, MAX_GENERATED_LINES};
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn checks_are_read_from_their_english_names() {
    assert_eq!(
        parse_check("the sum of the line numbers"),
        Ok(Check::SumOfLineNumbers { times: 1 })
    );
    assert_eq!(
        parse_check("the sum of the line numbers, 1000 times"),
        Ok(Check::SumOfLineNumbers { times: 1000 })
    );
    assert_eq!(
        parse_check("fib(20) times the line count"),
        Ok(Check::FibTimesLineCount { n: 20 })
    );
    assert_eq!(
        parse_check("each line echoed, then the sum of the line numbers"),
        Ok(Check::EchoedThenSum)
    );
    assert_eq!(
        parse_check("the answer"),
        Err(CheckError::Unknown("the answer".to_string()))
    );
    assert_eq!(
        parse_check("fib(x) times the line count"),
        Err(CheckError::NotAWholeNumber("x".to_string()))
    );
}

#[test]
fn the_expected_value_is_computed_for_each_line_count() {
    assert_eq!(Check::SumOfLineNumbers { times: 1 }.expected(10), Ok(55));
    assert_eq!(
        Check::SumOfLineNumbers { times: 1000 }.expected(200_000),
        Ok(20_000_100_000_000)
    );
    assert_eq!(Check::FibTimesLineCount { n: 20 }.expected(3), Ok(3 * 6765));
    assert_eq!(Check::FibTimesLineCount { n: 1 }.expected(4), Ok(4));
    assert_eq!(Check::EchoedThenSum.expected(10), Ok(55));
}

#[test]
fn an_expected_value_an_int_cannot_hold_is_an_error_not_a_wrap() {
    assert_eq!(
        Check::FibTimesLineCount { n: 92 }.expected(1),
        Ok(7_540_113_804_746_346_429)
    );
    assert_eq!(
        Check::FibTimesLineCount { n: 92 }.expected(2),
        Err(CheckError::OutOfRange { lines: 2 })
    );
    assert_eq!(
        Check::FibTimesLineCount { n: 500 }.expected(1),
        Err(CheckError::OutOfRange { lines: 1 })
    );
    assert_eq!(
        Check::SumOfLineNumbers { times: u64::MAX }.expected(u64::MAX),
        Err(CheckError::OutOfRange { lines: u64::MAX })
    );
}

#[test]
fn the_input_holds_the_lines_the_row_names() {
    assert_eq!(input_text(&LineText::Number, 3), "1\n2\n3\n");
    assert_eq!(input_text(&LineText::LineCount, 3), "3\n3\n3\n");
    assert_eq!(
        input_text(&LineText::Fixed("20".to_string()), 2),
        "20\n20\n"
    );
}

#[test]
fn the_last_printed_line_must_be_the_expected_value() {
    let check = Check::SumOfLineNumbers { times: 1 };
    let lines = &LineText::Number;
    assert_eq!(check_output(&check, lines, 10, "1\n2\n55\n"), Ok(()));
    assert_eq!(
        check_output(&check, lines, 10, "56\n"),
        Err("for 10 lines it printed 56, not 55".to_string())
    );
    assert_eq!(
        check_output(&check, lines, 10, ""),
        Err("for 10 lines it printed nothing, not 55".to_string())
    );
    assert_eq!(
        check_output(&check, lines, 10, "error: oops\n"),
        Err("for 10 lines it printed error: oops, not 55".to_string())
    );
}

#[test]
fn an_echoing_program_must_print_every_line_and_then_the_sum() {
    let check = Check::EchoedThenSum;
    let lines = &LineText::Number;
    assert_eq!(check_output(&check, lines, 3, "1\n2\n3\n6\n"), Ok(()));
    assert_eq!(
        check_output(&check, lines, 3, "6\n"),
        Err("for 3 lines it printed 0 echoed lines, not 3".to_string())
    );
    assert_eq!(
        check_output(&check, lines, 3, "1\n3\n2\n6\n"),
        Err("for 3 lines its echoed line 2 is 3, not 2".to_string())
    );
    assert_eq!(
        check_output(&check, lines, 3, "1\n2\n3\n7\n"),
        Err("for 3 lines it printed 7, not 6".to_string())
    );
    assert_eq!(
        check_output(&check, lines, 3, "1\n2\n3\n"),
        Err("for 3 lines it printed 2 echoed lines, not 3".to_string())
    );
}

#[test]
fn a_generated_program_has_exactly_the_lines_asked_for() {
    for lines in [MIN_LINES, MIN_LINES + 1, 99, 2000, 2007, 100_000] {
        let program = program_of_lines(lines).expect("a length in range");
        assert_eq!(program.lines().count(), lines, "{lines}");
        assert!(program.ends_with("}\n"));
        assert!(program.contains("function main() -> Int {"));
    }
}

#[test]
fn a_generated_length_out_of_range_is_an_error_before_anything_is_made() {
    assert_eq!(
        program_of_lines(MIN_LINES - 1),
        Err(LengthError::TooShort(MIN_LINES - 1))
    );
    assert_eq!(
        program_of_lines(MAX_GENERATED_LINES + 1),
        Err(LengthError::TooLong(MAX_GENERATED_LINES + 1))
    );
}

#[test]
fn a_generated_program_is_the_same_every_time() {
    assert_eq!(program_of_lines(2000), program_of_lines(2000));
}

#[test]
fn nested_negatives_wrap_five_in_the_asked_depth() {
    assert_eq!(
        nested_negatives(2),
        "Say the negative of the negative of 5.\n"
    );
}

#[test]
fn time_stamps_are_utc_dates_and_times() {
    assert_eq!(utc_stamp(0), "1970-01-01 00:00:00 UTC");
    assert_eq!(utc_stamp(1_797_197_405), "2026-12-13 21:30:05 UTC");
    assert_eq!(utc_stamp(951_782_400), "2000-02-29 00:00:00 UTC");
    assert_eq!(utc_stamp(4_107_628_799), "2100-03-01 23:59:59 UTC");
    assert_eq!(utc_date(1_797_197_405), "2026-12-13");
}

#[test]
fn a_clock_before_1970_is_an_error_not_the_first_day() {
    assert_eq!(
        seconds_since_1970(UNIX_EPOCH + Duration::from_secs(86_400)),
        Ok(86_400)
    );
    assert!(seconds_since_1970(UNIX_EPOCH - Duration::from_secs(1)).is_err());
}
