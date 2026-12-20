# pappaya-fixtures/src/clutter

The guide reader and chapter tests use one rule for files that the checkout ignores.

| File | What it holds |
|---|---|
| `mod.rs` | `LOCAL_CLUTTER`, the names a desktop or editor leaves in a folder and the repository's `.gitignore` ignores: Finder's `.DS_Store` and Vim's `*.swp` (a leading `*` matches any start), and `is_local_clutter(name, ignore_case)`, true only for a name that matches one of them, in any ASCII letter case when `ignore_case` is set. `pages_in` in `guide_examples` skips such a plain file when it lists the guide folder, ignoring case exactly when the checkout's Git does (`core.ignorecase`); `guide.rs` checks that `.gitignore` ignores every pattern in the list and that the skip equals `git check-ignore`; `chapter_one.rs` skips such an entry, matching case exactly, when it checks that every fixture has its partner. Any other name, hidden or not, is still checked. |
