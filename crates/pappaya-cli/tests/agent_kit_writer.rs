mod agent_kit_maker;
mod bounded;
mod command;
mod guide_examples;
mod root;
mod runnable;

use std::fs;

use agent_kit_maker::{LLMS, llms};
use root::repo_root;

fn main() {
    let root = repo_root();
    let made = llms(&root);
    let written = root.join(LLMS);
    match fs::read(&written) {
        Ok(held) if held == made.as_bytes() => println!("{LLMS} is already what its sources give"),
        _ => {
            fs::write(&written, &made).unwrap_or_else(|e| panic!("cannot write {LLMS}: {e}"));
            println!("wrote {LLMS}");
        }
    }
}
