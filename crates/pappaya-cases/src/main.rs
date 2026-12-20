use clap::Parser;
use pappaya_cases::case::cases_in;
use pappaya_cases::inventory::{INVENTORY_FILE, changed_tallies, inventory};
use pappaya_cases::spec_cases_folder;
use pappaya_cases::table::{RowProblem, case_table};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const README: &str = "README.md";

#[derive(Parser)]
#[command(
    name = "pappaya-cases",
    about = "Write the inventory of the exact English cases and the Rule, Files and Expect cells of their README's case table"
)]
struct Cli {
    #[arg(
        value_name = "FOLDER",
        help = "The folder of cases, spec/english-conformance when none is given"
    )]
    folder: Option<PathBuf>,
}

fn read(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn write(path: &Path, held: &str, made: &str) -> Result<Option<String>, String> {
    if held == made {
        return Ok(None);
    }
    fs::write(path, made).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(format!("wrote {}", path.display())))
}

fn regenerate(folder: &Path) -> Result<Vec<String>, Vec<String>> {
    let one = |problem: String| vec![problem];
    let cases = cases_in(folder).map_err(one)?;
    let readme_path = folder.join(README);
    let readme = read(&readme_path).map_err(one)?;
    let table = case_table(&readme, &cases).map_err(|e| vec![e.to_string()])?;
    let unwritable: Vec<String> = table
        .problems
        .iter()
        .filter(|problem| !problem.is_generated_cell())
        .map(RowProblem::to_string)
        .collect();
    if !unwritable.is_empty() {
        return Err([unwritable, one("nothing was written".to_string())].concat());
    }
    let inventory_path = folder.join(INVENTORY_FILE);
    let held_inventory = read(&inventory_path).map_err(one)?;
    let changes = changed_tallies(&held_inventory, &cases);
    let mut written: Vec<String> = Vec::new();
    written.extend(write(&inventory_path, &held_inventory, &inventory(&cases)).map_err(one)?);
    written.extend(changes.iter().map(|change| format!("  {change}")));
    written.extend(write(&readme_path, &readme, &table.text).map_err(one)?);
    written.extend(table.problems.iter().map(|problem| format!("  {problem}")));
    Ok(written)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let folder = cli.folder.unwrap_or_else(spec_cases_folder);
    match regenerate(&folder) {
        Ok(written) if written.is_empty() => {
            println!("{}: nothing to write", folder.display());
            ExitCode::SUCCESS
        }
        Ok(written) => {
            for line in written {
                println!("{line}");
            }
            ExitCode::SUCCESS
        }
        Err(problems) => {
            for problem in problems {
                eprintln!("error: {problem}");
            }
            ExitCode::FAILURE
        }
    }
}
