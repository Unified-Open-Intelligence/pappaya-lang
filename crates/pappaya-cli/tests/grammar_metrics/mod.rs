use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

pub const CANCELLING_QUADRATIC: (f64, f64, f64) = (1.0, 1e16, 1.0);
pub const EXTREME_QUADRATIC: (f64, f64, f64) = (power_of_two(1000), 0.0, -power_of_two(-1000));
pub const QUADRATICS: [(f64, f64, f64); 8] = [
    (1.0, -3.0, 2.0),
    (1.0, 2.0, 1.0),
    (1.0, 2.0, 5.0),
    (0.0, 1.0, 1.0),
    (2.0, -7.0, 3.0),
    CANCELLING_QUADRATIC,
    CANCELLING_DISCRIMINANT,
    EXTREME_QUADRATIC,
];
pub const CANCELLING_DISCRIMINANT: (f64, f64, f64) = (1.0, 100_000_001.0, 2_500_000_050_000_000.0);
pub const EXACT_MEAN_SHIFT: i32 = 20;
pub const SCORES: [f64; 7] = [72.0, 85.0, 90.0, 66.0, 85.0, 93.0, 78.0];
pub const PRINCIPAL_CENTS: i128 = 1_000_000;
pub const BASIS_POINTS_PER_YEAR: i128 = 450;
pub const MONTHS_PER_YEAR: i128 = 12;
pub const MONTHS: i128 = 120;
pub const REPORT_EVERY_MONTHS: i128 = 24;
pub const RESIDUAL_EPSILONS: u32 = 4;
pub const MAX_ROOT_UNITS: u64 = 1;
pub const JSON_PROGRAM: &str = "25-files-and-json";
pub const JSON_REFUSAL_PREFIX: &str = "refused-";
pub const JSON_REFUSALS: [JsonRefusal; 9] = [
    JsonRefusal {
        file: "refused-leading-zero.json",
        reason: "leading zero",
        kind: JsonKind::Malformed,
        text: "0250",
        noun: "leading zero",
        prints_offset: true,
    },
    JsonRefusal {
        file: "refused-control.json",
        reason: "raw control character in text",
        kind: JsonKind::Malformed,
        text: "\t",
        noun: "raw tab in a text",
        prints_offset: true,
    },
    JsonRefusal {
        file: "refused-space.json",
        reason: GENERIC_JSON_REASON,
        kind: JsonKind::Malformed,
        text: "\u{a0}",
        noun: "no-break space",
        prints_offset: true,
    },
    JsonRefusal {
        file: "refused-fraction.json",
        reason: "not a whole number",
        kind: JsonKind::OutsideSubset,
        text: "2.5",
        noun: "fraction",
        prints_offset: true,
    },
    JsonRefusal {
        file: "refused-escape.json",
        reason: "cannot decode the escape",
        kind: JsonKind::OutsideSubset,
        text: "\\u0041",
        noun: "`\\u` escape",
        prints_offset: false,
    },
    JsonRefusal {
        file: "refused-carriage-return.json",
        reason: GENERIC_JSON_REASON,
        kind: JsonKind::OutsideSubset,
        text: "\r",
        noun: "carriage return",
        prints_offset: true,
    },
    JsonRefusal {
        file: "refused-escape-backspace.json",
        reason: "cannot decode the escape",
        kind: JsonKind::OutsideSubset,
        text: "\\b",
        noun: "`\\b` escape",
        prints_offset: false,
    },
    JsonRefusal {
        file: "refused-escape-form-feed.json",
        reason: "cannot decode the escape",
        kind: JsonKind::OutsideSubset,
        text: "\\f",
        noun: "`\\f` escape",
        prints_offset: false,
    },
    JsonRefusal {
        file: "refused-escape-return.json",
        reason: "cannot decode the escape",
        kind: JsonKind::OutsideSubset,
        text: "\\r",
        noun: "`\\r` escape",
        prints_offset: false,
    },
];
pub const GENERIC_JSON_REASON: &str = "bad number";
pub const JSON_KIND_ORDER: [JsonKind; 2] = [JsonKind::Malformed, JsonKind::OutsideSubset];
pub const TIME_LIMIT_ENDING: &str = "-second limit";
pub const UNIT_SIZE_ENDINGS: [&str; 3] = [" in the last place", " away", " off"];
pub const UNIT_WORDS: [(&str, &str); 4] = [
    ("unit", "unit"),
    ("units", "units"),
    ("ulp", "unit"),
    ("ulps", "units"),
];
pub const LIMIT: Duration = Duration::from_secs(60);
pub const OUTPUT_CAP: usize = 1 << 20;
pub const KILL_GRACE: Duration = Duration::from_secs(5);
pub const POLL: Duration = Duration::from_millis(20);
pub const SWEEP_DOMAIN: std::ops::RangeInclusive<i32> = -500..=500;
pub const SWEEP_STEP: usize = 7;
pub const SWEEP_EDGES: [i32; 7] = [-500, -499, -1, 0, 1, 499, 500];
pub const SWEEP_EXPONENT_COUNT: usize = 149;
pub const SWEEP_QUADRATIC_THIN: usize = 9;
pub const SWEEP_SOLVE_EXPONENT_COUNT: usize = 17;
pub const SWEEP_RANDOM_POINTS: usize = 400;
pub const SWEEP_SAMPLE_SPREAD: i32 = 60;
pub const MAX_DISTANCE_UNITS: u64 = 1;
pub const MAX_MEAN_UNITS: u64 = 1;
pub const NEAR_TIE_PRINTED: f64 = 9_007_199_254_740_996.0;
pub const NEAR_TIE_ROUNDED: f64 = 9_007_199_254_740_994.0;
pub const SWEEP_SHAPE_POINTS: usize = 100;
pub const SWEEP_CLOSE_SPREAD: i32 = 2;
pub const SWEEP_CLOSE_COUNTS: [usize; 4] = [2, 3, 7, 50];
pub const NEAR_TIE_WIDTH_BITS: u32 = 10;
pub const NEAR_TIE_MISSES: usize = 22;
pub const NEAR_MAXIMUM_POINT: [f64; 3] = [
    1.556_814_722_100_541_7 * power_of_two(1023),
    0.722_807_159_685_008_6 * power_of_two(1023),
    1.026_585_471_823_512 * power_of_two(1023),
];
pub const MEAN_ONE_UNIT_WITNESS: [f64; 3] = [
    96_885_919.906_137_62,
    5_415.567_708_351_61,
    110_039_047.878_743_86,
];
pub const MEAN_ONE_UNIT_PRINTED: f64 = 68_976_794.450_863_29;
pub const MEAN_ONE_UNIT_REFERENCE: f64 = 68_976_794.450_863_27;
pub const ADJACENT_DEVIATION_PRINTED: f64 = 0.707_106_781_186_547_5;
pub const POSITIVE_MEAN_PRINTED: i128 = 12_009_599_006_321_326;
#[derive(Clone, Copy, PartialEq)]
pub enum JsonKind {
    Malformed,
    OutsideSubset,
}

impl JsonKind {
    pub fn name(self) -> &'static str {
        match self {
            JsonKind::Malformed => "malformed JSON",
            JsonKind::OutsideSubset => "valid JSON outside the reader's subset",
        }
    }

    pub fn readme_label(self) -> &'static str {
        match self {
            JsonKind::Malformed => "Malformed JSON: ",
            JsonKind::OutsideSubset => "Valid JSON outside the reader's subset: ",
        }
    }
}

pub struct JsonRefusal {
    pub file: &'static str,
    pub reason: &'static str,
    pub kind: JsonKind,
    pub text: &'static str,
    pub noun: &'static str,
    pub prints_offset: bool,
}

pub fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

#[derive(Debug)]
pub struct Outcome {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

pub fn kill_group(group: u32, signal: &str) -> bool {
    Command::new("/bin/kill")
        .args([&format!("-{signal}"), "--", &format!("-{group}")])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

pub fn group_alive(group: u32) -> Result<bool, String> {
    let id = i32::try_from(group).map_err(|_| format!("group {group} is not a process id"))?;
    if unsafe { libc::kill(-id, 0) } == 0 {
        return Ok(true);
    }
    match std::io::Error::last_os_error().raw_os_error() {
        Some(libc::EPERM) => Ok(true),
        Some(libc::ESRCH) => Ok(false),
        errno => Err(format!(
            "group {group} could not be probed: errno {errno:?}"
        )),
    }
}

pub fn run_limited(mut command: Command, limit: Duration) -> (u32, Result<Outcome, String>) {
    let mut child = command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the child starts");
    let group = child.id();
    let overflowed = Arc::new(AtomicBool::new(false));
    let stdout = drain(child.stdout.take().expect("stdout"), &overflowed);
    let stderr = drain(child.stderr.take().expect("stderr"), &overflowed);
    let started = Instant::now();
    let mut status = None;
    let stopped_because = loop {
        if status.is_none() {
            status = child.try_wait().expect("the child is waited on");
        }
        if overflowed.load(Ordering::SeqCst) {
            break Some(format!("wrote more than {OUTPUT_CAP} bytes"));
        }
        if started.elapsed() > limit {
            break Some(format!("ran longer than {limit:?}"));
        }
        if status.is_some() && stdout.is_finished() && stderr.is_finished() {
            break None;
        }
        thread::sleep(POLL);
    };
    let deadline = Instant::now() + KILL_GRACE;
    if !kill_group(group, "KILL") && child.try_wait().expect("the child is waited on").is_none() {
        return (group, Err(format!("group {group} could not be killed")));
    }
    let status = match clean_up_after_kill(&mut child, group, &[&stdout, &stderr], deadline) {
        Ok(status) => status,
        Err(why) => return (group, Err(why)),
    };
    let stdout = stdout.join().expect("stdout is read");
    let stderr = stderr.join().expect("stderr is read");
    if let Some(reason) = stopped_because {
        return (group, Err(reason));
    }
    if overflowed.load(Ordering::SeqCst) {
        return (group, Err(format!("wrote more than {OUTPUT_CAP} bytes")));
    }
    let text = |bytes: Vec<u8>, stream: &str| {
        String::from_utf8(bytes).map_err(|_| format!("wrote {stream} that is not UTF-8"))
    };
    let outcome = text(stdout, "stdout").and_then(|stdout| {
        Ok(Outcome {
            code: status.code(),
            stdout,
            stderr: text(stderr, "stderr")?,
        })
    });
    (group, outcome)
}

pub fn clean_up_after_kill(
    child: &mut Child,
    group: u32,
    pipes: &[&thread::JoinHandle<Vec<u8>>],
    deadline: Instant,
) -> Result<ExitStatus, String> {
    let status = loop {
        if let Some(status) = child.try_wait().expect("the child is waited on") {
            break status;
        }
        pause_before(deadline, group, "its child was not reaped")?;
    };
    while !pipes.iter().all(|pipe| pipe.is_finished()) {
        pause_before(deadline, group, "its output stayed open")?;
    }
    while group_alive(group)? {
        pause_before(deadline, group, "it was still present")?;
    }
    Ok(status)
}

pub fn pause_before(deadline: Instant, group: u32, why: &str) -> Result<(), String> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(format!("cleanup of group {group} timed out: {why}"));
    }
    thread::sleep(left.min(POLL));
    Ok(())
}

pub fn drain(
    mut pipe: impl Read + Send + 'static,
    overflowed: &Arc<AtomicBool>,
) -> thread::JoinHandle<Vec<u8>> {
    let overflowed = Arc::clone(overflowed);
    thread::spawn(move || {
        let mut kept = Vec::new();
        let mut chunk = [0_u8; 8192];
        loop {
            let read = pipe.read(&mut chunk).expect("output is read");
            if read == 0 {
                break;
            }
            let room = OUTPUT_CAP.saturating_sub(kept.len());
            if read > room {
                overflowed.store(true, Ordering::SeqCst);
            }
            kept.extend_from_slice(&chunk[..read.min(room)]);
        }
        kept
    })
}

pub fn with_thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    grouped
}

pub fn is_flag_loop(line: &str) -> bool {
    line.strip_prefix("while ")
        .and_then(|rest| rest.strip_suffix(" {"))
        .is_some_and(|condition| {
            !["true", "false", "_"].contains(&condition)
                && condition.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
                && condition
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

pub fn number_texts(text: &str) -> Vec<&str> {
    text.split(|c: char| "[](), \n".contains(c))
        .filter(|token| token.parse::<f64>().is_ok())
        .collect()
}

pub fn numbers_in(text: &str) -> Vec<f64> {
    number_texts(text)
        .iter()
        .map(|token| token.parse().expect("a float"))
        .collect()
}

pub fn number_in_words(n: i128) -> &'static str {
    match n {
        1 => "one",
        2 => "two",
        3 => "three",
        4 => "four",
        5 => "five",
        6 => "six",
        7 => "seven",
        9 => "nine",
        10 => "ten",
        11 => "eleven",
        14 => "fourteen",
        other => panic!("no word for {other}"),
    }
}

pub fn outside_group_rule() -> String {
    format!(
        "Every sampled point outside the near-tie group is correctly rounded. The test allows up to one unit for each point in the near-tie group, and {NEAR_TIE_MISSES} of its {} points miss by one.",
        SWEEP_SHAPE_POINTS + 1
    )
}

pub fn units_in_words(units: u64) -> String {
    match units {
        1 => "one unit".to_owned(),
        n => format!("{} units", number_in_words(i128::from(n))),
    }
}

pub fn stated_unit_sizes(text: &str) -> Vec<String> {
    UNIT_SIZE_ENDINGS
        .iter()
        .flat_map(|ending| text.match_indices(ending).map(|(at, _)| &text[..at]))
        .filter_map(|before| {
            let mut words = before.rsplit(' ');
            let unit = words.next()?;
            let count = words
                .next()?
                .trim_start_matches(|c: char| !c.is_alphanumeric());
            let unit = unit.to_lowercase();
            let (_, unit) = UNIT_WORDS.iter().find(|(word, _)| *word == unit)?;
            Some(format!("{count} {unit}"))
        })
        .collect()
}

pub fn dollars_with_commas(cents: i128) -> String {
    let dollars = usize::try_from(cents / 100).expect("a positive amount");
    format!("${}.{:02}", with_thousands(dollars), cents % 100)
}

pub fn units_apart(a: f64, b: f64) -> u64 {
    assert_eq!(a.is_sign_negative(), b.is_sign_negative(), "{a} and {b}");
    (a.abs().to_bits() as i64 - b.abs().to_bits() as i64).unsigned_abs()
}

pub fn reference_solution(a: f64, b: f64, c: f64) -> (&'static str, Vec<f64>) {
    if a == 0.0 {
        return ("NotQuadratic", vec![]);
    }
    let four_a_c = 4.0 * a * c;
    let discriminant = b.mul_add(b, -four_a_c) + (-4.0 * a).mul_add(c, four_a_c);
    if discriminant < 0.0 {
        return (
            "NoRealRoots",
            vec![-b / (2.0 * a), (-discriminant).sqrt() / (2.0 * a)],
        );
    }
    if discriminant == 0.0 {
        return ("One", vec![-b / (2.0 * a)]);
    }
    let larger = -0.5 * (b + b.signum() * discriminant.sqrt());
    ("Two", vec![larger / a, c / larger])
}

pub fn exact_mean(xs: &[f64]) -> f64 {
    let scale = power_of_two(EXACT_MEAN_SHIFT);
    let total: i64 = xs
        .iter()
        .map(|x| {
            let whole = x * scale;
            assert_eq!(whole.fract(), 0.0, "{x}");
            assert!(whole.abs() < power_of_two(52), "{x}");
            whole as i64
        })
        .sum();
    assert!((total.unsigned_abs() as f64) < power_of_two(53), "{xs:?}");
    total as f64 / (xs.len() as f64 * scale)
}

pub fn deviation(xs: &[f64]) -> f64 {
    let centre = exact_mean(xs);
    let squares: f64 = xs.iter().map(|x| (x - centre) * (x - centre)).sum();
    (squares / (xs.len() - 1) as f64).sqrt()
}

pub fn largest_factorial_checked_in_rust(output: &str) -> u128 {
    output
        .lines()
        .map(|line| {
            let (n, digits) = line.split_once("! = ").expect("a factorial line");
            let n: u128 = n.parse().expect("a whole number");
            assert_eq!(digits, (1..=n).product::<u128>().to_string(), "{n}!");
            n
        })
        .max()
        .expect("at least one factorial")
}

pub fn capitalised(word: &str) -> String {
    let mut letters = word.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

pub const fn power_of_two(exponent: i32) -> f64 {
    if exponent >= -1022 {
        f64::from_bits(((exponent + 1023) as u64) << 52)
    } else {
        f64::from_bits(1_u64 << (exponent + 1074))
    }
}
