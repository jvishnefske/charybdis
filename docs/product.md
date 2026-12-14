# Product evaluation

Written 2026-12-12, after taking the repository over. It answers four
questions: is there a product here (PMF), what is it like to use (UX), what
is it like to work on (DX), and what follows. Every number names the
command that produced it; "measured" means run in this repository at the
commit that last changed this file, with Scylla `416af8c` and rustc 1.96.1.

## Verdict

- **The pipeline works and adds measurable value over Scylla alone, on
  small programs.** On c-testsuite (220 single-file programs) Scylla alone
  yields correct Rust for 77 and silently wrong Rust for 1; with charybdis
  in front it is 134 and 0.
- **Real projects survive the front end and every rewrite, and still end
  far outside the subset.** Unmodified bzip2 and zlib are linked, rewritten
  and written back as C that behaves exactly like the original build; CI
  checks it. But 1,867 findings remain on bzip2 and 1,897 on zlib, and the
  largest groups (null pointers, pointer casts, pointer comparisons, libc
  calls, unions) are things Scylla's memory model cannot express, not
  shapes a rewrite can fix. Lua does not get through the front end yet.
- **On real code the rewriting has added almost nothing so far.** Counted
  per function with everything it calls, 25 of the 267 functions of bzip2
  and zlib can be translated today and 22 of those need no rewriting. The
  blockers are few and repeated, though, and two specific rewrites decide
  whether bzip2's compression code is reachable (roadmap 4).
- **Scylla is a narrow niche and an unmaintained research artifact.** Its
  README says so; its last commit is 2026-04-07. It is a sound target for
  array-and-integer kernels (crypto, hashes, codecs, binary parsers) and a
  dead end for general C.
- **For general C the sibling project transpiler5 is the better vehicle**
  and gains little from a C-to-C regularizer in front of it.
- **Recommendation:** keep charybdis, scoped to what the evidence supports:
  find the slice of a C project that can become safe Rust through Scylla,
  regularize exactly that slice, and prove it. Time-box it with one
  external benchmark (below). Drop whole-project translation of arbitrary
  C, C++, and the solver crate from the near-term plan. (The C++ part is
  superseded: see the end of the roadmap.)

## PMF

### Who would use it

People who own computational C (cryptographic primitives, bignums, hashes,
compression kernels, parsers and serializers over byte buffers) and want
Rust that is deterministic, has no `unsafe`, involves no language model,
and has the slice-and-borrow shape the Aeneas tools can verify. That is the
population Scylla's paper addresses ("code that manipulates and processes
data, performs pointer-arithmetic, has structured control-flow", arXiv
2412.15042 §1).

Nobody else. An application with strings, files, linked structures or
callbacks is outside what Scylla can express (see "Scylla's limits").

### What they use today

| Tool | What it gives | Limit |
|---|---|---|
| c2rust | Translates nearly all C. Maintained (v0.22.1, 2026-02). | Output is `unsafe` Rust by design; its safe-lifting tools are prototypes. |
| transpiler5 (EmitRust) | No `unsafe` at all, whole project through `compile_commands.json` or a compiler shim, c-testsuite 220/220 (its README). | Pointers, heap and aliasing: its own third-party sweep translated no unit completely (its `docs/design/track5-third-party.md`). |
| DARPA TRACTOR tools, LLM pipelines | High pass rates on small heap-free programs. | Research systems; not deterministic; `unsafe` content not established here. |
| Scylla alone | Safe Rust for HACL\*-style code. | Its paper (§4.2) reports edits touching 3.5 % (bzip2 compression) to 5.5 % (FrodoKEM) of the source of each case study, plus hand-written annotations, to get there. |
| A hand port | Anything. | Cost, and no proof of equivalence. |

### What charybdis must do that those do not

1. **Do Scylla's hand-editing mechanically.** The edits the Scylla authors
   made by hand (complete initializers, restructure switches, split
   side effects, remove mutable globals) are what the ten rewrite passes do.
2. **Prove each edit.** The differential ledger builds the original and the
   rewritten program and compares stdout and exit code, then does the same
   for Scylla's Rust. No other tool in the table ships the proof with the
   output.
3. **Know Scylla's real input language, defects included.** The checker is
   an executable definition of the subset, validated against the real tool.
   It found fourteen Scylla defects; nine of the samples behind them produce
   Rust that runs and gives a different answer (`docs/scylla-subset.md`).
4. **Say exactly what stops the rest**, per construct, with a location.

### Evidence

Value added on small programs (measured):

| c-testsuite, 220 programs | Correct Rust | Wrong Rust | Command |
|---|---|---|---|
| Scylla alone, unmodified C | 77 | 1 (00105 hangs) | `nix develop .#e2e -c ./scripts/scylla-alone.sh` |
| charybdis, then Scylla | 134 | 0 | `nix develop .#e2e -c ./scripts/ledger.sh` |

76 programs pass both ways, 58 pass only with charybdis, and 1 (00045, a
global read through a pointer) passes only without it: the checker's
R-GLOBAL-MUT rule is stricter than Scylla there. The checker alone predicts
the first row closely: it accepts 78 of the 220 unmodified programs.

Real projects (measured on unmodified upstream sources, compilation
database from `make -n` through `charybdis compdb`; bzip2 and zlib are
flake inputs and `cargo test --test projects` repeats the measurement):

| Project | Units | Findings before | After rewriting | Merged C behaves like the original | Rewritten C behaves like the original |
|---|---|---|---|---|---|
| bzip2 1.0.8 | 8 | 2,103 | 1,867 | yes, 8 scenarios | yes |
| zlib 1.3.2 | 15 | 2,565 | 1,897 | yes, 8 scenarios | yes |
| Lua 5.4.7 (`--exclude luac.c`) | 33 | 8,183 | 5,371 | does not compile | does not compile |

Reading and checking takes 2 s for bzip2 and 3 s for zlib and Lua.

What is left on bzip2 after rewriting, by rule: R-PTRCAST 232,
R-ASSIGN-LVALUE 228, R-GLOBAL-MUT 187, R-STRING 186, R-NULL 186,
R-EXTERN-FN 179, R-PTR-CMP 150, R-GOTO 130, R-EXTERN-GLOBAL 125,
R-VARIADIC 106, and 158 in smaller groups. On zlib: R-UNION 640,
R-NULL 252, R-PTRCAST 172, R-PTR-CMP 157, R-ASSIGN-LVALUE 146, and 530 in
smaller groups. Roughly half (casts, null, pointer comparison, libc
functions and globals, function pointers, unions) are limits of the target,
not of the rewriting.

When this evaluation was first written no real project produced C that
compiled. The corpus of small programs had hidden eight front-end defects,
all found by running these three projects and all fixed since: function
types with `__attribute__((noreturn))`; records defined inside records;
union initializers; feature-test macros lost, so that `off64_t` was
undeclared; `va_list` parameters; a non-`static` `inline` function emitted
without a symbol (found only by building at `-O0`); a global emitted before
a `static` its initializer names; and system headers taken for project
code when the compilation database was named by a bare file name. A build
that makes two programs (Lua) is now reported as such and narrowed with
`--exclude`.

What still stops Lua's merged C from compiling: computed `goto` (161
nodes, a GNU extension Lua can be built without), `offsetof` (21),
`va_arg` (15), statement expressions (4), a struct declared inside a
function (1), and a member reached through a glibc macro (1).

### Scylla's limits

From its source at the pinned commit and its README:

- "THIS IS VERY EXPERIMENTAL"; "A ton of features are missing"; "Scylla
  requires code to be *extremely* regular" (`README.md:3,48,51`).
- No null pointers: `p != NULL` is translated to `true`
  (`lib/ClangToAst.ml:929-933`). Lists, trees and optional pointers cannot
  be expressed.
- Pointers become slices or boxes; there is no alias analysis, and `free`
  is a no-op.
- No strings, variadics, `goto`, bit-fields, untagged unions, pointer casts.
- Many real inputs need hand-written `scylla_*` attributes in the C.
- Its own test suite translates five of bzip2's files (the compression
  side) from a hand-modified fork, and lists its function-pointer unit
  test as broken (`Makefile:87,123`).
- Upstream: created 2025-01, last push 2026-04-07, no release, 2 issues
  ever (`gh api repos/AeneasVerif/scylla`). The pinned commit is still its
  head. The defects charybdis works around will not be fixed for us.

### Riskiest assumption

That there is C which is (a) outside Scylla's subset as written, (b) inside
it after behaviour-preserving rewriting, and (c) owned by someone who wants
Scylla's Rust in particular. The band between (a) and (b) is where
charybdis has a reason to exist. On c-testsuite it is 58 programs of 220.

On real code it is now measured, per function, each with everything it
calls (`charybdis report`, recorded in `corpus/ledger/projects.txt` and
`slices.txt`):

| Project | Functions | In the subset as written | Added by rewriting | Blocked | Of the translatable, Scylla accepts and rustc builds |
|---|---|---|---|---|---|
| bzip2 1.0.8 | 108 | 13 | 1 | 94 | 14 of 14 |
| zlib 1.3.2 | 159 | 9 | 2 | 148 | 11 of 11 |
| Lua 5.4.7 (`--exclude luac.c`) | 1,087 | 10 | 16 | 1,061 | not run |

The band is 3 functions of 267 on the two projects under test, and 16 of
1,087 on Lua (measured once by hand, 13 s). Everything translatable is a
leaf or a pair of functions. Every function the report lists is accepted
by Scylla and built by rustc; when this was first measured three were
not, which is how the defects of roadmap 3 were found. The assumption does
not hold on these projects as the passes stand.

It is not the end of the argument, because the blockers are few and
repeated. The slices of bzip2's compression entry points have, after
rewriting: `BZ2_hbMakeCodeLengths` 8 findings, all from one
`fprintf(stderr, ...)` and the `exit` after it; `BZ2_blockSort` 42, of
which 38 are such diagnostics; `BZ2_compressBlock` 147, of which 71 are
diagnostics and 70 are assignments of the form `s->field[i] = v`
(R-ASSIGN-LVALUE). Two rewrites, diagnostics and `exit` to the runtime and
that assignment shape, decide whether the benchmark below is reachable.

### If Scylla is the wrong target

The alternative shape considered was to make the regularizer and the
whole-program front end serve transpiler5 as well. The evidence is against
it: transpiler5 already reads compilation databases, links units and
mangles statics itself, and already handles `goto`, fall-through,
side effects in expressions and mutable globals. Its measured blockers are
pointers, heap and aliasing, which a C-to-C rewrite does not move.

What would transfer is smaller: the two-way ledger with a result that can
never record a miscompile, and the catalogue of Scylla defects, which is
worth reporting upstream whatever happens here.

## UX

The path from "a C project with a Makefile" to "Rust that passes the same
tests", as it is today:

```sh
nix develop github:jvishnefske/charybdis#e2e       # or a checkout; see DX
make -n > make.log
charybdis compdb make.log > compile_commands.json
charybdis check-regular .                          # what is outside the subset
charybdis regularize . -o out                      # writes nothing if findings remain
(cd out && sh scylla.sh)                           # Scylla fills out/rust/src
(cd out/rust && cargo run)                         # compare with the C program
```

Measured on `corpus/programs/counter` (two units, mutable globals, a
`static` local, `printf`): eleven findings before, none after, Scylla
writes a 96-line module with no `unsafe`, and the Rust prints the same
three lines as the C.

Diagnostics are one line per finding and stable enough to grep:

```
/path/to/counter/counter.c:15:3: [R-GLOBAL-MUT] global `history` is modified; Scylla emits globals as constants
/path/to/counter/main.c:19:10: [R-STRING] string literal
not regular: 11 finding(s)
```

`regularize` also reports what it did to the program
(`globals moved into cb_state: ...`, `unreachable symbols removed: ...`).
Exit codes: 0 regular, 1 findings remain, 2 usage or front-end error.

What is wrong with it:

- **The last step is the user's.** "Passes the same tests" is checked by
  the ledger for corpus programs, not for the user's project; there is no
  `charybdis verify` that builds both and compares.
- **`check-regular` on a real project is a wall**: 2,103 lines for bzip2.
  `charybdis report` is the summary: per function, in the subset, in it
  after rewriting, or blocked and by which rules, and the list of what
  can be translated today.
- **Whole programs are all or nothing**, so the unit of work is a
  function: `regularize --entry <function>` writes that function and what
  it calls as a library crate. What is missing is the other half: the
  rest of the program calling the Rust.
- **A rule id is not an explanation.** `[R-CALL-OPERAND]` needs the subset
  document open next to it; there is no `charybdis explain <rule>`.
- **Scylla itself is hard to get**: see DX.

## DX

Measured on this machine (20 threads):

| Step | Time |
|---|---|
| Clean build and all 110 tests (`cargo test --workspace`) | 47 s |
| Coverage gate (`./scripts/coverage.sh`) | 33 s |
| `nix flake check` | 88 s |
| CI, five jobs, wall clock | about 2.5 min |
| End-to-end ledger with Scylla (`./scripts/ledger.sh`, 233 programs) | 17 to 31 s |
| Checker against real Scylla (`./scripts/validate-subset.sh`) | 24 s |

Adding a rewrite pass:

1. Add a reject sample for the construct to `corpus/subset/samples.txt` and
   the rule to `docs/scylla-subset.md` with its Scylla source pointer;
   `validate-subset.sh` records what real Scylla does with it.
2. Write the pass in `crates/charybdis-passes`, with unit tests, and put it
   in order in `pipeline::regularize`.
3. Add or extend a program under `corpus/programs` that exercises it.
4. `./scripts/ledger.sh --update` in the e2e shell. The ledger refuses to
   record a behaviour difference, and fails in CI if a program gets less
   far or further than recorded.

What is good: the proof obligation is mechanical and fast, and a pass
cannot be merged on a claim.

What is not:

- **nix is required**, and the e2e shell needs the Scylla closure (OCaml
  5.0, clangml, LLVM 15, KaRaMeL), which no binary cache holds. A
  contributor without it cannot update the Rust column, and CI never runs
  the Scylla stages; it only checks the recorded column for consistency.
- `hoist` and `switches`, the two most intricate passes, have 86 % and 72 %
  line coverage and no unit tests; they are held up by the ledger programs
  and, since the real-project tests, by bzip2 and zlib.
- Until the real-project tests the corpus was small programs only, and
  nothing in CI could have caught any of the eight front-end defects
  above. Two projects are not many: every new one has found something.
- **A differential test only proves what it runs.** Every corpus program
  is run once, from its entry point. That hid a miscompile in the state
  pass: the globals of a library function became a local that was reset on
  each call, and the output was reported as regular. It is fixed (the state
  may only live in `main`), with a test that calls the function three
  times, but the lesson stands for every pass: libraries need drivers that
  call them more than once.
- **Passing tests were not enough three times.** Independent review of the
  feature-macro handling, of the heap rules and of the slices each found
  ways to get silently different behaviour that no test covered; every
  counterexample is a test or a sample now. Soundness-critical changes
  here need a second reader, and an adversarial one.
- The `ledger` command is not exercised as a command by any test (the
  tests call the library underneath it).

## Decision on `charybdis-solve`

Discarded. The crate left staged by an earlier session was 249 lines: an
`Optimizer` trait with a mixed-integer LP method (`good_lp` over `microlp`)
and a derivative-free minimizer (`argmin` Nelder-Mead), with five tests.

- **Nothing called it and nothing in this evaluation would.** There was no
  partitioner, no SMT backend and no cost model; the trait was an interface
  designed before any problem to pose to it.
- **The product's bottleneck is elsewhere.** When the decision was taken
  no real project got through the front end; two do now, and neither is
  near the subset. The first partitioning the product needs (roadmap 2) is a
  reachability closure over the call graph with the checker's verdict on
  each node, which needs no solver (and has since been built that way:
  `charybdis_passes::slice`).
- **Cost without function:** 43 new packages in `Cargo.lock`, against 31
  today.
- The interface would not have survived contact with a use: bounds stored
  as integer thousandths to keep `Eq`, and `None` for both "infeasible" and
  "backend failed".

The idea is kept here for when it has a customer:

- **SMT (z3, as an external process)**: prove a pointer non-null at a null
  test, so the test can be removed without changing behaviour (R-NULL: 186
  findings on bzip2, 252 on zlib, 617 on Lua, and today no pass can touch
  one); prove two pointer parameters disjoint, which is what Scylla assumes
  and the borrow checker demands; validate a rewrite pass per function
  instead of per test input.
- **Partitioning for solver run time**: queries are posed per function with
  callee summaries, and a strongly connected component of the call graph is
  the unit. This is the place for the "parts with reasonable runtime" of
  the original brief.
- **LP/MIP**: choosing which functions stay C when the translatable slice
  can be cut in more than one way, minimizing calls across the boundary.
  It is a minimum cut until a second cost appears.

Revisit when roadmap 2 shows a rule that only a proof can remove standing
between a real slice and Scylla.

## Roadmap

In priority order. Each item ends in a number the ledger or a script
records.

1. **Front end on real projects.** Done for bzip2 and zlib: the merged and
   the rewritten C of both build and behave like the original, as a test
   (`tests/projects.rs`, `corpus/ledger/projects.txt`). Open: Lua (the six
   constructs listed under Evidence), and more projects, since each one so
   far has found defects the small corpus hid.
2. **`charybdis report` and slices.** Done: `report` judges every function
   with everything it calls, `--entry <function>` writes that slice, and
   the tests record both for bzip2 and zlib, with what real Scylla and
   rustc make of each translatable function. This is the partitioner in
   its first form: reachability over the call graph, no solver.
3. **The functions Scylla translates itself.** Done. Found by validating
   the slices: three that the report listed were refused by Scylla, and
   all three called `malloc` or `free`. No output that called them could
   work: Scylla stops at `<stdlib.h>` itself, so the functions are now
   declared by their own prototypes; the conversions to and from `void *`
   that the calls imply were reported as pointer casts although Scylla
   matches exactly those shapes, which are now rules of their own (R-ALLOC,
   R-MEMFN); `memset` with a value other than 0 on elements wider than a
   byte is a Scylla miscompile (it sets elements, C sets bytes; R-MEMSET);
   and `exit` is refused (Scylla refuses it when it is declared by
   prototype, and its source turns it into a panic). Each shape has a
   sample run through real Scylla, and `corpus/programs/heap.c`, which uses
   all five functions, reaches equivalent Rust. A review of the first
   version found it too lenient in five ways, three of which real Scylla
   then confirmed as miscompiles (a floating count, the fortified
   builtins, a `memset` right after a declaration); the rules now accept
   only the shapes that were measured.
4. **The benchmark: bzip2's compression side from unmodified 1.0.8.**
   Scylla's authors got those five files through by hand-editing a fork.
   Target: `BZ2_hbMakeCodeLengths`, `BZ2_blockSort` and
   `BZ2_compressBlock` in `corpus/ledger/slices.txt` with `ok`, no edits.
   What stands in the way is measured (see "Riskiest assumption"): a pass
   that lowers `fprintf(stderr, ...)` and `exit` to the runtime as `printf`
   already is, and one for `s->field[i] = v`. If those two do not move the three
   functions, stop and record why; that is the time box.
5. **The other half of a slice.** The rest of the program has to call the
   Rust. Needs a design decision on which side calls which, and on who
   owns the state of a library function (today such a function is
   blocked: its globals cannot become a local).
6. **Passes by measured frequency** on the real projects after 4
   (structured `goto`, strings as data, R-FIELD-ARRAY).
7. **`charybdis verify`**: build the user's original and the Rust, run a
   command the user supplies on both, compare.
8. **Solver-backed proofs**, as described above, once a slice needs them.

Not on the roadmap: whole-program translation of applications, and
optimization backends without a posed problem.

**C++: superseded (2026-12-14).** This evaluation first dropped C++
("Scylla reads C only, and transpiler5 covers that ground", and in the
recommendation above). The owner then chose this repository for a C++
track that does not go through Scylla at all: a subset of C++ that is a
bijection onto a subset of safe Rust, and a LibTooling rewriter into it.
It is specified in [bijection.md](bijection.md), its passes are in
[cxx-passes.md](cxx-passes.md), and its numbers are in the README. The C
track above is unchanged.
