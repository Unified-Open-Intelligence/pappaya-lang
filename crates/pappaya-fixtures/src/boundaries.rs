use std::path::{Path, PathBuf};

pub fn programs() -> [PathBuf; 3] {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/english-boundaries");
    [
        "e7-long-list-holding-a-call",
        "e11-call-holding-a-call-past-sixteen-commas",
        "e15-kind-nested-to-the-limit",
    ]
    .map(|name| dir.join(format!("{name}.expect")))
}
