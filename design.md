# charybdis design

charybdis reads a whole C project, links it into one program, rewrites it
into the regular C subset that [Scylla](https://github.com/AeneasVerif/scylla)
translates to safe Rust, and proves by differential testing that behaviour
is unchanged at every stage.

```
C project ──clang JSON AST──▶ per-TU IR ──link──▶ whole-program IR
   ──rewrite passes (+ whole-program facts)──▶ regular C
   ──Scylla + KaRaMeL──▶ Rust crate
```

Two rules hold everywhere:

1. **Never emit wrong or silently altered code.** A construct that cannot
   be regularized is reported with `file:line:col` and a rule id. Nodes the
   IR does not model print as a call to an undeclared function, so an output
   that still contains one cannot compile.
2. **A claim is a test.** Every requirement below names the test that
   checks it. What has no passing test is not in this file.

## Crates

| Crate | Role |
|---|---|
| `charybdis-ir` | Type model, syntax tree, C printer, diagnostics |
| `charybdis-frontend` | clang invocation, JSON AST import, project discovery, linker |
| `charybdis-passes` | Subset checker, rewrite passes, whole-program analyses |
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
| FE-1 | A project is a `compile_commands.json`, a directory or a single C file; `compdb` turns the output of `make -n` into a `compile_commands.json`; only flags that affect parsing are kept. | `project::tests::*` |
| FE-2 | Source positions survive clang's delta encoding. | `import::tests::locations_carry_over_omitted_file_and_line` |
| FE-3 | `static` functions and globals that clash across units are renamed together with their references. | `link::tests::clashing_statics_are_renamed_with_their_references` |
| FE-4 | A definition several units see at one header position is one entity; two different external definitions are reported (R-DUPDEF). | `link::tests::header_definitions_seen_by_two_units_are_one_entity`, `duplicate_external_definitions_are_reported` |
| FE-5 | Type declarations are kept once; conflicting ones are reported (R-ODR). | `link::tests::types_are_deduplicated_and_conflicts_reported` |
| FE-6 | Tentative, `extern` and initialized declarations of a global merge into its definition; referenced external declarations are kept, unreferenced ones dropped. | `link::tests::tentative_and_extern_globals_merge_into_the_definition`, `referenced_declarations_are_kept_and_unreferenced_dropped` |
| FE-7 | A record or enum defined inside a record is declared ahead of it (C gives it file scope anyway); a union initializer keeps the member it names; a `va_list` parameter keeps a type that can be declared. An anonymous struct or union member is not modelled and its field cannot compile. | `import::tests::records_defined_inside_a_record_are_declared_before_it`, `union_initializers_name_their_member_and_va_list_keeps_a_declarable_type`, `an_anonymous_member_is_never_a_field_that_declares_nothing`; ledger `unions`; project `zlib` (PRJ-1) |
| FE-8 | The feature-test macros (`_GNU_SOURCE`, `_FILE_OFFSET_BITS`, ...) that a unit has defined, on the command line or in project files, when it includes its first system header are defined at the top of the output; later ones, those of system headers and `_FORTIFY_SOURCE` are not. When units disagree, the merged program is parsed again and every external function and variable it uses must have the type the units saw; so must the first declaration of an external function in each unit. A difference is reported (R-DECL-MISMATCH), never emitted. | `charybdis_frontend::tests::feature_macros_are_those_in_effect_at_the_first_system_include`, `a_feature_macro_set_after_the_first_include_is_not_carried`, `typedefs_are_expanded_at_every_depth_for_comparison`; `link::tests::an_external_function_declared_two_ways_is_reported_when_used`; `tests/projects.rs::a_feature_macro_defined_too_late_is_not_moved_to_the_top`, `units_that_see_a_libc_function_differently_are_reported`; projects `bzip2` and `zlib` are built without their `-D` flags |
| FE-9 | A global is emitted after the globals its initializer names. | `link::tests::a_global_comes_after_the_globals_its_initializer_names`, `linking_puts_a_table_after_the_static_it_names` |
| FE-10 | `inline` is printed only on `static` functions (elsewhere it would make a C99 inline definition without a symbol); the `noreturn` attribute of a function type is dropped, any other attribute leaves the type unmodelled. | `print::tests::inline_is_kept_only_where_it_cannot_remove_the_symbol`, `types::tests::noreturn_is_dropped_and_other_attributes_stay_unmodelled`; project `bzip2` (PRJ-1) |
| FE-11 | System headers are never project code, whatever way the project is named; when one build makes several programs the duplicate `main` finding says so, and `--exclude <file>` leaves a unit out. | `project::tests::a_bare_file_name_is_held_by_the_current_directory`, `a_database_named_by_a_bare_file_name_has_a_real_root`, `tests/projects.rs::a_build_with_two_programs_is_reported_and_can_be_narrowed`, `system_headers_are_never_project_code` |

### Subset checker (`charybdis-passes::check`)

| Id | Requirement | Test |
|---|---|---|
| CHK-1 | Every accept sample and each of Scylla's own unit tests is regular. | `tests/subset.rs::accept_samples_are_regular`, `scylla_unit_tests_pass_through_the_checker` |
| CHK-2 | Every reject sample reports its rule at a location in the sample. Five checker rules have no sample yet: R-ARRAY-UNSIZED, R-CAST, R-COMPOUND-LIT, R-EXTERN-GLOBAL, R-FNPTR. | `tests/subset.rs::reject_samples_report_their_rule_with_a_location` |
| CHK-3 | The checker agrees with real Scylla: every accept sample is translated to Rust that returns 0, and the samples behind the soundness rules are still miscompiled by the pinned Scylla. | `scripts/validate-subset.sh` (needs Scylla), recorded in `corpus/subset/scylla-outcomes.txt` and enforced by `tests/subset.rs::recorded_scylla_outcomes_match_the_samples` |
| CHK-4 | Calls to `malloc`, `calloc`, `free`, `memcpy` and `memset` are regular in exactly the shapes that were measured to translate correctly with real Scylla, and in no other (R-ALLOC, R-MEMFN, R-MEMSET); `exit`, the fortified builtins and a project function with one of these names are not regular. | accept samples `heap_allocation`, `heap_copy_and_clear`; reject samples `malloc_assigned`, `malloc_in_bytes`, `malloc_of_structs`, `malloc_through_typedef`, `malloc_last_in_block`, `memcpy_in_bytes`, `memcpy_value_used`, `memset_structs`, `memset_float_count`, `memset_nonzero`, `memset_after_declaration`, `exit_call`, `own_exit`, `fortified_memcpy`, all recorded by `scripts/validate-subset.sh`; ledger `heap` (all five functions, equivalent as Rust) |

### Rewrite passes (`charybdis-passes`)

Each pass removes named rules of docs/scylla-subset.md and leaves alone
whatever it cannot rewrite without changing behaviour; the checker then
reports what is left. "Ledger" in the test column means the differential
ledger test over the named corpus program (LED-1), which compiles and runs
the original and the rewritten program and compares stdout and exit code.

| Id | Pass and rules removed | Test |
|---|---|---|
| RW-1 | `canon`: every struct gets a typedef (R-TAG-TYPEDEF); enums used as numbers or with negative values become integers and constants (R-ENUM-ARITH, R-ENUM-VALUE). | `canon::tests::*` (4); ledger `shapes` |
| RW-2 | `simple::literals`: character literals become numbers, unary `+` disappears (R-CHARLIT, R-UNARY-PLUS). | `simple::tests::char_literals_become_numbers_and_unary_plus_disappears` |
| RW-3 | `simple::promotions`: the integer promotion of the operand of `~` and `-` is spelled out (R-PROMO). | `simple::tests::narrow_operand_of_bitnot_gets_its_promotion_spelled_out`; ledger `checksum` |
| RW-4 | `simple::initializers`: partial initializers are completed, string initializers of char arrays become bytes (R-ZEROINIT, R-STRING). A pointer zero is not invented. | `simple::tests::partial_initializers_are_completed_with_typed_zeros`, `pointer_zero_is_left_for_the_checker`, `string_initializer_of_a_char_array_becomes_bytes` |
| RW-5 | `simple::void_casts`: `(void)e` keeps the effects of `e` (R-VOID-CAST). | `simple::tests::void_casts_keep_effects_and_drop_pure_expressions` |
| RW-6 | `switches`: fall-through and early `break` are rebuilt as terminated case groups, a missing `default` is added, negative labels become an `if` chain (R-SWITCH-FALLTHROUGH, R-SWITCH-DEFAULT, R-CASE-CONST). | ledger `shapes` |
| RW-7 | `hoist`: `++`/`--`/assignments used as values, lvalues with effects, and calls with pointer-to-mutable arguments inside larger expressions are split into statements in clang's evaluation order; short-circuit operators and `?:` with effects become `if` (R-INCDEC-VALUE, R-ASSIGN-VALUE, R-LVALUE-EFFECT, R-CALL-OPERAND). | ledger `effects` |
| RW-8 | `state`: `static` locals become globals; globals that are written move into one struct, arrays into separate pointer parameters, threaded from the single root of their users (R-STATIC-LOCAL, R-GLOBAL-MUT, R-GLOBAL-INIT). The root must be the program's entry (`main`, or `_main` in a program without a `main`): any other function can be called again and its globals must outlive the call. Left alone otherwise, with several roots, or when a user is taken as a function pointer. | `state::tests::*` (7), among them `a_function_that_can_be_called_again_keeps_its_globals`; `tests/projects.rs::a_library_function_called_again_remembers_its_globals`; ledger `counter` |
| RW-9 | `io`: `printf`/`puts`/`putchar` with a literal format become calls into a five-function runtime that exists in C and in Rust (R-STRING, R-VARIADIC, R-EXTERN-FN). Unsupported conversions are refused, never guessed. | `io::tests::*` (4); every ledger program that prints |
| RW-10 | `loops`: a `for` loop with `continue` becomes a `while` loop with the increment before each `continue`; `main` gets its implicit `return 0` (R-FOR-CONTINUE, R-MAIN-RETURN). | `loops::tests::*` (4) |

### Whole-program transformations

| Id | Requirement | Test |
|---|---|---|
| WP-1 | With a `main`, everything `main` cannot reach is removed and the rest becomes `static`; without one, external functions are entry points. System headers whose functions are no longer called are dropped. When the functions Scylla translates itself (`malloc`, `calloc`, `free`, `memcpy`, `memset`) are all the program still takes from the C library, they are declared by their own prototypes and no libc header is included: Scylla stops at `<stdlib.h>`. The headers of the standard type names still mentioned (`size_t`, `uint8_t`, ...) are kept or added. A program in which `main` is named by another function is not closed. | `pipeline::tests::closed_program_keeps_only_what_main_reaches_and_internalizes_it`, `library_keeps_every_external_function`, `includes_stay_while_a_library_function_is_still_called`, `functions_scylla_translates_itself_are_declared_not_included`, `standard_type_names_keep_their_headers`, `a_program_that_names_its_own_main_is_not_closed`; ledger `heap` |
| WP-2 | Mutable global state is found over the whole program and threaded along the call graph (same pass as RW-8). | `state::tests::written_globals_move_into_state_threaded_from_the_root` |

### Differential ledger (`charybdis::ledger`)

| Id | Requirement | Test |
|---|---|---|
| LED-1 | For every corpus program the regularized C, built with clang, produces the same stdout and exit code as the original. A difference is a `MISCOMPILE`, fails always and cannot be recorded. | `tests/ledger.rs` (three corpora), `ledger::tests::miscompiles_always_fail_even_when_recorded` |
| LED-2 | A program counts as regular only if the checker accepts the program in memory and the emitted file parsed again. | `tests/ledger.rs` |
| LED-3 | With Scylla (`nix develop .#e2e`), every regular program is translated, built with rustc and run, and the result compared with the original's. | `tests/ledger.rs` with `CHARYBDIS_E2E=1`; `scripts/ledger.sh` |
| LED-4 | The ledger is a two-way ratchet: a program that gets less far fails, and so does one that gets further without the ledger being updated. Without Scylla the recorded Rust column is carried over only for programs whose C columns did not change. | `ledger::tests::ratchet_flags_regressions_progress_and_missing_rows`, `without_scylla_the_rust_column_is_kept_or_marked_unknown`, `ledger_text_round_trips` |
| LED-5 | The Scylla-alone baseline (unmodified programs through Scylla and rustc) is recorded for every c-testsuite program. | `scripts/scylla-alone.sh` (needs Scylla), recorded in `corpus/ledger/c-testsuite-scylla-alone.txt`; `tests/ledger.rs::scylla_alone_baseline_covers_the_corpus` |

### Real projects (`tests/projects.rs`)

Unmodified upstream sources, pinned as flake inputs: bzip2 1.0.8 (8 units,
its own `main`) and zlib 1.3.2 (15 units, driven by its `test/example.c`
and `test/minigzip.c`). The units come from `make -n` output through
`charybdis compdb`.

| Id | Requirement | Test |
|---|---|---|
| PRJ-1 | The linked program, written as one C file by `emit`, builds with clang and has the stdout and exit code of the original build on every scenario (compression at three levels, round trip, truncated and foreign input, and for zlib its own API self-test). | `tests/projects.rs::bzip2`, `zlib` |
| PRJ-2 | The same holds after every rewrite pass (`regularize --partial`). A difference is a `MISCOMPILE`, fails always and cannot be recorded. | `tests/projects.rs::bzip2`, `zlib` |
| PRJ-3 | The number of findings before and after rewriting is recorded per project as a two-way ratchet. | `corpus/ledger/projects.txt`, checked by the same tests |
| PRJ-4 | Each scenario states what the original build must do (succeed, fail, or print given bytes), so three builds that fail alike do not pass. | `Expect` in `tests/projects.rs` |
| PRJ-5 | The number of functions, and of those in the subset as written and after rewriting, is recorded per project; every function the report calls translatable is recorded with what real Scylla and rustc make of its slice (`ok`, `scylla-reject`, `rustc-reject`). Without Scylla the recorded stage is carried over; a change in the set fails. | `corpus/ledger/projects.txt`, `corpus/ledger/slices.txt`, checked by `tests/projects.rs::bzip2`, `zlib` |

### Slices and the report (`charybdis-passes::slice`, `charybdis::report`)

| Id | Requirement | Test |
|---|---|---|
| RPT-1 | The slice of a function is the function, the functions and globals it reaches through bodies and initializers, and the types those mention (through fields, typedefs and enumeration constants); a typedef that names a kept struct stays. The root becomes external. A slice does not forget the program it was cut from: a global that anything else that can run writes is `extern` in the slice, without its initializer; `_main` cut from a program with a `main` keeps the declaration of `main` and is then no entry point; a slice whose root calls `main` is a library, not a closed program. | `slice::tests::*` (5); `state::tests::underscore_main_is_an_entry_only_without_a_main`; `pipeline::tests::a_program_that_names_its_own_main_is_not_closed`; `tests/projects.rs::a_slice_does_not_forget_the_rest_of_the_program` |
| RPT-2 | `report` gives each defined function a verdict on its slice: in the subset as written, in it after the rewrite passes, or blocked with the rules that remain. `--entry <function>` cuts `check-regular`, `emit` and `regularize` down to the same slice, so a function reported as translatable is one `regularize --entry` writes without findings. | `report::tests::*` (2); `tests/projects.rs::report_and_entry_agree_on_what_can_be_translated` |
| RPT-3 | A program without an entry point (a library, a slice) is written as a library crate; its module is never named like a crate root, the runtime, or `std`. | `out::tests::a_program_without_an_entry_point_becomes_a_library_crate`, `module_names_are_rust_identifiers` |

The Rust stage runs locally in the e2e shell, not in CI: the Scylla closure
(OCaml 5.0, clangml, LLVM 15, KaRaMeL) is built from source by Scylla's own
flake and is not in a binary cache. CI runs LED-1, LED-2 and LED-4 and
checks the recorded Rust column for consistency.

## The C++ track (`charybdis-cxx`)

A second, independent track: a subset of C++ ("regular C++", S) that maps
one to one onto a subset R of safe Rust, and a rewriter that moves
ordinary C++ into S. The definition is [docs/bijection.md](docs/bijection.md),
the rewriting passes are [docs/cxx-passes.md](docs/cxx-passes.md). It
shares nothing with the C track but the clang JSON approach of D-1 and the
ledger discipline.

```
C++ ──cxx-regularize (LibTooling, passes to a fixpoint)──▶ regular C++
regular C++ ──cxx_import──▶ core tree ──rust_print──▶ safe Rust
safe Rust ──rust_parse──▶ core tree ──cxx_print──▶ regular C++
```

### D-5 One core tree, explicit about what either language leaves implicit

Both translations go through one syntax tree (`core.rs`). A Rust `&x` that
C++ writes `x`, a C++ copy that Rust writes `.clone()`, a `std::move(x)`
that Rust writes `x`, a Rust `*p` that C++ writes `p` are nodes of their
own, so the printers need no types and each round-trip law reduces to
"import inverts print" on each side. What is derived (mutability, derives,
positions) is not stored: positions compare equal, so `==` on trees is
equality of programs.

### D-6 The C++ side reads clang's JSON AST with the runtime precompiled

A unit that includes the standard headers dumps to about 330 MB of JSON.
Precompiling the runtime header (`charybdis.hpp`, which includes every
standard header S uses) and parsing with `-include-pch` leaves only the
program's declarations in the dump (about 70 KB, 0.2 s). Integer types are
read from the spelled type, never clang's canonical one: `std::size_t` and
`std::uint64_t` are the same C++ type and different Rust types.

### D-7 C++ semantics through helpers, Rust's through its own operators

Every operation whose meaning differs (signed overflow, promotions of
narrow types, division, shifts) is a `cb::` function in C++ that computes
Rust's result or aborts where Rust panics; Rust is built with
`overflow-checks = true` and `panic = "abort"`. Bounds and empty-optional
checks come from standard library hardening, turned on by the header.
Both sides flush after every print, so output before an abort agrees.

### D-8 The rewriter is a LibTooling program, one visitor per pass

`tools/cxx-regularize` (C++, built by nix against llvmPackages_21) runs
one pass per invocation (RecursiveASTVisitor + Rewriter); the Rust driver
(`rewrite.rs`) composes the passes to a fixpoint over a file or a
compilation database. The JSON AST cannot be rewritten in place; source
rewriting needs clang's own source ranges.

### Requirements

| Id | Requirement | Test |
|---|---|---|
| CXX-1 | Importing what the C++ printer wrote gives back the tree, for a fixture of every S0 construct; the printed C++ builds and runs as recorded. | `cxx_roundtrip::every_s0_fixture_round_trips_through_cxx`, `cxx_print_run::*` |
| CXX-2 | Parsing what the Rust printer wrote gives back the tree, and the Rust builds with rustc and behaves as recorded, for S0 and S1 fixtures. | `rust_roundtrip::*` |
| CXX-3 | Every rule reports at the right `line:col` (R-CXX, R-CORE, R-RS), and every rule has a test. | `cxx_rules::every_rule_rejects_its_sample_at_the_right_place`, `rust_reject::every_rule_has_a_test` and one test per rule |
| CXX-4 | The lenient spellings of bijection.md §5.3 import as their canonical form. | `cxx_rules::lenient_spellings_canonicalise`, `items_may_come_in_any_order`, `rust_lenient::*` |
| CXX-5 | Every runtime helper computes what Rust's operator computes on every edge case of every integer type, aborting exactly where Rust panics (34,555 cases). | `runtime_matches_rust_operators::*` |
| CXX-6 | L1 on generated programs: for every seed, the program passes the checker, both importers invert their printers, and the Rust has no `unsafe` and no extra `allow` (L4). | `gen_laws::prop_l1` (300 seeds by default; 1,000 measured) |
| CXX-7 | L2 on generated programs: the C++ and the Rust print the same and end the same way. | `gen_laws::prop_l2` (ignored by default, run by `scripts/cxx-ledger.sh`) |
| CXX-8 | The generator makes well-typed programs inside S with every construct, deterministically. | `gen_structure::*` |
| CXX-9 | Corpus ledger: for every program in `corpus/cxx`, the original, the rewritten C++, the Rust and the canonical C++ behave the same; both round trips are exact; reject samples keep their rule. A behaviour difference, an inexact round trip or an `unsafe` token can never be recorded; the ledger is a two-way ratchet. | `cxx_ledger::cxx_corpus_ledger`, `ledger::tests::*`; `corpus/ledger/cxx.txt` |
| CXX-10 | Every rewriting pass gives its golden output, changes nothing on a second run, reports what it refuses, and keeps behaviour on every test program; all passes composed reach a fixpoint and keep behaviour. | `regularize::*`, cases under `tools/cxx-regularize/tests/` |
| CXX-11 | φ regressions the ledger found stay fixed. | `phi_regressions::*` |
| CXX-12 | `charybdis cxx ...` reaches the C++ track. | `tests::cxx_commands_go_to_the_cxx_track` |
