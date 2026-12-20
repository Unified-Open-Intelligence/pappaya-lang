# pappaya-cli/tests/markdown

Shared by `front_door.rs`, `repo_rules.rs` and `docs.rs` through `pub mod markdown;`, so other tests do not build it. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | The one place that reads Markdown, for `front_door.rs` and `repo_rules.rs`. `parse` runs pulldown-cmark (CommonMark plus GitHub's tables and strikethrough; GitHub itself renders with cmark-gfm, so rare differences are possible) and walks its events once into a `Document`: each code block (`CodeBlock`: the `##` section it sits under, its `Block` of language and text, where the language is the whole info string or `indented`, and whether a fence closed), the code spans, the source range of each piece of HTML, each link and image target, each heading's text, each piece of prose text with its source range, and the reference definitions the parser resolved. |
