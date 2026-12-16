# C++ subset ⇄ safe Rust: design decided by experiment

Owner decision (not reopened): keep the rewrite-to-subset pipeline, replace the C subset with a C++ subset, add a direct parser from that subset to safe Rust. All numbers below come from `experiments/cxx-rust/run-all.sh` (run inside `nix develop`) unless marked *prior session*; those were measured earlier in this task and are recorded on kanban card t_12614dc7 but not re-run in the final session.

Tools: clang 21.1.8, rustc 1.96.1, x86_64 Linux. Wall times are single runs, not statistics.

## Pipeline

```mermaid
flowchart LR
  A[C++17 source] --> B[clang rewrite passes: auto, overloads, defaults, ...]
  B --> C[regular C++ subset]
  C -->|clang JSON AST + PCH| D[C++-aware pivot IR]
  D --> E[safe Rust text]
  E -->|syn| D
  D --> F[C++ subset text]
```

The IR is the pivot: C++ ⇄ IR ⇄ Rust. The existing C path (clang AST → C IR → Scylla) stays.

## Q1 Subset boundary

Micro-corpus: `corpus/cxx-subset-micro/` (15 groups × 5 programs, self-checking, print a checksum). Twin column re-measured by `q1-twins.sh` (clang++ with `-D_GLIBCXX_ASSERTIONS` vs `rustc -O`, no `unsafe`, identical stdout and exit code).

| group | programs | clang++ parses | safe-Rust twin, same behaviour |
|---|---|---|---|
| structs/enums/tagged unions | 5 | 5 | 4 |
| free functions | 5 | 5 | 5 |
| references vs pointers | 5 | 5 | 4 |
| classes with methods | 5 | 5 | 4 |
| ctor/dtor (RAII) | 5 | 5 | 3 |
| operator overloading | 5 | 5 | 2 |
| templates | 5 | 5 | 3 |
| std containers | 5 | 5 | 5 |
| exceptions | 5 | 5 | 0 |
| inheritance/virtual | 5 | 5 | 1 |
| lambdas | 5 | 5 | 3 |
| range-for | 5 | 5 | 4 |
| auto | 5 | 5 | 5 |
| constexpr | 5 | 5 | 4 |
| namespaces | 5 | 5 | 4 |
| **total** | 75 | 75 | 51 |

*Prior session, not re-run:* the existing C-track frontend+IR is clean on 0/75 (a C++-aware IR is mandatory); programs that round-trip through the bijective S0+S1 subset: 27/75 (+6 with S2 extensions, +9 reachable by rewrite). Per-group round-trip counts were not recorded; the total is not broken down here.

Cuts, each with its failing example in the corpus:
- exceptions (0/5 twins): no unwinding in the subset; findings `E-EXC`.
- inheritance/virtual (1/5): no safe one-to-one form without trait objects changing layout/dispatch.
- raw/untagged unions and raw pointers/arithmetic: no safe twin (`01_raw_ptr`, `05_untagged_union`).
- operator overloading: only value operators that map to `std::ops` traits; `operator[]` by value, `operator=`, `operator()` cut.
- multi-field or array aggregates with destructors: C++ destroys in reverse, Rust drops in forward order (see Q4).
- generic or mutably-aliasing lambdas, template specialisation/SFINAE, `if constexpr`, ADL/reopened namespaces: no one-to-one twin.
- `auto`, overloads, default arguments: allowed in *input* but rewritten before the subset (twins 5/5 once expanded).

## Q2 Front end

Same 12-program vertical slice (`corpus/slice/`, 328 LOC) and 10 out-of-subset programs, both spikes:

| | A: clang JSON AST | B: hand-written RD parser |
|---|---|---|
| source lines (spike) | 1117 | 1296 |
| slice round-trips | 12/12 | 12/12 |
| located findings on out-of-subset input | 9/10 *(prior session)* | 10/10 (re-run) |
| time on 566-LOC JSON parser | 99 ms with `-include-pch` *(prior)* | ~1.3 ms (re-run) |
| slice without PCH | 4.4 s, 826 MB JSON *(prior)* | < 1 ms |

**Decision: clang JSON AST plus `-include-pch`**, with a source-token check for `auto`/preprocessor (clang's JSON erases deduced `auto` sugar, the one lost finding). Reason: typing (e.g. literal `0` → `usize`, overload/implicit-cast/template resolution) cannot be duplicated safely by a syntax-only parser. The RD parser is the faster and sharper-error choice only for a language we fully control; it remains useful as the checker for already-regular output.

## Q3 Reverse direction

Pivot-IR round trip on the slice and the JSON parser: C++ → IR₁ → Rust → (`syn`) IR₂ → C++ → IR₃ → Rust. Result: IR₁ = IR₂ = IR₃ and Rust₁ = Rust₂ on 12/12 slice programs and the 566-LOC JSON parser, 0 `unsafe` (`run-all.sh`, tests in `tests/slice_roundtrip.rs`). **Decision: single pivot IR; no separate printer.**

Normal form needed: items in source order with explicit sorted declarations; explicit casts; braces on every body; fixed-width integer types only; `auto` expanded; one statement per line. Not preserved by the bijection: comments, formatting, macros, include structure, `auto` spelling.

## Q4 Semantic traps (prior session, 8 categories × 5 executed programs)

| category | raw C++ matches Rust |
|---|---|
| integer promotion / overflow | 0/5 |
| division / shift | 1/5 |
| evaluation order | 5/5 on clang x86_64 (unspecified by the standard) |
| array bounds | 1/5 raw, 4/5 with `-D_GLIBCXX_ASSERTIONS` (C arrays still UB) |
| uninitialised | 1/5 |
| reference aliasing | 2/5 |
| moves vs copies | 3/5 |
| destructor order | 3/5 |
| **total** | **16/40** |

Arithmetic cost, 200M iterations, this session's `run-all.sh` (single run): C++ raw 14 ms, C++ checked helpers 97 ms (~7×), C++ wrapping 12 ms; Rust checked 18 ms, Rust wrapping 21 ms. (The earlier session saw Rust checked at 83 ms; the two disagree, so the Rust-checked cost is **not settled**. Differences in how `bench_arith.rs` is compiled are the suspected cause, unverified.)

Rules: arithmetic defaults to checked `cb::` helpers ⇄ Rust with overflow checks, explicit `cb::wrapping_*` ⇄ `.wrapping_*` for hot loops; require `-D_GLIBCXX_ASSERTIONS`; reject C arrays, uninitialised variables, mutable aliasing, use-after-move and multi-Drop aggregates with a located finding.

## Q5 Fit with the existing pipeline

`experiments/cxx-rust/q5/c-as-cxx.sh`: of the 5 single-file C programs in `corpus/programs/`, **3 compile as C++17 unchanged and behave identically** (`checksum`, `effects`, `shapes`). `heap.c` needs a cast on `void*` (malloc), `unions.c` needs enum/union scoping. The 9 `corpus/scylla-unit/*.c` files are fragments without `main`, so they could not be run (not measured as C++).

**Decision: the C++ subset sits beside the C track, then replaces it as the default** once the C corpus rewrites (`void*` casts, union tags) are passes. Scylla stays the C → Rust path; it is untouched. The differential ledger gains a third column (original C++ / regular C++ / Rust); `scripts/cxx-ledger.sh` already has this shape.

## Q6 Performance

Re-run: RD spike parses the 566-LOC JSON parser in ~1.3 ms (≈ 450k LOC/s). *Prior session:* clang spike 343 ms on the slice with PCH, 99 ms on the JSON parser (5.7k LOC/s, 89 MB RSS); 4.4 s and 826 MB JSON without PCH. Memory was not re-measured (no `/usr/bin/time` on this machine).

## Not decided / needs the owner

1. Checked arithmetic as default vs wrapping default (cost number unsettled, see Q4).
2. Whether `-D_GLIBCXX_ASSERTIONS` may be a build requirement.
3. Whether exceptions/virtual stay permanently out or get a later opt-in tier.
4. Per-group bijective round-trip counts for Q1 were not recorded and should be re-measured by milestone 1.
5. Scylla retirement timing.

## Milestones (also kanban cards)

1. C++-aware IR + clang JSON importer with `-include-pch` for S0 (structs, free functions, refs, loops, Vec/array). *Accept:* slice 12/12 equal IR round-trip.
2. IR → safe Rust printer and `syn` → IR reader. *Accept:* IR₁ = IR₂ on slice + JSON parser.
3. IR → C++ subset printer; ledger third column. *Accept:* original/regular/Rust print the same on `corpus/cxx`.
4. Checked-arithmetic `cb::` helpers and bounds/uninit/alias findings. *Accept:* Q4 corpus 40/40 equal or rejected with a located finding.
5. S1: classes with methods, single-field RAII, std containers. *Accept:* group twins 5/5 round-trip.
6. Rewrites from the C corpus (`void*` casts, union tags). *Accept:* all 5 `corpus/programs` pass as C++.
