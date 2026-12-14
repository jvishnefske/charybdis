# charybdis

charybdis reads a C project, links it into one program, rewrites it into
the restricted "regular" C that
[Scylla](https://github.com/AeneasVerif/scylla) translates to safe Rust,
and proves by running both that the rewrite did not change behaviour. What
it cannot rewrite it reports, one located finding per construct.

```
C project ──▶ charybdis ──▶ regular C ──▶ Scylla ──▶ Rust without `unsafe`
               │                                        │
               └── differential ledger: original C, regular C and Rust
                   must print the same and exit the same
```

It is for computational C: arithmetic, arrays, structs, structured control
flow. It is not a general C-to-Rust translator, and
[docs/product.md](docs/product.md) says plainly why not and what the plan
is.

A second, separate track does the same for C++ without Scylla: a subset of
C++ that is a bijection onto a subset of safe Rust, and a rewriter into it
([below](#the-c-track-regular-c--safe-rust)).

## What works today

Measured with Scylla `416af8c` and rustc 1.96.1; the command is in the last
column.

| Corpus | Programs | Rewrite keeps behaviour | In the subset | Rust runs identically | Command |
|---|---|---|---|---|---|
| Scylla's own unit tests | 9 | 9 | 9 | 9 | `./scripts/ledger.sh` |
| Hand-written (`corpus/programs`) | 6 | 6 | 5 | 5 | `./scripts/ledger.sh` |
| c-testsuite `single-exec` | 220 | 198 | 136 | 134 | `./scripts/ledger.sh` |
| the same 220 through Scylla alone | 220 | | | 77, and 1 wrong | `./scripts/scylla-alone.sh` |

No corpus program is miscompiled by a rewrite; the ledger cannot record
one. That is a statement about the corpus: one miscompile it did not
exercise (a library function's globals) was found and fixed, see
[docs/product.md](docs/product.md#dx).

Real projects, unmodified upstream sources (`cargo test --test projects`):

| Project | Units | Linked and written back as one C file | After every rewrite pass | Findings left before the subset |
|---|---|---|---|---|
| bzip2 1.0.8 | 8 | behaves like the original | behaves like the original | 1,867 of 2,103 |
| zlib 1.3.2 | 15 | behaves like the original | behaves like the original | 1,897 of 2,565 |

"Behaves like the original": built with clang and compared on stdout and
exit code over eight scenarios each (compression levels, round trip,
truncated and foreign input, zlib's own API self-test).

Function by function, each with everything it calls (`charybdis report`):

| Project | Functions | In the subset as written | After rewriting | Blocked | Scylla accepts and rustc builds |
|---|---|---|---|---|---|
| bzip2 1.0.8 | 108 | 13 | +1 | 94 | all 14 |
| zlib 1.3.2 | 159 | 9 | +2 | 148 | all 11 |

| Piece | State |
|---|---|
| Front end: clang JSON AST, `compile_commands.json` or `make -n`, cross-unit linking | works on the corpora and the two projects above |
| `check-regular`: Scylla's input language as a checker, 50 rules, each tied to Scylla's source | validated against real Scylla on 24 accepted and 64 rejected samples |
| Ten rewrite passes (switch shapes, side effects, mutable globals, `printf`, initializers, promotions, `for`/`continue`) | each proved by the ledger |
| Heap code: `malloc`, `calloc`, `free`, `memcpy`, `memset` in the shapes Scylla matches | a corpus program using all five reaches equivalent Rust |
| Workarounds for fourteen Scylla defects, nine of which produce wrong Rust | each has a sample that still reproduces it |

## The C++ track: regular C++ ⇄ safe Rust

A second, independent track (no Scylla): a subset S of C++ ("regular C++")
that maps one to one onto a subset R of safe Rust, and a clang LibTooling
rewriter that moves ordinary C++ into S. Defined in
[docs/bijection.md](docs/bijection.md); the passes are in
[docs/cxx-passes.md](docs/cxx-passes.md).

```
C++ ──cxx-regularize (19 LibTooling passes, to a fixpoint)──▶ regular C++
regular C++ ──φ──▶ safe Rust        safe Rust (of the image) ──ψ──▶ regular C++
```

S is C++ written the way Rust is: fixed-width integers, every variable
initialised, arithmetic through `cb::` helpers that abort exactly where
Rust panics, `std::array`/`std::span`/`std::vector`/`std::optional`,
references only as parameters, no aliasing of mutable arguments, no
evaluation-order dependence, structured control flow. **S0** is that core
(free functions, `enum class`, aggregate structs, the library types,
`switch` ⇄ `match`); **S1** adds methods ⇄ `impl`, constructors and
destructors ⇄ `new`/`Drop`, `std::unique_ptr` ⇄ `Box`, `std::move`,
function templates with `cb::Integer` ⇄ generic `fn`s with a bound,
`std::variant` + `switch (s.index())` ⇄ `enum` + `match`, `std::expected`
⇄ `Result`, and non-generic `[&]` lambdas ⇄ closures.

The laws, and where each is checked:

- **L1 (round trip):** ψ(φ(s)) is s's canonical C++ and φ(ψ(r)) is r's
  canonical Rust, byte for byte.
- **L2 (behaviour):** s built with clang++ and φ(s) built with rustc
  (`overflow-checks`, `panic = "abort"`) print the same and end the same
  way (exit code, or SIGABRT on both sides).
- **L3 (honesty):** anything outside S or R is rejected with
  `file:line:col: [RULE] message` (81 rule ids), never translated.
- **L4:** the Rust has no `unsafe` token and no `allow` beyond its fixed
  prelude.

Measured on this commit (rustc 1.96.1, clang 21.1.8, libstdc++ 15):

| What | Result | Command |
|---|---|---|
| Corpus: hand-written S0 (42), S1 (12), external-style (22) | 76 of 76 in the subset; 76 Rust behaves identically (L2); 76 round trips exact (L1) | `./scripts/cxx-ledger.sh` |
| Ordinary C++ needing the rewriter (16) | 16 of 16 rewritten with identical behaviour; 5 reach the subset, and their Rust behaves identically | `./scripts/cxx-ledger.sh` |
| Reject samples (63, one reason each) | 63 of 63 rejected with the rule they name | `./scripts/cxx-ledger.sh` |
| Generated S0 programs, L1 and L4 | 1,000 of 1,000 seeds | `CHARYBDIS_PROP_CASES=1000 cargo test --release -p charybdis-cxx --test gen_laws prop_l1` |
| Generated S0 programs, L2 | 300 of 300 programs | `cargo test --release -p charybdis-cxx --test gen_laws -- --ignored prop_l2` |
| Runtime helpers against Rust's operators | 34,555 edge cases, all equal | `cargo test -p charybdis-cxx --test runtime_matches_rust_operators` |

No row of `corpus/ledger/cxx.txt` records a behaviour difference: the
ledger cannot record one.

```sh
charybdis cxx check prog.cpp                # findings, exit 1 if outside S
charybdis cxx to-rust prog.cpp -o prog.rs   # φ
charybdis cxx to-cxx prog.rs -o back.cpp    # ψ (Rust of the image only)
charybdis cxx roundtrip prog.cpp            # L1, both directions
charybdis cxx regularize src/ -o out/       # rewrite ordinary C++ into S
charybdis cxx runtime -o dir/               # charybdis.hpp and cb.rs
```

What the bijection does **not** cover, plainly:

- **The laws are tested, not proved.** L1 and L2 hold on the corpus and on
  the generated programs that were run; L3's "no undefined behaviour in
  S" rests on the rules of docs/bijection.md §6 being complete, a reviewed
  design argument. Bounds checks rely on standard library hardening
  (libstdc++ `_GLIBCXX_ASSERTIONS`), a property of the library build.
- **Most C++ is outside S, and most of it stays outside after rewriting.**
  11 of the 16 ordinary programs still hit a finding (pointers left
  where an array decays at a call, `sizeof`, out-pointers, `new`/`delete`
  shapes the passes refuse). No real C++ project has been tried.
- **Not in S at all:** floating point, raw pointers, inheritance and
  virtual functions, exceptions, global variables, returned references
  (lifetimes), generic lambdas (Rust closures cannot be generic), user
  traits beyond the fixed `cb::Integer`/`Copy` bounds, multiple files,
  `do`/`while`. Roadmap and reasons: docs/bijection.md §8.
- **ψ accepts only the image of φ** (plus a few listed lenient spellings),
  not arbitrary safe Rust.

## Limits

- **No real project reaches Rust as a whole, and little of one does in
  parts.** bzip2 and zlib survive linking and rewriting unchanged in
  behaviour, but about 1,900 findings each remain, roughly half of them
  things Scylla cannot express at all; 25 of their 267 functions can be
  translated on their own, none with more than one callee. Lua 5.4.7 does
  not get through the front end yet (computed `goto`, `offsetof`, `va_arg`,
  statement expressions). See [docs/product.md](docs/product.md).
- **Scylla's language is small.** No null pointers, strings, `goto`,
  unions, bit-fields, pointer casts or comparisons, calls through function
  pointers, or libc beyond `malloc`, `calloc`, `free`, `memcpy` and `memset`
  in a few fixed shapes. charybdis rewrites what can be rewritten and
  refuses the rest.
- **Scylla is experimental and has had no commit since 2026-04-07.**
- The C track reads C only (the C++ track above is separate); LP64 only
  (x86_64 Linux), and `nix` is required.
- The Rust stages need Scylla, which nix builds from source (OCaml 5.0,
  LLVM 15); CI runs the C stages only.

## Quickstart

```sh
git clone https://github.com/jvishnefske/charybdis && cd charybdis
nix develop                                   # rustc, cargo, clang
cargo build --release
export PATH=$PWD/target/release:$PATH

charybdis check-regular corpus/programs/counter
charybdis regularize corpus/programs/counter -o out
```

`check-regular` prints `file:line:col: [RULE] message` per finding and
exits 1 if there are any:

```
/path/to/counter/counter.c:15:3: [R-GLOBAL-MUT] global `history` is modified; Scylla emits globals as constants
/path/to/counter/main.c:19:10: [R-STRING] string literal
not regular: 11 finding(s)
```

`regularize` writes `out/counter.c` (regular C), a small runtime
(`charybdis_rt.h`, `.c`, `rust/src/charybdis_rt.rs`), a Rust crate skeleton
and `scylla.sh`. It writes nothing and exits 1 while findings remain,
unless `--partial` is given. `emit` prints the linked program unrewritten.

A project is a directory, a `compile_commands.json` or one `.c` file. For
a Makefile project:

```sh
make -n > make.log
charybdis compdb make.log > compile_commands.json
charybdis check-regular .
```

When one build makes several programs, each with its own `main`, leave the
others out: `charybdis check-regular . --exclude luac.c`.

On a real project ask what can be translated, then take it function by
function:

```sh
charybdis report .                            # per function: in the subset, after rewriting, or blocked by which rules
charybdis regularize . --entry mainSimpleSort -o out   # that function and all it calls, as a library crate
```

To go on to Rust and to run the end-to-end checks, use the shell that has
Scylla:

```sh
nix develop .#e2e                             # first use builds Scylla from source
(cd out && sh scylla.sh)                      # Scylla fills out/rust/src
(cd out/rust && cargo run)

./scripts/ledger.sh                           # every corpus, every stage
./scripts/validate-subset.sh                  # the checker against real Scylla
```

Set `CHARYBDIS_CLANG` to use a clang that is not called `clang`.

## Documents

- [docs/product.md](docs/product.md): who this is for, the evidence, the
  roadmap.
- [docs/bijection.md](docs/bijection.md): the C++ track, regular C++ and
  its safe Rust image: constructs, canonical forms, semantics, the laws.
- [docs/cxx-passes.md](docs/cxx-passes.md): the C++ rewriting passes, each
  with its example, the law it keeps and what it refuses.
- [docs/scylla-subset.md](docs/scylla-subset.md): every rule, its place in
  Scylla's source, and the Scylla defects found.
- [design.md](design.md): decisions and the requirement-to-test table.
- [docs/transpiler5.md](docs/transpiler5.md): what was taken from the
  sibling project and what was not.

## Development

`./scripts/gates.sh` inside `nix develop` runs the merge gates: format,
clippy and shellcheck with warnings as errors, clang-format and clang-tidy
(warnings as errors) on the C++ rewriter, tests, and line coverage against
the floor in `scripts/coverage.sh`. CI runs the same and
`nix flake check`. How to add a rewrite pass and prove it is in
[docs/product.md](docs/product.md#dx).

## License

AGPL-3.0-or-later, matching the sibling project
[transpiler5](https://github.com/jvishnefske/transpiler5). See
[LICENSE](LICENSE). Scylla's unit tests under `corpus/scylla-unit` are
Apache-2.0.
