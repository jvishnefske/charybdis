# charybdis

charybdis reads a whole C project and rewrites it as the regular C subset
that [Scylla](https://github.com/AeneasVerif/scylla) translates to safe
Rust. Scylla only accepts "ultra-regular" C of the kind HACL\* generates;
charybdis is the front end that gets ordinary C there, or says exactly
which construct stops it.

```
C project ──▶ charybdis ──▶ regular C ──▶ Scylla + KaRaMeL ──▶ Rust
```

## Status

Early. What exists is tested; what does not exist is not claimed.

| Piece | State |
|---|---|
| Whole-project front end (clang JSON AST, cross-TU linking) | works |
| `check-regular`: the Scylla subset as an executable checker | works, validated against real Scylla |
| Ten rewrite passes (control flow, side effects, global state, output, initializers, promotions) | work, each change proved by the differential ledger |
| Whole-program dead-code elimination, internalization, state threading | works |
| Solver-backed partitioner | not yet |
| C++ | not yet |

The differential ledger (`corpus/ledger/`) records how far each corpus
program gets. Numbers from the last full run (Scylla 416af8c, rustc 1.96.1):

| Corpus | Programs | Behaviour preserved by the rewrite | In the Scylla subset | Scylla accepts | Rust runs identically |
|---|---|---|---|---|---|
| Scylla's own unit tests | 9 | 9 | 9 | 9 | 9 |
| Hand-written (`corpus/programs`) | 4 | 4 | 4 | 4 | 4 |
| c-testsuite `single-exec` | 220 | 195 | 135 | 135 | 133 |

No program is miscompiled by a rewrite. On c-testsuite, 25 programs stop
before the comparison (the front end or printer does not model them yet and
says so), 60 are rewritten correctly but still contain a construct outside
the subset (most often strings, `sizeof`, variadic calls, `goto`, function
pointers, unions), and 2 are accepted by Scylla and refused by rustc.

The subset, with a Scylla source pointer for each rule and the Scylla
defects found on the way, is in [docs/scylla-subset.md](docs/scylla-subset.md).
The design and its requirement-to-test table are in [design.md](design.md).

## Quickstart

Everything comes from the flake; nothing else needs installing.

```sh
nix develop                              # rustc, clang, z3
cargo run -- check-regular path/to/project
cargo run -- emit path/to/file.c         # the linked program as one C file
cargo run -- regularize path/to/project -o out
```

`regularize` writes `out/<name>.c` (regular C), the runtime
(`charybdis_rt.h`, `.c` and `rust/src/charybdis_rt.rs`), a Rust crate
skeleton and `scylla.sh`, the Scylla invocation that fills the crate. It
writes nothing and exits 1 when findings remain, unless `--partial` is
given.

`<project>` is a `compile_commands.json`, a directory, or a single `.c`
file. CMake writes a compilation database with
`-DCMAKE_EXPORT_COMPILE_COMMANDS=ON`, meson always writes one into the
build directory, and for a plain Makefile:

```sh
make -n > make.log && cargo run -- compdb make.log > compile_commands.json
```

`check-regular` prints one line per finding,
`file:line:col: [RULE] message`, and exits 1 when there are any.

Scylla itself is only needed for the end-to-end checks:

```sh
nix develop .#e2e                        # adds the pinned Scylla
./scripts/validate-subset.sh             # checker versus real Scylla
./scripts/ledger.sh                      # all stages, including Scylla and rustc
```

What was taken from the sibling project transpiler5, and what was not, is
in [docs/transpiler5.md](docs/transpiler5.md).

## Development

`./scripts/gates.sh` inside `nix develop` runs the merge gates: format,
clippy with warnings as errors, tests, and line coverage against the floor
in `scripts/coverage.sh`.

## License

AGPL-3.0-or-later, matching the sibling project
[transpiler5](https://github.com/jvishnefske/transpiler5). See
[LICENSE](LICENSE). Scylla's unit tests under `corpus/scylla-unit` are
Apache-2.0.
