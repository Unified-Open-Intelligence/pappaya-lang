# Grammar measurements

| File | What it does |
|---|---|
| `mod.rs` | Holds the arithmetic reference functions, input bounds, JSON refusal cases and expected results. The runner drains both output streams, enforces time and byte limits, and terminates the process group on failure. It calls `libc::kill` with a checked process group ID and signal zero to test whether any member remains. |
