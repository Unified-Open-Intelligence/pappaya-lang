# bench/rows

One file per row, in a folder per command. A row's name is its folder and its file name without `.row`, such as `native/hello`. The file format is in `bench/README.md`.

| Folder | What its rows measure |
| --- | --- |
| `native` | A built program, start to exit, in ms; and the four nanosecond operations. Each program is measured in strict Pappaya and, in a row whose name ends in `-pap`, in exact English. |
| `run` | `pappaya run`, which checks the program and then interprets it, in ms. |
| `check` | `pappaya check`, in ms, and how reading nested English grows. |
| `build` | `pappaya build`, cold and warm, in ms, of strict and of exact English programs. |
| `size` | The size of a built program, in bytes. |
