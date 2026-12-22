# Fuzzing

libFuzzer targets (via [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)) for every
parser that reads clang output, build output or the ledger.

| Target | Entry point | Oracles |
| --- | --- | --- |
| `ir_types` | `charybdis_ir::types::parse_type`, `ast::BinOp::parse` | no panic; a modelled type prints to text that parses back to it (IR-1 on arbitrary text); an operator prints back to its spelling |
| `import_tu` | `charybdis_frontend::import::import_tu`, then `link::link`, `print::program`, `check`, `regularize` | no panic along the whole front end |
| `project_commands` | `project::split_command`, `project::from_make_dry_run`, `feature_macros` | no panic; words rejoined with shell quoting split the same; dry-run units are `.c` files; each feature macro is listed once |
| `ledger` | `charybdis::ledger::parse` | parse -> `render` -> parse is the identity |
| `cxx_rust_spikes` | experiments/cxx-rust: `rd_parser::parse_cxx_rd`, `rust_codec::parse_rust`, `clang_spike::import_clang_json`, then the pivot-IR round trip | no panic (selector byte picks the input language) |

`fuzz/` is its own Cargo workspace on nightly (`fuzz/rust-toolchain.toml`); the main
workspace, its lock file, the flake's toolchain and the coverage floor are not affected.

## Run locally

```bash
rustup toolchain install nightly --profile minimal
cargo install cargo-fuzz --locked
cd fuzz
cargo fuzz run ir_types -- -max_total_time=60 -dict=ir_types.dict
for t in $(cargo fuzz list); do
  args=(-max_total_time=60); [ -f "$t.dict" ] && args+=(-dict="$t.dict")
  cargo fuzz run "$t" -- "${args[@]}"
done
```

A crash is written to `fuzz/artifacts/<target>/`; reproduce it with
`cargo fuzz run <target> artifacts/<target>/<file>` (from `fuzz/`), fix the library code,
and add the input as a unit test next to the code it broke.

## Corpus and dictionaries

`corpus/<target>/seed-*` are checked-in seeds: type spellings from the unit tests, compact
clang JSON ASTs of four `corpus/scylla-unit` programs (`clang -w -fsyntax-only -Xclang
-ast-dump=json`, prefixed with a selector byte), `make -n` and `clang -E -dD` samples, and
the checked-in ledgers, and for `cxx_rust_spikes` slice programs as C++ and as printed Rust
and one clang JSON AST (file renamed `t.cpp`). Everything else the fuzzer adds is ignored by git.
`<target>.dict` files hold tokens for the text formats.

## CI

`.github/workflows/fuzz.yml` runs every target for 60 s on pull requests and pushes to
`main`, for 10 minutes daily (with corpus minimization), and on demand
(`workflow_dispatch`, seconds per target as input). The corpus is kept in the Actions cache
so scheduled runs build on each other; crashes are uploaded as the `fuzz-artifacts-<target>`
artifact.
