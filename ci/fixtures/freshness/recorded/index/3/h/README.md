# h

| File | What it holds |
| --- | --- |
| `hex` | The index entry of `hex`: its lines for `0.4.0`, `0.4.1` (yanked), `0.4.2` and `0.4.3` as crates.io serves them, and two lines written by hand: `0.5.0-alpha.1`, a pre-release newer than every stable release, which the check must never take for the newest, and `0.6.0`, yanked, newer than every release. |
| `hey` | An empty index entry, written by hand, which the check must refuse rather than read as no newer release. |
