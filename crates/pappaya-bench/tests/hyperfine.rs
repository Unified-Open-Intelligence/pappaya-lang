use pappaya_bench::host::{command_line, times_from_json};

fn two(runs: &[(&str, &str)]) -> String {
    let measurements: Vec<String> = runs
        .iter()
        .map(|(time, code)| format!(r#"{{"time_wall_clock": {{"value": {time}, "unit": "second"}}, "exit_code": {code}}}"#))
        .collect();
    format!(
        r#"{{
        "schema_version": 2,
        "results": [{{
            "command": "./hello",
            "measurements": [{}],
            "summary": {{
                "time_cpu": {{"unit": "second", "count": {count}, "median": 9.0, "min": 9.0, "max": 9.0, "stddev": 0.0}},
                "time_wall_clock": {{"unit": "second", "count": {count}, "mean": 9.0, "stddev": 9.0, "median": 9.0, "min": 9.0, "max": 9.0}}
            }}
        }}]
    }}"#,
        measurements.join(", "),
        count = runs.len()
    )
}

#[test]
fn hyperfine_two_gives_each_timed_run_its_wall_clock_time() {
    assert_eq!(
        times_from_json(&two(&[("0.0021", "0"), ("0.0019", "0")]), 0),
        Ok(vec![0.0021, 0.0019])
    );
}

#[test]
fn hyperfine_one_lists_the_times_beside_the_exit_statuses() {
    let json = r#"{"results": [{"command": "./hello", "mean": 9.0, "stddev": 9.0, "median": 9.0, "min": 9.0, "max": 9.0, "times": [0.0021, 0.0019], "exit_codes": [3, 3]}]}"#;
    assert_eq!(times_from_json(json, 3), Ok(vec![0.0021, 0.0019]));
}

#[test]
fn every_timed_run_must_exit_with_the_row_status() {
    assert_eq!(
        times_from_json(&two(&[("0.002", "3"), ("0.002", "0"), ("0.002", "3")]), 3),
        Err("a timed run exited with 0, not 3".to_string())
    );
    assert_eq!(
        times_from_json(&two(&[("0.002", "69"), ("0.002", "null")]), 69),
        Err("a timed run ended without an exit status, not 69".to_string())
    );
    let one = r#"{"results": [{"command": "x", "times": [1.0, 1.0], "exit_codes": [0, 3]}]}"#;
    assert_eq!(
        times_from_json(one, 3),
        Err("a timed run exited with 0, not 3".to_string())
    );
}

#[test]
fn a_report_without_exit_statuses_or_a_time_for_every_run_is_refused() {
    assert_eq!(
        times_from_json(&two(&[]), 0),
        Err("hyperfine's JSON gives no exit status for its timed runs".to_string())
    );
    assert_eq!(
        times_from_json(&two(&[("0.002", "0"), ("null", "0")]), 0),
        Err("hyperfine's JSON gives no wall-clock time for a timed run".to_string())
    );
    let one = r#"{"results": [{"command": "x", "times": [1.0], "exit_codes": [0, 0]}]}"#;
    assert_eq!(
        times_from_json(one, 0),
        Err("hyperfine's JSON gives 1 times for 2 timed runs".to_string())
    );
}

#[test]
fn a_report_without_times_is_refused() {
    assert!(times_from_json(r#"{"results": [{"command": "x"}]}"#, 0).is_err());
    assert!(times_from_json("not json", 0).is_err());
}

#[test]
fn a_command_line_quotes_only_the_words_that_need_it() {
    let words = [
        "/usr/bin/pappaya".to_string(),
        "build".to_string(),
        "/tmp/a b/it's.papx".to_string(),
        "-o".to_string(),
        "".to_string(),
    ];
    assert_eq!(
        command_line(&words),
        r"/usr/bin/pappaya build '/tmp/a b/it'\''s.papx' -o ''"
    );
}
