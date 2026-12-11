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
| Rewrite passes, differential ledger | in progress |
| Whole-program analyses, solver-backed partitioner | not yet |
| C++ | not yet |

The subset, with a Scylla source pointer for each rule and the Scylla
defects found on the way, is in [docs/scylla-subset.md](docs/scylla-subset.md).
The design and its requirement-to-test table are in [design.md](design.md).

## Quickstart

Everything comes from the flake; nothing else needs installing.

```sh
nix develop                              # rustc, clang, z3
cargo run -- check-regular path/to/project
cargo run -- emit path/to/file.c         # the linked program as one C file
```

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
```

## Development

`./scripts/gates.sh` inside `nix develop` runs the merge gates: format,
clippy with warnings as errors, tests, and line coverage against the floor
in `scripts/coverage.sh`.

## License

AGPL-3.0-or-later, matching the sibling project
[transpiler5](https://github.com/jvishnefske/transpiler5). See
[LICENSE](LICENSE). Scylla's unit tests under `corpus/scylla-unit` are
Apache-2.0.
