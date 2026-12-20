# Known gaps and checks

This page is generated. Run `just known-holes` to update it. See [what to trust](trust-v0.md) before relying on a check.

## Readings the language rules exclude

Each row gives a rule and an example that exercises it. Other mistakes can still mislead a reader.

| What could mislead you | What the language does | Check |
|---|---|---|
| A pattern quietly reuses a constant as a new name | E4.3 refuses the binding with G0006. | [Pattern and constant](english-conformance/e4-bound-name-as-a-constant.expect) |
| Code looks like a comment | S1 and E1 have no comment syntax. | [Strict comment](../conformance/s1-lexical/comment-line.expect) and [English commentary](english-conformance/e1-commentary-refused.expect) |
| A name contains a lookalike letter from a different alphabet | S1 restricts strict identifiers to ASCII. | [Non-ASCII name](../conformance/s1-lexical/non-ascii-name.expect) |
| A macro or an overloaded operator gives a familiar expression a new meaning | S2 provides neither facility. | [Attempts to declare both](../crates/pappaya-cli/tests/trust.rs) |
| A local hides a parameter | R11 refuses the second binding with E0113. | [Reused parameter](../conformance/r11-top-level/local-reuses-parameter.expect) |
| The explanation uses different arithmetic | E7 maps the English operators to the strict expression itself. | [Order of operations](english-conformance/e7-times-first.expect) |
| An explanation silently changes the strict program | Under E13.2, `explain` checks the English it generates for strict code before printing it. It can refuse. | [Read-back and operator limits](../crates/pappaya-cli/tests/english.rs) |
| A sentence has two readings | E11.3 refuses an ambiguous reading with G0002. | [Two groupings](english-conformance/e11-two-readings-listed.expect) |

## What the evidence supports

| Claim or question | Evidence and limit |
|---|---|
| Are the specified cases checked? | [Core conformance](../conformance/README.md) and [English cases](english-conformance/inventory.md) compare runs with recorded expectations. They cover examples. |
| Do the two execution paths agree? | [Native comparisons](../crates/pappaya-cli/tests/native.rs) exercise the interpreter and binaries on selected inputs. They share the reader and checker. |
| How long are the explanations? | [The word test](../crates/pappaya-english/tests/sayback_words.rs) enforces 25 words per sentence in the stated corpus. A user program can have longer sentences. |
| Can every accepted program be called memory-safe? | Pending. [Runtime assumptions](../crates/pappaya-rt/src/README.md) and the conformance runs leave unchecked code and host behavior. |
| Can a program use only permissions in a manifest? | Pending. This requires an authority test that attempts an undeclared action and observes its refusal before any effect. No such guarantee applies today. |

## Reported gaps

A dash in the user column means we have no recorded user report. It does not mean nobody encountered the problem. A closed entry keeps its regression case.

| ID | Kind | What happened | Found by | State | User report | Case |
|---|---|---|---|---|---|---|
| E13-257 | misleading say-back | A strict sum with 257 additions could produce English the reader refused. Now `explain` exits 3 without printing a program. | Project boundary test | closed | — | [Operator boundary](../crates/pappaya-cli/tests/english.rs) |
| D1-probe | stage | A failed toolchain probe used to look like a build file error. It now reports `toolchain` and keeps exit status 74. | Diagnostic specification | closed | — | [Missing and failing linker](../crates/pappaya-cli/tests/diagnostics_json.rs) |
| D1-native | format | Native executables used to ignore `PAPPAYA_DIAGNOSTICS=json`. Newly built programs emit versioned records on standard error when requested. | Diagnostic specification | closed | — | [Native switch and output](../crates/pappaya-cli/tests/diagnostic_format.rs) |

## Open gaps

A specification row describes the intended behavior. A test of the table checks that description. The listed behavior is still missing in the stated mode. The [diagnostic contract](diagnostics-v1.md#what-this-is) describes how tools can distinguish a program’s output from a compiler error.

| ID | Kind | Case | Found by | State | User report | Check |
|---|---|---|---|---|---|---|
| editions-v0-frozen | not yet enforced | Frozen · edition enforcement | [editions-v0.md](editions-v0.md#editions) | open | — | [Edition policy](../crates/pappaya-cli/tests/edition_policy.rs) |
| editions-v0-selection | not yet enforced | Selection · edition enforcement | [editions-v0.md](editions-v0.md#editions) | open | — | [Edition policy](../crates/pappaya-cli/tests/edition_policy.rs) |
| editions-v0-corpus | not yet enforced | Corpus · edition enforcement | [editions-v0.md](editions-v0.md#editions) | open | — | [Edition policy](../crates/pappaya-cli/tests/edition_policy.rs) |
| editions-v0-compatibility | not yet enforced | Compatibility · edition enforcement | [editions-v0.md](editions-v0.md#editions) | open | — | [Edition policy](../crates/pappaya-cli/tests/edition_policy.rs) |
| editions-v0-unknown-edition | not yet enforced | Unknown edition · edition enforcement | [editions-v0.md](editions-v0.md#editions) | open | — | [Edition policy](../crates/pappaya-cli/tests/edition_policy.rs) |
| editions-v0-migration | not yet enforced | Migration · edition enforcement | [editions-v0.md](editions-v0.md#editions) | open | — | [Edition policy](../crates/pappaya-cli/tests/edition_policy.rs) |
| editions-v0-selection-accepted | not yet enforced | Selection, accepted · edition enforcement | [editions-v0.md](editions-v0.md#editions) | open | — | [Edition policy](../crates/pappaya-cli/tests/edition_policy.rs) |
| editions-v0-selection-refused | not yet enforced | Selection, refused · edition enforcement | [editions-v0.md](editions-v0.md#editions) | open | — | [Edition policy](../crates/pappaya-cli/tests/edition_policy.rs) |
| editions-v0-unknown-edition-accepted | not yet enforced | Unknown edition, accepted · edition enforcement | [editions-v0.md](editions-v0.md#editions) | open | — | [Edition policy](../crates/pappaya-cli/tests/edition_policy.rs) |
| editions-v0-unknown-edition-refused | not yet enforced | Unknown edition, refused · edition enforcement | [editions-v0.md](editions-v0.md#editions) | open | — | [Edition policy](../crates/pappaya-cli/tests/edition_policy.rs) |
| editions-v0-migration-accepted | not yet enforced | Migration, accepted · edition enforcement | [editions-v0.md](editions-v0.md#editions) | open | — | [Edition policy](../crates/pappaya-cli/tests/edition_policy.rs) |
| editions-v0-migration-refused | not yet enforced | Migration, refused · edition enforcement | [editions-v0.md](editions-v0.md#editions) | open | — | [Edition policy](../crates/pappaya-cli/tests/edition_policy.rs) |
| editions-v0-protected-inputs | not yet enforced | Protected inputs · approval checks | [editions-v0.md](editions-v0.md#upgrades) | open | — | [Upgrade rule](../crates/pappaya-cli/tests/upgrade_rule.rs) |
| editions-v0-approval | not yet enforced | Approval · approval checks and edition enforcement | [editions-v0.md](editions-v0.md#upgrades) | open | — | [Upgrade rule](../crates/pappaya-cli/tests/upgrade_rule.rs) |
| editions-v0-journal | not yet enforced | Journal · journal migration | [editions-v0.md](editions-v0.md#upgrades) | open | — | [Upgrade rule](../crates/pappaya-cli/tests/upgrade_rule.rs) |
| editions-v0-approval-kept | not yet enforced | Approval, kept · approval checks | [editions-v0.md](editions-v0.md#upgrades) | open | — | [Upgrade rule](../crates/pappaya-cli/tests/upgrade_rule.rs) |
| editions-v0-approval-refused | not yet enforced | Approval, refused · approval checks and edition enforcement | [editions-v0.md](editions-v0.md#upgrades) | open | — | [Upgrade rule](../crates/pappaya-cli/tests/upgrade_rule.rs) |
| editions-v0-approval-edition-broken | not yet enforced | Approval, edition broken · approval checks | [editions-v0.md](editions-v0.md#upgrades) | open | — | [Upgrade rule](../crates/pappaya-cli/tests/upgrade_rule.rs) |
| editions-v0-journal-migrated | not yet enforced | Journal, migrated · journal migration | [editions-v0.md](editions-v0.md#upgrades) | open | — | [Upgrade rule](../crates/pappaya-cli/tests/upgrade_rule.rs) |
| editions-v0-journal-refused | not yet enforced | Journal, refused · journal migration | [editions-v0.md](editions-v0.md#upgrades) | open | — | [Upgrade rule](../crates/pappaya-cli/tests/upgrade_rule.rs) |
| pappaya-v0-one-buffer-of-one-value-run | not yet enforced | One buffer of one value (run) · interpreter allocation checks | [pappaya-v0.md](pappaya-v0.md#limits) | open | — | [Limit table](../crates/pappaya-cli/tests/limits_table.rs) |
| pappaya-v0-one-buffer-of-one-value-native | not yet enforced | One buffer of one value (native) · native resource checks | [pappaya-v0.md](pappaya-v0.md#limits) | open | — | [Limit table](../crates/pappaya-cli/tests/limits_table.rs) |
| pappaya-v0-allocation-the-system-refuses-run | not yet enforced | Allocation the system refuses (run) · interpreter allocation checks | [pappaya-v0.md](pappaya-v0.md#limits) | open | — | [Limit table](../crates/pappaya-cli/tests/limits_table.rs) |
| pappaya-v0-allocation-the-system-refuses-budgeted | not yet enforced | Allocation the system refuses (budgeted) · interpreter allocation checks | [pappaya-v0.md](pappaya-v0.md#limits) | open | — | [Limit table](../crates/pappaya-cli/tests/limits_table.rs) |
| pappaya-v0-thread-refused-at-start-native | not yet enforced | Thread refused at start (native) · native resource checks | [pappaya-v0.md](pappaya-v0.md#limits) | open | — | [Limit table](../crates/pappaya-cli/tests/limits_table.rs) |
| pappaya-v0-memory-of-a-budgeted-run-budgeted | not yet enforced | Memory of a budgeted run (budgeted) · interpreter allocation checks | [pappaya-v0.md](pappaya-v0.md#limits) | open | — | [Limit table](../crates/pappaya-cli/tests/limits_table.rs) |
| pappaya-v0-no-operating-system-no-os | not yet enforced | No operating system (no-OS) · bare metal support | [pappaya-v0.md](pappaya-v0.md#limits) | open | — | [Limit table](../crates/pappaya-cli/tests/limits_table.rs) |
