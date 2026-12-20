# pappaya-cli/tests/command

Shared by `agent_kit.rs`, `agent_kit_writer.rs`, `build.rs`, `call_depth.rs`, `chapter_one.rs`, `clean_folder.rs`, `cli.rs`, `closed_stderr.rs`, `closed_stdout.rs`, `conformance.rs`, `diagnostic_format.rs`, `diagnostics_json.rs`, `docs.rs`, `edition_policy.rs`, `english.rs`, `examples.rs`, `float_table.rs`, `fmt.rs`, `front_door.rs`, `grammar_gaps.rs`, `guide.rs`, `inlined_aborts.rs`, `internal_error.rs`, `native.rs`, `rename.rs`, `report.rs`, `report_writes.rs`, `rule_registry.rs`, `safety.rs`, `spec.rs`, `upgrade_rule.rs` and `visibility.rs` through `mod command;`, and by `agent_kit_maker`, `run` and `spec_part`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `colourless(command)` removes `NO_COLOR`, `CLICOLOR_FORCE` and `CLICOLOR` from a command's environment, and `pappaya()` is the `pappaya` binary started that way, so no test depends on the colour settings of the shell that runs it. |
