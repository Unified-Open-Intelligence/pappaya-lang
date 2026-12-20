use std::path::PathBuf;

use crate::programs::programs_in;

const PROGRAM_ROOTS: [&str; 3] = ["conformance", "examples", "spec/english-conformance"];

pub fn programs_ending_in(extension: &str) -> Vec<PathBuf> {
    PROGRAM_ROOTS
        .iter()
        .flat_map(|root| programs_in(root, extension))
        .collect()
}
