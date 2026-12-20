pub const OBSOLETE: [&str; 5] = [
    "Today only strict Pappaya is built",
    "nothing reads that English yet",
    "It does not compile a program yet.",
    "The English that compiles is not built yet either.",
    "Building exact English ... in progress",
];

pub fn public_page(path: &str) -> bool {
    path.ends_with(".md")
        && (matches!(
            path,
            "README.md"
                | "CONTRIBUTING.md"
                | "CREDITS.md"
                | "GOVERNANCE.md"
                | "SECURITY.md"
                | "TRADEMARKS.md"
                | "CODE_OF_CONDUCT.md"
                | "docs/README.md"
        ) || [
            ".github/",
            "bench/",
            "brand/",
            "ci/",
            "conformance/",
            "crates/",
            "docs/agents/",
            "docs/guide/",
            "editors/",
            "examples/",
            "spec/",
        ]
        .iter()
        .any(|root| path.starts_with(root)))
}

pub fn refuted(page: &str, claim: &str) -> bool {
    if let Some((head, tail)) = claim.split_once(" ... ") {
        page.lines().any(|line| {
            line.split_once(head)
                .is_some_and(|(_, rest)| rest.contains(tail))
        })
    } else {
        page.contains(claim)
    }
}
