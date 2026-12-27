# pappaya-cli/tests/agent_kit_maker

Shared by `agent_kit.rs`, the read-only test of the agent kit, and `agent_kit_writer.rs`, the command `just agent-kit` runs, through `mod agent_kit_maker;`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `llms`, which makes `docs/agents/llms.txt` from `docs/agents/sources.txt` and the `pappaya` binary; the block format (`Program`, `program_of`, `rendered`, `label_faults` with its typed `Fault`); `strays`, which checks the source list and returns a typed `Stray` for each problem; and `executed` and `built`, which run a program, a command or a built program in a new folder inside another that holds one file beside it (`Fresh`), after the guide's path screening (`screened`, through `guide_examples::path_problem`), and fail if the run touched anything outside its folder. The agent kit uses `runnable::copy` to put the built program in the new folder. The process running the tests never opens that copy for writing, so another thread starting a child cannot pass the child a writable descriptor for the copy. If a kit example fails to launch, `executed` reports the executable name, fixture arguments and operating system error, leaving the environment and temporary directory out. A missing executable checks that report with a spaced argument and a private fixture value. |
