# The Scylla input subset

This is the C that charybdis emits and that `charybdis check-regular`
accepts. It was derived from Scylla's source, not its README, and checked
against the real tool.

- Scylla: `AeneasVerif/scylla` at `416af8c6e3d237db3b93d446957537daf3841fde`,
  with the KaRaMeL revision of its `flake.lock` (`7fa3e2f`), LLVM 15, OCaml 5.0.
- Source pointers are `file:line` in that commit. `C2A` is
  `lib/ClangToAst.ml`.
- The checker is `crates/charybdis-passes/src/check.rs`.
- Samples: `corpus/subset/samples.txt`, one or more per rule.
  `scripts/validate-subset.sh` runs Scylla and rustc on each and records the
  result in `corpus/subset/scylla-outcomes.txt`. Last run: all 24 accept
  samples (15 hand-written, 9 of Scylla's own unit tests) translate to Rust
  that returns 0; of the 64 reject samples Scylla refuses 44, rustc refuses
  the Rust of 11, and 9 are translated to Rust that behaves differently from
  the C.

## How Scylla is invoked

`scylla [--output DIR] [--ccopts a,b,c] [--bundle ...] [--auto-box]
[--errors_as_warnings] [--ignore_lib_errors] FILES` (`bin/main.ml:45-60`).

- FILES are `.c` and `.h` files (`bin/main.ml:71-75`). Declarations located
  in a file named on the command line are translated; functions located in
  any other file become external declarations (`lib/Driver.ml:107-118`), and
  the Rust refers to them as `crate::<file stem>::<name>`.
- One Rust module is written per file stem (`lib/Driver.ml:16`,
  `split_into_files`).
- Across files the "best" declaration per name wins: a definition beats a
  prototype, a complete struct beats a forward declaration
  (`lib/Driver.ml:20-33`). Scylla assumes names are globally consistent, so
  charybdis resolves `static` clashes before emitting.
- clang options go through `--ccopts`, comma separated.
- Without `--errors_as_warnings` the first unsupported declaration is fatal
  (exit 2). charybdis always runs it that way.

charybdis emits one `.c` file for the whole program plus, when I/O is used,
the header `charybdis_rt.h` that is deliberately *not* passed to Scylla, so
its functions become `crate::charybdis_rt::*`.

## Rules

"Reject" means Scylla refuses the construct. "Soundness" means Scylla
accepts it and produces Rust that does not compile or behaves differently;
these are Scylla defects that charybdis must regularize around or refuse.

### Types

| Rule | Regular form | Source | Kind |
|---|---|---|---|
| R-TYPE | Builtin types are `void` (return type or pointee), `_Bool`, `char`, `unsigned char`, `short`, `int`, `long`, `long long` and their unsigned forms, `float`, `double`. `signed char`, `long double`, `__int128` and everything else fail. Typedef names must be project typedefs or `size_t`, `intN_t`, `uintN_t`. | C2A:282-417 `translate_builtin_typ`, C2A:255-278 `translate_typ_name` | reject |
| R-TAG-TYPEDEF | A struct or enum is usable only if some typedef names it (`typedef struct s {...} t;` or `typedef struct s t; struct s {...};`). `struct s` alone is not translated. | C2A:451-457 (lookup in `elaborated_map`), C2A:2423-2440 (the map is filled by typedefs only) | reject |
| R-UNION | No unions (only as the payload of a `scylla_adt` tagged union, which charybdis does not emit). | C2A:2230-2236 | reject |
| R-BITFIELD | No bit-fields. | C2A:2212 `assert (bitwidth = None)` | reject |
| R-ANON-FIELD | Struct members are named fields; no anonymous struct or union members. (A record defined inside a record with a named field is declared ahead of it by the front end and falls under R-TAG-TYPEDEF.) | C2A:2218 | reject |
| R-TYPEDEF | A typedef aliases a struct, an enum, a pointer, a builtin or another typedef; array and function typedefs are dropped. | C2A:2532-2543 | reject |
| R-VARIADIC | No variadic functions or calls to them. | C2A:442, C2A:2165 `assert (not params.variadic)` | reject |
| R-ARRAY-UNSIZED | Arrays have a constant size. | C2A:433, C2A:458 | reject |
| R-ENUM-VALUE | Enum constants are non-negative literals. | C2A:2526-2528 | reject |
| R-ENUM-ARITH | An enum constant or enum-typed value only meets its own enum: `==`/`!=`, initialization, assignment, argument, return, `switch` with constant labels. Any use as a number is refused. | C2A:222-243 (`EEnum` typed as the enum), C2A:696-749 `adjust` | reject |

### Expressions

| Rule | Regular form | Source | Kind |
|---|---|---|---|
| R-STRING | No string literals. | C2A:980 | reject |
| R-CHARLIT | No character literals. | C2A:981 | reject |
| R-UNARY-PLUS | No unary `+`. | C2A:1066-1068 | reject |
| R-PROMO | The operand of unary `-` and `~` must already have its promoted type: write `~(int)x` for a `uint8_t x`. Scylla applies the operator at the narrow type (`~x` gives 254, C gives -2). | C2A:1046-1058, and the TODO at C2A:787-791 | **soundness** |
| R-INCDEC-VALUE | `++`/`--` are statements, `for` increments, or direct operands of a binary operator or index. | C2A:992-1045 (`must_return_value`), C2A:1128-1129, C2A:1251 | reject (rustc) |
| R-INCDEC-TYPE | `++` on integers and pointers, `--` on integers only. | C2A:1010, C2A:1028 | reject |
| R-ASSIGN-VALUE | `=` is a statement, a chain `a = b = c;`, or a direct operand of a binary operator; `op=` is a statement only. | C2A:1069-1100, C2A:1101-1126 | reject (rustc) |
| R-LVALUE-EFFECT | The lvalue of `op=`, `++`, `--` has no side effects. Scylla duplicates it: `a[i++] += 1` increments `i` twice. | FIXME at C2A:1102-1109 | **soundness** |
| R-COND-BOOL | The condition of `?:` is a comparison, a logical expression or a `_Bool`; it is not converted like the condition of `if`. | C2A:1255 (no `adjust ... TBool`) | reject |
| R-PTR-ARITH | Pointer arithmetic is `pointer + integer` and `pointer += integer`, pointer on the left. | C2A:888-922 | reject |
| R-PTR-CMP | No pointer comparisons. `==` would compare slice contents in Rust; ordering fails. | C2A:923-933 | reject / soundness |
| R-NULL | No null pointers. Null tests are erased (`p != NULL` becomes `true`, an `if (p == NULL)` branch disappears). | C2A:929-933, C2A:1857-1866 | **soundness** |
| R-PTRCAST | No casts between different pointer types or between pointers and integers. | `lib/Simplify.ml:38-67` (rewritten to `scylla_glue` externals) | reject |
| R-VOID-CAST | No `(void)e`. | C2A:1244-1248 | reject |
| R-CAST | No other conversions clang may insert. | C2A:1244-1248 | reject |
| R-ASSIGN-LVALUE | The target of an assignment, `op=`, `++`, `--` is `x`, `*p`, `a[i]`, `x.f`, `p->f` or `a[i].f` for variables `x`, `p`, `a`. Other shapes (`**pp`, `o.in.y`, `a[i][j]`) stop KaRaMeL's mutability inference with "TODO: unknown assignment"; `x.f[i]` and `p->f[i]` have a case that marks only the field mutable, and rustc then refuses the write (E0594). | `karamel/lib/OptimizeMiniRust.ml:440-562` (the `Assign` cases of `infer_expr`) | reject / reject (rustc) |
| R-FIELD-ARRAY | An array field is only read by index; it does not decay to a pointer (`int *b = r.arr` is emitted as `let b: &mut [i32] = r.arr`). | measured: sample `field_array_decay` | reject (rustc) |
| R-CALL-OPERAND | A call whose callee takes a pointer to non-`const` data is a statement, a whole initializer or assigned value, or an operand of a comparison. As an operand of anything else (`f(p) + 1`) the argument stays an immutable borrow. | measured: samples `call_positions`, `call_in_arithmetic` | reject (rustc) |
| R-SIZEOF | `sizeof` of integer types only (`bytes_of_width` fails on anything else, `double` included), except inside the recognized `n * sizeof(T)` argument of `memcpy`, `memset`, `malloc`. | C2A:1390-1396, C2A:1174-1191 | reject |
| R-ZEROINIT | Initializer lists spell out every field and every array element. | C2A:1462-1464, C2A:1495-1496 | reject |
| R-COMPOUND-LIT | No array compound literals. | C2A:985-987 | reject |
| R-FNPTR | A function name is a callee or the initializer of a function pointer, nothing else. | C2A:1609-1615 | reject |
| R-FNPTR-CALL | No calls through function pointers (Scylla's own `function_pointers` unit test is listed as broken). | `Makefile` `BROKEN_UNIT_TESTS` | reject |
| R-EXTERN-FN | Every called function is defined in the project, declared in `charybdis_rt.h`, or one of `malloc`, `calloc`, `free`, `memcpy`, `memset`, which Scylla translates itself in the shapes of the next three rules. charybdis declares those five by their own prototypes: Scylla reads every declaration of an included header and stops at `<stdlib.h>` ("unsupported elaborated type"; measured). Scylla goes by the name alone, so the project may not define a function called `malloc`, `calloc`, `free`, `memcpy`, `memset`, `exit`, `__builtin___memcpy_chk` or `__builtin___memset_chk`. `exit` is not allowed: Scylla turns it into a panic (C2A:1226-1232). The fortified builtins are not allowed: Scylla drops their fourth argument, side effects included (sample `fortified_memcpy`). | C2A:519-548 `is_known_name`, C2A:1160-1232, `lib/Driver.ml:107-118`; samples `exit_call`, `own_exit`, `fortified_memcpy` | reject / **soundness** |
| R-ALLOC | `malloc` and `calloc` only initialize a pointer declaration, as `T *x = malloc(sizeof(T))`, `T *x = malloc(n * sizeof(T))` (either order) or `T *x = calloc(n, sizeof(T))`, optionally with one cast to `T *`, for an integer type `T` (Scylla needs a default element) spelled the same in both places and an integer `n`. The declaration declares that one variable, its type is written as a pointer (not through a typedef), and it is not the last statement of its block: that is where Scylla looks. | C2A:551-558, C2A:1592-1607 (`calloc`), C2A:1685-1757 `translate_vardecl_malloc`, C2A:1771-1789; samples `heap_allocation`, `malloc_assigned`, `malloc_in_bytes`, `malloc_of_structs`, `malloc_through_typedef`, `malloc_last_in_block` | reject |
| R-MEMFN | `memcpy(d, s, n * sizeof(T));` and `memset(d, 0, n * sizeof(T));` as statements (Scylla gives the call no value), with `T` the integer element type of the buffers, spelled the same, and an integer `n`. A floating `n` is truncated before the multiplication by Scylla and after it by C. The implicit conversion of the buffers to `void *` is part of the call, an explicit cast is not; `free(p);` takes any buffer. | C2A:1160-1225; samples `heap_copy_and_clear`, `memcpy_in_bytes`, `memcpy_value_used`, `memset_structs`, `memset_float_count` | reject / **soundness** |
| R-MEMSET | `memset` only with the literal value 0, and not as the statement directly after a declaration. Scylla sets each *element* to the value where C sets each *byte* (`memset(a, 1, 3 * sizeof(uint32_t))` leaves 1 in each element, C leaves 16843009), and it reads `T a[...] = {...}; memset(a, ...)` as one array initialization, dropping the declared initializer with its side effects. | C2A:1196-1219 (`EBufFill`), C2A:1630-1683 `translate_vardecl_with_memset`, C2A:1781-1785; samples `memset_nonzero`, `memset_after_declaration` | **soundness** |
| R-EXTERN-GLOBAL | Every global is defined in the project. | C2A:2314-2330 | reject |
| R-UNSUPPORTED | Anything else: statement expressions, `_Generic`, `offsetof`, `va_arg`, wide strings, ... | C2A:1397-1399 | reject |

### Statements

| Rule | Regular form | Source | Kind |
|---|---|---|---|
| R-GOTO | No `goto`, no labels. | C2A:2025-2027 | reject |
| R-SWITCH-SHAPE | A switch body is a block that starts with a label; labels are direct children of that block. | C2A:2108-2150 | reject |
| R-CASE-CONST | Case labels are non-negative integer literals or enum constants. | C2A:2058-2068 | reject |
| R-SWITCH-FALLTHROUGH | Every case group ends in `break`, `return`, `continue` or `exit(...)` on every path and contains no other `break`. charybdis applies this at every nesting level. Scylla skips the first statement of a nested block, so `case 1: { if (c) { break; } ...; break; }` inside a loop is accepted and the inner `break` leaves the loop. | `lib/FrontendHelpers.ml:10-41` (the `ELet` case checks only the continuation), C2A:2086-2098 | reject / **soundness** |
| R-SWITCH-DEFAULT | A switch has a `default`, or its scrutinee is an enum and every constant has a case. Scylla emits `_ => panic!("Incomplete pattern matching")`; C falls out of the switch. | C2A:1991-2000 | **soundness** |
| R-STATIC-LOCAL | No `static` locals (they would become ordinary locals). | C2A:1559-1628 `translate_vardecl` ignores storage | reject / soundness |
| R-UNINIT-AGG | A struct local, or a local array of structs, has an initializer (Rust needs `Default`, which only the `scylla_default` attribute derives). | C2A:1553-1566, `lib/CleanupRust.ml:19-27` | reject (rustc) |
| R-FOR-CONTINUE | No `continue` in the body of a `for` loop that has an increment. Scylla emits `while cond { body; inc }`, so `continue` skips the increment and the Rust loops forever. | C2A `translate_stmt`, `ForStmt` case; measured: sample `continue_skips_increment`, c-testsuite 00105 | **soundness** |
| R-MAIN-RETURN | `main` ends in a `return`. C gives a `main` that falls off its end the value 0; Scylla types it as returning unit and aborts ("input Ast is ill-typed"). | `bin/main.ml:142`; measured: c-testsuite 00206 | reject |

### Globals

| Rule | Regular form | Source | Kind |
|---|---|---|---|
| R-GLOBAL-MUT | Globals are never written: no assignment, `++`, address-of, and a global array only decays to a pointer to `const`. Scylla emits a written global as `static mut`, which rustc refuses outside `unsafe` (E0133). | FIXME at C2A:237, C2A:2314-2339 | **soundness** (rustc) |
| R-GLOBAL-INIT | A global has an initializer, or is `static` and an integer or array of integers (zero-initialized). Other uninitialized globals are silently dropped. | C2A:2315-2330 | reject |

### Whole program (reported by the linker, `crates/charybdis-frontend/src/link.rs`)

| Rule | Meaning |
|---|---|
| R-DUPDEF | Two different external definitions of one function or global. |
| R-ODR | One struct, enum or typedef name with different definitions in different translation units. |
| R-DECL-MISMATCH | An external function or variable the program uses has one type for some translation units and another for others, or for the merged file: the units set different feature-test macros (`strerror_r` returns `int`, or `char *` under `_GNU_SOURCE`). |

## What the checker cannot see

Scylla's Rust has to pass the borrow checker. Two live pointers into the
same array (`const uint8_t *q = a; ... use(a) ... q[0]`) translate to Rust
that rustc refuses (E0502). No syntactic rule captures this; it is why the
differential ledger has a separate "Rust builds and matches" stage after
"Scylla accepts". Process exit codes above 255 wrap, so samples compare
against 0 explicitly.

The ledger (`corpus/ledger/`) records every program the checker accepts
and Rust refuses. On c-testsuite there are two:

- `00141`: scalar locals read before every path has assigned them. C
  leaves the value indeterminate; rustc requires definite assignment
  (E0381). The checker has no flow analysis for this yet.
- `00181`: the program passes its global arrays as arguments
  (`Hanoi(4, A, B, C)`). After the state pass
  (`crates/charybdis-passes/src/state.rs`) each array reaches the callee
  twice, once as the threaded state and once as the original argument
  (`Hanoi(&A, &B, &C, 4, &mut A, &mut B, &mut C)`), and rustc refuses the
  aliasing (E0502).

## Scylla defects found while deriving the subset

Each is reproduced by a reject sample whose recorded Scylla outcome is
`wrong:<exit code>` or `rustc-reject`, and each is covered by a rule above.

| Sample | Rule | Recorded outcome |
|---|---|---|
| `bitnot_narrow` | R-PROMO | `wrong:1`: `~x` on `uint8_t` is 254, not -2 |
| `mutable_global` | R-GLOBAL-MUT | `rustc-reject`: `static mut` used without `unsafe` |
| `no_default` | R-SWITCH-DEFAULT | `wrong:101`: the `match` panics |
| `null_test` | R-NULL | `scylla-reject` for a literal null argument; the erasure of null tests is in the source at C2A:929-933 and C2A:1857-1866 |
| `nested_break` | R-SWITCH-FALLTHROUGH | `wrong:255`: a `break` in a nested block of a case leaves the enclosing loop |
| `effectful_lvalue` | R-LVALUE-EFFECT | `wrong:1`: the lvalue of `+=` is evaluated twice |
| `continue_skips_increment` | R-FOR-CONTINUE | `wrong:hang`: `continue` in a `for` loop skips the increment |
| `field_array_local`, `field_array_pointer` | R-ASSIGN-LVALUE | `rustc-reject`: the struct is not made mutable for `x.f[i] = v` |
| `call_in_arithmetic` | R-CALL-OPERAND | `rustc-reject`: `f(p) + 1` passes `p` as `&` where `f` takes `&mut` |
| `memset_nonzero` | R-MEMSET | `wrong:1`: `memset` with a non-zero value on `uint32_t` elements sets elements, not bytes |
| `fortified_memcpy` | R-EXTERN-FN | `wrong:255`: the fourth argument of `__builtin___memcpy_chk` is dropped with its `k++` |
| `memset_float_count` | R-MEMFN | `wrong:1`: `memset(a, 0, 2.5 * sizeof(uint32_t))` clears 2 elements, C clears 10 bytes |
| `memset_after_declaration` | R-MEMSET | `wrong:254`: the initializer before the `memset` is not evaluated |
| `own_exit` | R-EXTERN-FN | `rustc-reject`: a project function named `exit` is translated as the C library's |
| `main_without_return` | R-MAIN-RETURN | `rustc-reject` here (the sample needs a second `main`); alone, Scylla aborts with "input Ast is ill-typed" (c-testsuite 00206) |
