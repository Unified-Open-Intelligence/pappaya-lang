pub struct ExampleRun {
    pub program: &'static str,
    pub args: &'static [&'static str],
    pub stdin: Option<&'static str>,
    pub status: i32,
    pub stdout: &'static str,
    pub stderr: &'static str,
}

const fn ran(
    program: &'static str,
    args: &'static [&'static str],
    stdin: Option<&'static str>,
    status: i32,
    stdout: &'static str,
    stderr: &'static str,
) -> ExampleRun {
    ExampleRun {
        program,
        args,
        stdin,
        status,
        stdout,
        stderr,
    }
}

pub const EXAMPLE_RUNS: [ExampleRun; 16] = [
    ran(
        "word-count.papx",
        &[],
        Some("data/poem.txt"),
        0,
        "lines: 5\nwords: 14\n",
        "",
    ),
    ran("word-count.papx", &[], None, 0, "lines: 0\nwords: 0\n", ""),
    ran(
        "word-count.papx",
        &[],
        Some("data/not-text.bin"),
        1,
        "",
        "error: IoError.NotText(\"standard input\")\n",
    ),
    ran(
        "csv-total.papx",
        &["data/sales.csv", "units"],
        None,
        0,
        "42\n",
        "",
    ),
    ran(
        "csv-total.papx",
        &["data/sales.csv", "cents"],
        None,
        0,
        "17300\n",
        "",
    ),
    ran(
        "csv-total.papx",
        &["data/sales-quoted.csv", "units"],
        None,
        1,
        "",
        "error: row 2: quoted cells are not supported\n",
    ),
    ran(
        "csv-total.papx",
        &["data/sales-bad.csv", "units"],
        None,
        1,
        "",
        "error: row 3: \"seven\" is not a whole number\n",
    ),
    ran(
        "csv-total.papx",
        &["data/missing.csv", "units"],
        None,
        1,
        "",
        "error: cannot find data/missing.csv\n",
    ),
    ran(
        "csv-total.papx",
        &["data/sales.csv", "price"],
        None,
        1,
        "",
        "error: there is no column named price\n",
    ),
    ran(
        "csv-total.papx",
        &["data/sales.csv"],
        None,
        1,
        "",
        "error: usage: csv-total.papx FILE COLUMN\n",
    ),
    ran(
        "validate.papx",
        &["data/people.csv"],
        None,
        0,
        "data/people.csv: 3 rows, all valid\n",
        "",
    ),
    ran(
        "validate.papx",
        &["data/people-bad.csv"],
        None,
        1,
        "",
        "data/people-bad.csv:3: the name is empty\n\
         data/people-bad.csv:4: \"alan.example.org\" is not an email address\n\
         data/people-bad.csv:5: age \"eighty\" is not a whole number\n\
         data/people-bad.csv:6: expected 3 cells (name, email, age), found 2\n\
         error: data/people-bad.csv: 4 of 5 rows invalid\n",
    ),
    ran(
        "validate.papx",
        &["data/people-no-header.csv"],
        None,
        1,
        "",
        "error: data/people-no-header.csv must start with the header name,email,age\n",
    ),
    ran(
        "validate.papx",
        &["data"],
        None,
        1,
        "",
        "error: cannot read data\n",
    ),
    ran(
        "validate.papx",
        &["data/people-quoted.csv"],
        None,
        1,
        "",
        "data/people-quoted.csv:2: quoted cells are not supported\n\
         error: data/people-quoted.csv: 1 of 1 row invalid\n",
    ),
    ran(
        "validate.papx",
        &[],
        None,
        1,
        "",
        "error: usage: validate.papx FILE\n",
    ),
];
