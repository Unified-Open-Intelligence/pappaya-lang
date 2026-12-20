mod command;
mod root;
pub mod spec_part;
mod trust_ledger;

use std::fs;

use root::repo_root;
use trust_ledger::{OUTPUT, ledger};

fn main() {
    let root = repo_root();
    let content = ledger(&root);
    let destination = root.join(OUTPUT);
    if fs::read(&destination).as_deref().ok() == Some(content.as_bytes()) {
        println!("{OUTPUT} is current");
        return;
    }
    fs::write(destination, content).unwrap_or_else(|err| panic!("cannot write {OUTPUT}: {err}"));
    println!("wrote {OUTPUT}");
}
