pub struct EnglishExampleRun {
    pub program: &'static str,
    pub args: &'static [&'static str],
    pub stdin: Option<&'static str>,
    pub status: i32,
    pub stdout: &'static str,
    pub stderr: &'static str,
}

const fn english(
    program: &'static str,
    args: &'static [&'static str],
    stdin: Option<&'static str>,
    status: i32,
    stdout: &'static str,
    stderr: &'static str,
) -> EnglishExampleRun {
    EnglishExampleRun {
        program,
        args,
        stdin,
        status,
        stdout,
        stderr,
    }
}

const TIMES_SEVEN: &str = "7 x 1 = 7\n7 x 2 = 14\n7 x 3 = 21\n7 x 4 = 28\n7 x 5 = 35\n7 x 6 = 42\n7 x 7 = 49\n7 x 8 = 56\n7 x 9 = 63\n7 x 10 = 70\n";

const ENGLISH_ONLY: [EnglishExampleRun; 16] = [
    english(
        "rename.pap",
        &["data/draft.txt", "data/final.txt"],
        None,
        0,
        "renamed data/draft.txt to data/final.txt\n",
        "",
    ),
    english(
        "rename.pap",
        &["data/draft.txt", "data/poem.txt"],
        None,
        1,
        "",
        "error: data/poem.txt already exists\n",
    ),
    english(
        "rename.pap",
        &["data/none.txt", "data/final.txt"],
        None,
        1,
        "",
        "error: data/none.txt is missing\n",
    ),
    english(
        "rename.pap",
        &["data/draft.txt", "data/no/final.txt"],
        None,
        1,
        "",
        "error: data/no/final.txt is missing\n",
    ),
    english(
        "rename.pap",
        &["data", "moved"],
        None,
        1,
        "",
        "error: cannot rename data\n",
    ),
    english(
        "rename.pap",
        &["data/draft.txt"],
        None,
        1,
        "",
        "error: give two file names\n",
    ),
    english(
        "csv-header.pap",
        &["data/people.csv"],
        None,
        0,
        "1. name\n2. email\n3. age\n",
        "",
    ),
    english(
        "csv-header.pap",
        &["data/none.csv"],
        None,
        1,
        "",
        "error: cannot read data/none.csv\n",
    ),
    english(
        "csv-header.pap",
        &[],
        None,
        1,
        "",
        "error: give one file name\n",
    ),
    english(
        "reverse-words.pap",
        &[],
        Some("data/poem.txt"),
        0,
        "comes fog The\nfeet. cat little on\n\nlooking sits It\ncity and harbor over\n",
        "",
    ),
    english("reverse-words.pap", &[], None, 0, "", ""),
    english(
        "initials.pap",
        &["Ada", "Grace", "", "Linus"],
        None,
        0,
        "AGL\n",
        "",
    ),
    english("initials.pap", &[], None, 0, "\n", ""),
    english("times-table.pap", &["7"], None, 0, TIMES_SEVEN, ""),
    english(
        "times-table.pap",
        &["seven"],
        None,
        1,
        "",
        "error: not a number: seven\n",
    ),
    english(
        "times-table.pap",
        &[],
        None,
        1,
        "",
        "error: give one number\n",
    ),
];

pub fn english_example_runs() -> Vec<EnglishExampleRun> {
    let twins = super::example_runs::EXAMPLE_RUNS
        .into_iter()
        .map(|example| {
            let program = example.program.strip_suffix('x').expect("a strict example");
            let stderr = match example.stderr {
                "error: usage: csv-total.papx FILE COLUMN\n" => {
                    "error: usage: csv-total.pap FILE COLUMN\n"
                }
                "error: usage: validate.papx FILE\n" => "error: usage: validate.pap FILE\n",
                other => other,
            };
            english(
                program,
                example.args,
                example.stdin,
                example.status,
                example.stdout,
                stderr,
            )
        });
    ENGLISH_ONLY.into_iter().chain(twins).collect()
}
