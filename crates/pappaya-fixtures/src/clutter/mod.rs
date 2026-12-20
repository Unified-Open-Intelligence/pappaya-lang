pub const LOCAL_CLUTTER: [&str; 2] = [".DS_Store", "*.swp"];

pub fn is_local_clutter(name: &str, ignore_case: bool) -> bool {
    let same = |left: &str, right: &str| match ignore_case {
        true => left.eq_ignore_ascii_case(right),
        false => left == right,
    };
    LOCAL_CLUTTER
        .iter()
        .any(|pattern| match pattern.strip_prefix('*') {
            Some(ending) => name
                .len()
                .checked_sub(ending.len())
                .and_then(|start| name.get(start..))
                .is_some_and(|end| same(end, ending)),
            None => same(name, pattern),
        })
}
