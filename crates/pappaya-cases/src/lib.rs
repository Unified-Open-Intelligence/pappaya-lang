pub mod case;
pub mod inventory;
pub mod table;

use std::path::{Path, PathBuf};

pub fn spec_cases_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/english-conformance")
}
