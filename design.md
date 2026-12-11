# charybdis design

charybdis reads a whole C project, links it into one program, rewrites it
into the regular C subset that [Scylla](https://github.com/AeneasVerif/scylla)
translates to safe Rust, and proves by differential testing that behaviour
is unchanged at every stage.

```
C project ──clang JSON AST──▶ per-TU IR ──link──▶ whole-program IR
   ──rewrite passes (+ whole-program facts, solver-backed)──▶ regular C
   ──Scylla + KaRaMeL──▶ Rust crate
```

Two rules hold everywhere:

1. **Never emit wrong or silently altered code.** A construct that cannot
   be regularized is reported with `file:line:col` and a rule id. Nodes the
   IR does not model print as a call to an undeclared function, so an output
   that still contains one cannot compile.
2. **A claim is a test.** Every requirement below names the test that
   checks it. Requirements without a passing test are listed under "Not yet
   built" and are not claimed anywhere.

## Crates

| Crate | Role |
|---|---|
| `charybdis-ir` | Type model, syntax tree, C printer, diagnostics |
| `charybdis-frontend` | clang invocation, JSON AST import, project discovery, linker |
| `charybdis-passes` | Subset checker, rewrite passes, whole-program analyses |
| `charybdis-solve` | SMT and optimization backends, program-graph partitioner |
| `charybdis` | Command line and the differential ledger harness |

## Decisions

### D-1 The front end reads clang's JSON AST, not the libclang C API

Each translation unit is parsed by
`clang -fsyntax-only -Xclang -ast-dump=json` and the JSON is imported.
The libclang C API (through `clang-sys` or the `clang` crate) was the
obvious alternative and was rejected because it hides what the rewrite
passes need:

- implicit conversions are `UnexposedExpr` with no cast kind, but making
  promotions explicit is the fix for a Scylla miscompile (R-PROMO);
- a `for` statement lists only its non-empty slots, so `for (;c;)` and
  `for (i;;)` are indistinguishable without re-lexing;
- initializer lists are visited in syntactic form, so designators and
  omitted fields must be re-elaborated by hand; the JSON has the semantic
  form with every field in order;
- implicit template instantiations are not visited at all, which rules out
  the C++ subset.

The JSON dump is clang's own complete view, needs no link against LLVM
(the dev shell has no system C toolchain to link with), and works with any
clang from 15 on. Costs: the dump of a unit that includes `<stdio.h>` is
about 5 MB, and types arrive as printed strings, which `charybdis-ir`
parses back (`types::parse_type`, property-tested as IR-1). Positions are
delta-encoded by clang (file and line are omitted when unchanged) and are
resolved in one pre-pass (FE-2).

### D-2 One merged output file

The program is emitted as one `.c` file. Scylla maps declarations to Rust
modules by file stem and assumes names are globally consistent, so linking
first and emitting one unit removes a class of cross-file failures; `static`
clashes are resolved by renaming.

### D-3 Data model

LP64 (x86_64 Linux): `int` 32 bits, `long` and pointers 64 bits. Scylla
bakes the same assumption in at its build time (`lib/DataModel.ml`).

### D-4 Licence

AGPL-3.0-or-later, the licence of the sibling project transpiler5.
Scylla's unit tests under `corpus/scylla-unit` keep their Apache-2.0
licence.

## Requirements

### IR (`charybdis-ir`)

| Id | Requirement | Test |
|---|---|---|
| IR-1 | Printing a type and parsing it back is the identity, for nested pointers, arrays and function types. | `types::tests::print_parse_roundtrip` (property) |
| IR-2 | Types outside the model become `Unknown`, never a guess. | `types::tests::unmodelled_types_are_unknown_not_guessed` |
| IR-3 | Expressions are parenthesized by precedence and associativity; unary operators are never glued together. | `print::tests::parenthesizes_by_precedence_and_associativity`, `never_glues_unary_operators` |
| IR-4 | Implicit conversions are not printed, explicit ones are. | `print::tests::implicit_casts_vanish_and_explicit_casts_print` |
| IR-5 | Unsupported nodes print as code that cannot compile. | `print::tests::unsupported_nodes_cannot_compile_silently` |
| IR-6 | Literals keep their type suffix and escapes. | `print::tests::literals_carry_their_type_suffix_and_escapes` |

### Front end (`charybdis-frontend`)

| Id | Requirement | Test |
|---|---|---|
| FE-1 | A project is a `compile_commands.json`, a directory, a file list, or the output of `make -n`; only flags that affect parsing are kept. | `project::tests::*` |
| FE-2 | Source positions survive clang's delta encoding. | `import::tests::locations_carry_over_omitted_file_and_line` |
| FE-3 | `static` functions and globals that clash across units are renamed together with their references. | `link::tests::clashing_statics_are_renamed_with_their_references` |
| FE-4 | A definition several units see at one header position is one entity; two different external definitions are reported (R-DUPDEF). | `link::tests::header_definitions_seen_by_two_units_are_one_entity`, `duplicate_external_definitions_are_reported` |
| FE-5 | Type declarations are kept once; conflicting ones are reported (R-ODR). | `link::tests::types_are_deduplicated_and_conflicts_reported` |
| FE-6 | Tentative, `extern` and initialized declarations of a global merge into its definition; referenced external declarations are kept, unreferenced ones dropped. | `link::tests::tentative_and_extern_globals_merge_into_the_definition`, `referenced_declarations_are_kept_and_unreferenced_dropped` |

### Subset checker (`charybdis-passes::check`)

| Id | Requirement | Test |
|---|---|---|
| CHK-1 | Every accept sample and each of Scylla's own unit tests is regular. | `tests/subset.rs::accept_samples_are_regular`, `scylla_unit_tests_pass_through_the_checker` |
| CHK-2 | Every rule of docs/scylla-subset.md has a reject sample that reports that rule at a location in the sample. | `tests/subset.rs::reject_samples_report_their_rule_with_a_location` |
| CHK-3 | The checker agrees with real Scylla: every accept sample is translated to Rust that returns 0, and the samples behind the soundness rules are still miscompiled by the pinned Scylla. | `scripts/validate-subset.sh` (needs Scylla), recorded in `corpus/subset/scylla-outcomes.txt` and enforced by `tests/subset.rs::recorded_scylla_outcomes_match_the_samples` |

Later sections of this file are added by the pull requests that build them:
rewrite passes (RW), differential ledger (LED), whole-program analyses (WP),
solver backends (SOL), partitioner (PART), C++ subset (CXX).
