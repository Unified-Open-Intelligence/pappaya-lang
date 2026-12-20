use clap::{Parser, Subcommand};
use pappaya_bench::clock::{now, utc_date, utc_stamp};
use pappaya_bench::generate::program_of_lines;
use pappaya_bench::host::{
    Host, commit, empty_folder, hyperfine_version, load_averages, machine, rustc_host,
    rustc_version, short_commit, system,
};
use pappaya_bench::judge::Verdict;
use pappaya_bench::results::{
    Header, Value, compare, render, render_comparison, render_record, values,
};
use pappaya_bench::row::{Row, rows_in};
use pappaya_bench::runner::{Record, settle};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const DEFAULT_ROWS: &str = "bench/rows";
const RESULTS_FOLDER: &str = "bench/results";

#[derive(Parser)]
#[command(
    name = "pappaya-bench",
    about = "Pappaya's speed and size baseline: runs the row files under bench/rows and writes one results file"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(
        about = "Measure every row, run from the repository root, and write one results file"
    )]
    Run {
        #[arg(
            long = "rows",
            value_name = "DIR",
            help = "A folder of row files, searched below; may be given more than once (default bench/rows)"
        )]
        rows: Vec<PathBuf>,
        #[arg(
            long = "only",
            value_name = "ROW",
            help = "Measure only this row, such as native/hello; may be given more than once"
        )]
        only: Vec<String>,
        #[arg(
            long,
            value_name = "FILE",
            help = "Where to write the results, a file that must not exist yet (default bench/results/DATE-COMMIT.txt)"
        )]
        out: Option<PathBuf>,
        #[arg(
            long,
            value_name = "FILE",
            help = "A stored results file, read before anything is measured; each row more than 5% slower than it is flagged"
        )]
        compare: Option<PathBuf>,
        #[arg(
            long,
            value_name = "PATH",
            help = "The pappaya binary to measure (default: the one beside this program)"
        )]
        pappaya: Option<PathBuf>,
        #[arg(
            long,
            value_name = "PATH",
            default_value = "hyperfine",
            help = "The hyperfine to time commands with"
        )]
        hyperfine: PathBuf,
    },
    #[command(
        about = "Compare two results files and flag each row more than 5% slower; exits 0 whenever both files can be read"
    )]
    Compare { old: PathBuf, new: PathBuf },
    #[command(about = "Print the generated strict program of exactly LINES lines")]
    Generate { lines: usize },
    #[command(
        hide = true,
        about = "Remove a folder inside one of this tool's run folders and make it again, empty; hyperfine runs it before each cold build"
    )]
    EmptyFolder { folder: PathBuf },
}

fn main() -> ExitCode {
    let outcome = match Cli::parse().command {
        Command::Run {
            rows,
            only,
            out,
            compare,
            pappaya,
            hyperfine,
        } => run(Choice { rows, only }, out, compare, pappaya, &hyperfine),
        Command::Compare { old, new } => compare_files(&old, &new),
        Command::Generate { lines } => generate(lines),
        Command::EmptyFolder { folder } => empty_folder(&folder),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("pappaya-bench: {message}");
            ExitCode::FAILURE
        }
    }
}

fn generate(lines: usize) -> Result<(), String> {
    print!("{}", program_of_lines(lines).map_err(|e| e.to_string())?);
    Ok(())
}

fn read_values(path: &Path) -> Result<BTreeMap<String, Value>, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    values(&text).map_err(|reason| format!("{}: {reason}", path.display()))
}

fn print_comparison(
    old: &Path,
    old_values: &BTreeMap<String, Value>,
    new: &Path,
    new_values: &BTreeMap<String, Value>,
) {
    println!("{} compared with {}", new.display(), old.display());
    print!("{}", render_comparison(&compare(old_values, new_values)));
}

fn compare_files(old: &Path, new: &Path) -> Result<(), String> {
    print_comparison(old, &read_values(old)?, new, &read_values(new)?);
    Ok(())
}

struct Choice {
    rows: Vec<PathBuf>,
    only: Vec<String>,
}

fn chosen_rows(choice: Choice) -> Result<Vec<Row>, String> {
    let folders = if choice.rows.is_empty() {
        vec![PathBuf::from(DEFAULT_ROWS)]
    } else {
        choice.rows
    };
    let mut rows = Vec::new();
    for folder in &folders {
        rows.extend(rows_in(folder)?);
    }
    let mut names = BTreeSet::new();
    if let Some(twice) = rows.iter().find(|row| !names.insert(row.name.as_str())) {
        return Err(format!("row {} is named twice", twice.name));
    }
    if let Some(missing) = choice
        .only
        .iter()
        .find(|name| !names.contains(name.as_str()))
    {
        return Err(format!("there is no row named {missing}"));
    }
    if !choice.only.is_empty() {
        rows.retain(|row| choice.only.contains(&row.name));
    }
    Ok(rows)
}

fn default_pappaya() -> Result<PathBuf, String> {
    let me = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    Ok(me.with_file_name("pappaya"))
}

fn create_new(file: &Path) -> Result<Option<fs::File>, String> {
    match fs::File::create_new(file) {
        Ok(created) => Ok(Some(created)),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(None),
        Err(e) => Err(format!("cannot make {}: {e}", file.display())),
    }
}

fn results_file(
    repo: &Path,
    started: u64,
    out: Option<PathBuf>,
) -> Result<(PathBuf, fs::File), String> {
    if let Some(file) = out {
        return match create_new(&file)? {
            Some(created) => Ok((file, created)),
            None => Err(format!(
                "{} already exists; the results go in a new file, so it will not overwrite it",
                file.display()
            )),
        };
    }
    let stem = format!("{}-{}", utc_date(started), short_commit(repo));
    let folder = repo.join(RESULTS_FOLDER);
    for number in 1.. {
        let name = if number == 1 {
            format!("{stem}.txt")
        } else {
            format!("{stem}-{number}.txt")
        };
        let file = folder.join(name);
        if let Some(created) = create_new(&file)? {
            return Ok((file, created));
        }
    }
    Err(format!("no free results file name in {}", folder.display()))
}

fn summary(records: &[Record]) -> String {
    let passed = records.iter().filter(|r| r.value().is_some()).count();
    let failed = records
        .iter()
        .filter(|r| {
            r.value().is_none()
                && matches!(
                    r.attempts.last().map(|a| &a.verdict),
                    Some(Verdict::Failed(_))
                )
        })
        .count();
    format!(
        "{passed} measured, {} rejected, {failed} failed",
        records.len() - passed - failed
    )
}

fn run(
    choice: Choice,
    out: Option<PathBuf>,
    against: Option<PathBuf>,
    pappaya: Option<PathBuf>,
    hyperfine: &Path,
) -> Result<(), String> {
    let repo = std::env::current_dir().map_err(|e| format!("cannot find this folder: {e}"))?;
    let rows = chosen_rows(choice)?;
    let stored = against
        .map(|file| read_values(&file).map(|read| (file, read)))
        .transpose()?;
    let started = now()?;
    let tree = commit(&repo);
    let (file, created) = results_file(&repo, started, out)?;
    let measured = measure(&repo, tree, &rows, started, pappaya, hyperfine);
    let written = measured.and_then(|(header, records)| {
        write_results(&file, created, &header, &records).map(|()| records)
    });
    let records = match written {
        Ok(records) => records,
        Err(reason) => {
            let _ = fs::remove_file(&file);
            return Err(reason);
        }
    };
    eprintln!(
        "pappaya-bench: {}; wrote {}",
        summary(&records),
        file.display()
    );
    if let Some((old, old_values)) = stored {
        print_comparison(&old, &old_values, &file, &read_values(&file)?);
    }
    Ok(())
}

fn write_results(
    file: &Path,
    mut created: fs::File,
    header: &Header,
    records: &[Record],
) -> Result<(), String> {
    created
        .write_all(render(header, records).as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", file.display()))
}

fn measure(
    repo: &Path,
    tree: String,
    rows: &[Row],
    started: u64,
    pappaya: Option<PathBuf>,
    hyperfine: &Path,
) -> Result<(Header, Vec<Record>), String> {
    let hyperfine = if hyperfine.components().count() > 1 {
        hyperfine
            .canonicalize()
            .map_err(|e| format!("cannot find hyperfine at {}: {e}", hyperfine.display()))?
    } else {
        hyperfine.to_path_buf()
    };
    let hyperfine_found = hyperfine_version(&hyperfine)
        .ok_or_else(|| format!("there is no hyperfine at {}", hyperfine.display()))?;
    let pappaya = match pappaya {
        Some(given) => given,
        None => default_pappaya()?,
    };
    let me = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let no_load = [f64::INFINITY; 3];
    let mut header = Header {
        commit: tree,
        machine: machine(),
        target: rustc_host(),
        system: system(),
        rustc: rustc_version(),
        hyperfine: hyperfine_found,
        started: utc_stamp(started),
        load_at_start: load_averages().unwrap_or(no_load),
        load_at_end: no_load,
    };
    let mut host =
        Host::new(repo, &pappaya, &me, &std::env::temp_dir())?.with_hyperfine(&hyperfine);
    let mut records = Vec::new();
    for row in rows {
        eprintln!("pappaya-bench: measuring {}", row.name);
        let record = settle(row, &mut host);
        for line in render_record(&record).lines() {
            eprintln!("  {line}");
        }
        records.push(record);
    }
    drop(host);
    header.load_at_end = load_averages().unwrap_or(no_load);
    Ok((header, records))
}
