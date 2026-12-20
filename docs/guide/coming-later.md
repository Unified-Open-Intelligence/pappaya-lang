# Coming later

This page names selected features that Pappaya does not have yet, and says in a line what each lacks today. It is not a full list. Until it is built, the guide shows no code for it, because every program in the guide must run.

| What | Today |
|---|---|
| Effects | No effect sets on functions, run-once steps, cancelling, virtual time and replay, or permissions checked against a signed manifest. |
| Imports | A Pappaya English program can span a folder. Put statements in `main.pap` and share definitions across the folder’s `.pap` files. Package imports are unavailable. |
| Maps, and any value as text | There are lists, but no map from keys to values. Only an `Int` has `to_string`. What `main` gives back is written by one rule: `()` and `Ok(())` write nothing, any other `Ok(v)` writes `v`, `Err(e)` writes `error: ` and `e` to standard error, and any other value writes itself in a fixed form, such as `Point { x: 3, y: -1 }`. |
| Generics of your own | You cannot write a function or a type that works for any type, as the built-in `List[T]` and `Option[T]` do. Small generics are planned only where English or the standard library needs them. |
| More maths | The full catalogue of maths functions and formulas: no functions on `Float` such as a square root, no conversion between `Int` and `Float`, no exact decimals, and no arrays or matrices. |
| The AI package and agents | No language models, speech to text, text to speech or embeddings, and no agent protocols such as MCP. |
| User interfaces | No screens, pages or components. |
| Bridges to Rust, C and Python | A program cannot call code written in another language. Bridges are planned to Rust and C, and to Python through a separate process. C++ is not in the plan. |
| JavaScript and Next.js | No bridge to npm packages, React components or Next.js. |
| Caches and Redis | No cache, in memory or in Redis. |
| Databases | No database. Files are the only storage. |
| Cross-compiling | `build` builds a strict `.papx` file, an exact English `.pap` file or a folder program into a native executable for the machine it runs on. It cannot build for another machine. |
| Deployment | No Docker images, Kubernetes, LXC or pods. |
| Time and dates | No dates, times, time zones, durations, calendars or schedules. |
| Science | No units of measure, chemistry, physics or other domain packages. |
| Concurrency | A program does one thing at a time: no parallel or asynchronous work. |
| Text | No regular expressions, text search or formatting beyond the built-ins. |
| Data formats | No package that reads or writes CSV, JSON, YAML, TOML, XML, Protocol Buffers or Parquet. A program can still take simple CSV apart itself with `split`, as `examples/csv-total.papx` does. |
| Cryptography and secrets | No hashing, signing, encryption or secret values. |
| Observability and debugging | No logs, traces or metrics, and no debugger or profiler. |
| GPU, SIMD and tensors | No fast numeric computing on a GPU or with SIMD, and no tensors. |
| Media and documents | No images, video, PDF or office files. |
| Other human languages | Pappaya is written only in English, and apps cannot be localised. |
| Stability and editions | No versions, editions or backward-compatibility promise yet. |
| Quantum computing | No quantum computing or quantum maths. |

The compiler accepts exact English directly. You can write a `.pap` file or ask an agent to draft one. A built-in translator for freer English is still a proposal. See [chapter 1](01-a-first-program.md) for the English you can use today.
