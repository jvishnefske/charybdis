# What charybdis takes from transpiler5

[transpiler5](https://github.com/jvishnefske/transpiler5) ("EmitRust") is
the sibling project: an out-of-tree MLIR dialect and C++ toolchain that
translates C and a subset of C++17 to safe Rust directly. charybdis has a
different shape (it rewrites C to C and leaves the Rust to Scylla), so
nothing of transpiler5's architecture or code is imported. Individual ideas
are adopted only where one small step could be verified on its own. This
file records each decision and the run that justified it.

## Taken

| What | How it is used here | Verification |
|---|---|---|
| Differential testing as the definition of "works": the original built with clang and the translation must produce byte-identical stdout and the same exit code. | `crates/charybdis/src/ledger.rs`, three comparison points instead of one: original vs regularized C, then vs Scylla's Rust. | `tests/ledger.rs`. The method found real defects on its first run: one program (c-testsuite 00105) whose Scylla output loops forever, and 12 more c-testsuite programs the checker accepted and Scylla or rustc refused. Ten of those became rules or passes (docs/scylla-subset.md); two remain and are recorded in the ledger. |
| A ratcheted conformance ledger checked into the repository, so that a regression fails the build and progress has to be recorded. | `corpus/ledger/*.txt`, one line per program. Stricter than transpiler5's in one respect: it is a two-way ratchet and a behaviour difference can never be recorded. | `ledger::tests::ratchet_flags_regressions_progress_and_missing_rows`, `miscompiles_always_fail_even_when_recorded` |
| c-testsuite `single-exec` as the per-construct C corpus. | Flake input pinned to commit `5c727565`, not vendored; `C_TESTSUITE` points at it in the dev shell and in the package check. | `tests/ledger.rs::c_testsuite` over all 220 programs |
| Located diagnostics for unsupported constructs, never a silent guess. | Every checker finding is `file:line:col: [RULE] message`; IR nodes that are not modelled print as a call to an undeclared function so that the output cannot compile. | `tests/subset.rs::reject_samples_report_their_rule_with_a_location`, `print::tests::unsupported_nodes_cannot_compile_silently` |
| The licence. | AGPL-3.0-or-later, as in transpiler5. | `LICENSE` |

## Declined

| What | Why |
|---|---|
| The MLIR dialect and the C++/meson toolchain. | charybdis's output is C for Scylla, not Rust; an MLIR round trip would lose the source-level shape Scylla's translation depends on (which pointer is an array, which statement is a `for`). It would also add an LLVM build to a Rust project on a machine without a system C compiler. |
| Its direct C-to-Rust lowering rules (ownership, zero-`unsafe` strategy). | That is Scylla's and KaRaMeL's job here; duplicating it would give two translators to keep in agreement. |
| Its `Cpp17Suite` and `CppStdSuite` corpora and its C++ lowering. | No C++ support exists in charybdis yet, so there is nothing they could verify. They are the intended starting corpus when the C++ subset is built. |
| Its slice of llvm-test-suite. | Larger programs than the passes can regularize today; adding them now would only add rows that stop at the first rule. |

## A comparison that should not be over-read

transpiler5's c-testsuite ledger records 220 of 220 programs passing.
charybdis's records 133 of 220 reaching equivalent Rust
(`corpus/ledger/c-testsuite.txt`). The numbers measure different things:
transpiler5 emits Rust itself and can choose any encoding, while charybdis
must first reach the small input language of Scylla, which has no strings,
no `goto`, no unions, no function pointer calls and no null pointers.
