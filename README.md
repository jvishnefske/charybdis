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
- **C only**, LP64 only (x86_64 Linux), and `nix` is required.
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
- [docs/scylla-subset.md](docs/scylla-subset.md): every rule, its place in
  Scylla's source, and the Scylla defects found.
- [design.md](design.md): decisions and the requirement-to-test table.
- [docs/transpiler5.md](docs/transpiler5.md): what was taken from the
  sibling project and what was not.

## Development

`./scripts/gates.sh` inside `nix develop` runs the merge gates: format,
clippy and shellcheck with warnings as errors, tests, and line coverage
against the floor in `scripts/coverage.sh`. CI runs the same and
`nix flake check`. How to add a rewrite pass and prove it is in
[docs/product.md](docs/product.md#dx).

## License

AGPL-3.0-or-later, matching the sibling project
[transpiler5](https://github.com/jvishnefske/transpiler5). See
[LICENSE](LICENSE). Scylla's unit tests under `corpus/scylla-unit` are
Apache-2.0.
