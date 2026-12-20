pub const CRATE_NAME: &str = "pappaya_rt";
pub const ROOT: &str = "lib.rs";

pub const FILES: [(&str, &str); 10] = [
    ("lib.rs", include_str!("../../pappaya-rt/src/lib.rs")),
    ("abort.rs", include_str!("../../pappaya-rt/src/abort.rs")),
    (
        "context.rs",
        include_str!("../../pappaya-rt/src/context.rs"),
    ),
    (
        "diagnostics.rs",
        include_str!("../../pappaya-rt/src/diagnostics.rs"),
    ),
    ("io.rs", include_str!("../../pappaya-rt/src/io.rs")),
    ("list.rs", include_str!("../../pappaya-rt/src/list.rs")),
    (
        "numbers.rs",
        include_str!("../../pappaya-rt/src/numbers.rs"),
    ),
    ("show.rs", include_str!("../../pappaya-rt/src/show.rs")),
    (
        "streams.rs",
        include_str!("../../pappaya-rt/src/streams.rs"),
    ),
    ("text.rs", include_str!("../../pappaya-rt/src/text.rs")),
];
