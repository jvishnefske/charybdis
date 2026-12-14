# Rewriting C++ into regular C++: the cxx-regularize passes

`tools/cxx-regularize` is a clang LibTooling program that moves ordinary
C++ towards regular C++ (SC++, the subset defined in
[bijection.md](bijection.md)). `crates/charybdis-cxx/src/rewrite.rs` drives
it over a file or a project. This document lists every pass: what it
rewrites, the law it keeps, what it refuses, and the tests that prove it.

## The discipline

The C track's rule holds here too (design.md): never emit silently altered
code, and a claim is a test.

- **One pass per invocation.** Each pass is one `RecursiveASTVisitor` over
  the main file, editing through a `clang::Rewriter`
  (`tools/cxx-regularize/src/passes/<pass>.cpp`). It writes the file in
  place (or into `--out-dir`) and prints, on stdout, one line
  `file:line:col: [RW-CXX-<PASS>] message` for every construct of its
  concern it did not rewrite, then `# changes <n> <file>`.
- **The law.** A pass may change the behaviour of a program only on
  executions that the original program makes undefined. Everything else is
  refused with a finding and left exactly as written. Unspecified
  evaluation order is not undefined: no pass fixes an order C++ leaves
  open.
- **The proof.** For every pass, `tools/cxx-regularize/tests/<pass>/<case>/`
  holds `input.cpp`, `expected.cpp` and, when the pass refuses something,
  `findings.txt`. `crates/charybdis-cxx/tests/regularize.rs` checks, per
  case: the output equals `expected.cpp` byte for byte; the findings are
  exactly `findings.txt`; a second run changes nothing (the fixpoint is
  reachable); and, since every case is a whole program, the **differential
  law**: the original and the rewritten program, built with
  `clang++ -std=c++23` (the rewritten one with `charybdis.hpp` on the include
  path), print the same bytes on stdout and end the same way (exit code, or
  the same signal). `pipeline_reaches_a_fixpoint_and_keeps_behaviour` then
  runs the whole pipeline to its fixpoint on every program of every pass
  and on the pipeline cases (`tests/pipeline/`, also golden) and checks the
  law again; `a_project_is_rewritten_unit_by_unit` runs the driver on a
  compilation database.
- **What the tests establish.** Like the C track's ledger, the differential
  law is checked on the programs that were run, not proved for all
  programs. Each pass's argument below is the proof sketch; the tests are
  the evidence that the implementation follows it.

## Building and finding the tool

`nix build .#cxx-regularize` builds it (`nix/cxx-regularize.nix`) against
the binary-cached `llvmPackages_21` of the flake's nixpkgs, with
`-Wall -Wextra -Werror`. The built tool does not find libstdc++ or clang's
builtin headers by itself, so CMake records the include search list and the
resource directory of the wrapped clang++ that builds it and passes them to
every parse.

The dev shell puts the tool on the `PATH` and sets
`CHARYBDIS_CXX_REGULARIZE` to it; the flake's package sets the same
variable for its tests. `rewrite::tool_path()` honours the variable and
falls back to `cxx-regularize` on the `PATH`. To work on the tool:
`nix develop .#cxx-regularize`, then
`cmake -S tools/cxx-regularize -B build -G Ninja && ninja -C build`, and
point `CHARYBDIS_CXX_REGULARIZE` at `build/cxx-regularize` (inside
`nix develop -c env ...`, since the shell sets the variable itself).
`scripts/cxx-tool-lint.sh` (run in that shell) checks clang-format
(`tools/cxx-regularize/.clang-format`) and clang-tidy with every warning an
error (`tools/cxx-regularize/.clang-tidy`); CI runs it in the "C++
rewriter" job and `nix flake check` builds the tool.

```
cxx-regularize --list-passes
cxx-regularize --pass=<name> [--whole-program] [--out-dir=<dir>] <files> -- <flags>
cxx-regularize --pass=<name> -p <build dir> <files>
```

`--whole-program` says every call of every function is in the translation
unit; the passes that change a function's signature or name need it for
functions with external linkage. The driver passes it for a single input
file and not for a project.

## The driver

`rewrite::regularize(input, out_dir, &Options)` copies a source file, or
every C++ unit of a `compile_commands.json` (given directly or as the
directory holding it), into `out_dir` at its relative path, writes
`charybdis.hpp` next to every copy, and runs the passes of `rewrite::PASSES`
in that order, round after round, until a whole round changes nothing
(at most `Options::max_rounds`, 8 by default). Quoted includes still
resolve against the original directory (`-iquote`). The `Report` holds the
per-pass change counts over all rounds, whether the fixpoint was reached,
and the findings of the last round, which are what is left.

## The passes

| # | Pass | Finding id | Rewrites | Cases | Status |
|---|---|---|---|---|---|
| 1 | `include` | RW-CXX-INCLUDE | printf / puts / putchar / cout -> cb::print; std includes -> charybdis.hpp | 12 | proven |
| 2 | `comma` | RW-CXX-COMMA | comma statements, returns and initialisers -> sequenced statements | 5 | proven |
| 3 | `for` | RW-CXX-FOR | counting loops -> cb::range; other for loops -> while | 6 | proven |
| 4 | `incdec` | RW-CXX-INCDEC | ++, --, op= -> plain assignments; hoisted where provably unobservable | 5 | proven |
| 5 | `default-args` | RW-CXX-DEFAULT-ARGS | default arguments -> explicit arguments at every call | 6 | proven |
| 6 | `overloads` | RW-CXX-OVERLOADS | overloaded free functions -> distinct names | 6 | proven |
| 7 | `auto` | RW-CXX-AUTO | auto -> the deduced type | 6 | proven |
| 8 | `aliases` | RW-CXX-ALIASES | typedef / using aliases -> the aliased type, alias removed | 6 | proven |
| 9 | `uninit` | RW-CXX-UNINIT | uninitialised locals -> value-initialised | 5 | proven |
| 10 | `heap` | RW-CXX-HEAP | new / delete owned by one local -> unique_ptr / vector | 4 | proven |
| 11 | `span` | RW-CXX-SPAN | pointer + length parameters -> std::span | 5 | proven |
| 12 | `arrays` | RW-CXX-ARRAYS | C arrays -> std::array | 5 | proven |
| 13 | `outptr` | RW-CXX-OUTPTR | out pointer parameters -> references | 6 | proven |
| 14 | `null` | RW-CXX-NULL | null-checked const pointer parameters -> std::optional (restricted) | 2 | proven (restricted form) |
| 15 | `casts` | RW-CXX-CASTS | integer conversions -> static_cast; conversions to bool -> comparisons | 5 | proven |
| 16 | `arith` | RW-CXX-ARITH | integer operators -> cb:: helpers, conversions explicit | 7 | proven |
| 17 | `int-types` | RW-CXX-INT-TYPES | platform integer types -> fixed-width names | 4 | proven |
| 18 | `const` | RW-CXX-CONST | unmodified locals and T& parameters -> const | 7 | proven |
| 19 | `templates` | RW-CXX-TEMPLATES | typename T used only with integers -> cb::Integer T | 5 | proven |

Every pass in the table is in `rewrite::PASSES`, in this order, and has a
test function in `tests/regularize.rs`. Nothing from the catalogue was left
out: the null-pointer-to-optional pass is bundled only in the restricted
form its section proves, and its general form is **not bundled** (reasons
there). Two items of the catalogue are reached through other passes: hoisting
calls with side effects out of a call's arguments is never done (their order
is unspecified; `comma` reports them), and `auto` / alias resolution are two
passes.


### include (RW-CXX-INCLUDE) — proven

```cpp
printf("a=%d b=%d\n", a, b);   // -> cb::print("a="); cb::print(a); cb::print(" b="); cb::println(b);
puts(s);                       // -> cb::println(s);
putchar('!');                  // -> cb::print("!");
std::cout << x << std::endl;   // -> cb::println(x);
#include <cstdio>              // -> removed: charybdis.hpp, included first, provides it
```

*Law.* Each piece prints exactly what the original printed. A `%d`
argument whose type is not `int` (char, short, bool, enum, a same-width
unsigned) is passed as `static_cast<std::int32_t>(x)`, likewise for `%u`,
`%ld`, `%lu`, `%zu`; a cout `bool` becomes `static_cast<std::int32_t>(b)`
(cout prints 1/0, `cb::print(bool)` prints true/false); a character is
printed only when it is a literal of a printable byte, as text; literal
pieces stop at the first NUL as printf does. printf evaluates every
argument before printing anything, so at most one argument may have
effects; when something is printed before it, it is hoisted into
`{ const T tN = arg; ... }`, and the other arguments may only read
literals, constants and automatic locals that the effectful argument does
not modify and whose address does not escape. A cout chain splits exactly,
effects included: C++17 sequences `<<` left to right.

`cb::print` flushes after every call where printf buffers. That differs
only when the process ends without flushing stdio, so the whole file keeps
its output calls (one finding) when it can end abnormally or write around
stdout's buffer: abort / `cb::abort` / `_Exit` / `quick_exit` / terminate /
raise / kill, `assert`, `throw`, library calls that throw on valid programs
(`at`, `value`, `std::get` of a variant, `sto*`, sized constructors with a
non-constant size, ...), write / system / fork / exec, setvbuf / setbuf,
`sync_with_stdio`. Without `--whole-program` nothing is rewritten (another
unit could abort). Allocation failure is resource exhaustion, outside the
law.

*Headers.* Once charybdis.hpp is included, `#include <h>` goes for every
header charybdis.hpp includes, plus `<stdio.h>`, `<stdint.h>`,
`<stddef.h>`; `<iostream>` goes when no iostream declaration is still
used. Every other header stays (after charybdis.hpp) and is reported.
`<stdlib.h>` stays on purpose: libstdc++'s wrapper adds global `abs`
overloads.

*Refuses.* Directives with flags, width or precision or other than
`%d %i %u %ld %li %lu %zu %s %c %%`; non-literal formats; argument count
or width mismatches; a used return value; cerr / clog; floats; pointers;
`std::flush`; any cout chain in a file where cout's format state can change
(manipulators other than endl / flush / ends); temporaries with destructors
(they would die earlier); macros.

*Tests.* `tests/include/`: printf_basic, cout_chains, puts_putchar,
effects, abnormal_end, assert_end, refused, headers, cout_state,
runtime_present, runtime_abort, library (not whole program).

### comma (RW-CXX-COMMA) — proven

```cpp
a = 1, b = 2;        // -> a = 1; b = 2;   (braced when not directly in a block)
return f(), x;       // -> f(); return x;
int x = (f(), 5);    // -> f(); int x = 5;
```

*Law.* The built-in comma sequences its left operand completely before its
right, so the same evaluations happen in the same order. An operand that
would read as a declaration (`T(x);`) is parenthesised.

*Refuses.* A return of a class type (an id-expression would be moved where
the comma's operand is copied) or `decltype(auto)`; declarations that are
not a single automatic local initialised with `=`, or whose left operand
names the variable; left operands creating temporaries with destructors;
overloaded or dependent commas; commas elsewhere inside expressions and in
for headers (left to `for`); macros. It also reports calls with two or more
arguments that have side effects (unspecified order) and never reorders
them.

*Tests.* `tests/comma/`: statements, returns, declarations, expressions,
order.

### for (RW-CXX-FOR) — proven

```cpp
for (int i = 0; i < n; ++i) s += i;
// -> for (const std::int32_t i : cb::range(0, n)) s += i;
for (int i = 3; i >= 0; --i) { if (i == 2) continue; f(i); }
// -> { int i = 3; while (i >= 0) { if (i == 2) { --i; continue; } f(i); --i; } }
```

*Range form, law.* T is a cb::Integer type; the step is `++i`, `i++`,
`i += 1` or `i = i + 1`; the body only reads i (no address, reference,
capture, decltype); `i < b` compares in a type holding every value of T;
b cannot change during the loop (a const non-reference variable of exactly
type T, or a non-static local / by-value parameter never written and never
escaping, or a constant that fits T); a has no effects. Then the original
visits a ... b-1 (the increment never overflows since i < b <= max T), or
nothing when a >= b, which is exactly `cb::range`. A b of another type is
refused: with `long n = 1L << 40`, `for (int i = 0; i < n; ++i) { if
(i == 5) break; }` is defined but `cb::range(0, (int)n)` would be empty.

*While form, law.* `{ init; while (cond) { body step; } }` is [stmt.for]'s
own definition, except `continue`: each `continue` of the loop becomes
`{ step; continue; }`. The body gets its own braces when it declares names
at its top level; a comma step becomes separate statements (left operand
sequenced first).

*Refuses.* A condition declaring a variable; a step naming something a body
declaration could shadow at a `continue`; a `continue` while a body
variable with a destructor is live (it would run after the step instead of
before); macros.

*Tests.* `tests/for/`: counting, while-form, bounds, continues, nested,
refused.

### incdec (RW-CXX-INCDEC) — proven

```cpp
i++;                 // -> i = i + 1;
x *= a + b;          // -> x = x * (a + b);
sum += next();       // -> const std::int32_t t1 = next(); sum = sum + t1;
buf[n++] = v;        // -> buf[n] = v; n = n + 1;
return xs[--n];      // -> n = n - 1; return xs[n];
```

*Law, value discarded.* [expr.ass]/6 defines `E1 op= E2` as
`E1 = E1 op E2` with E1 evaluated once, with the same implicit conversions;
`++E` / `E++` (value discarded) are `E += 1`. So E1 must have no effect (a
variable, a member, `*p`, an element of a built-in array or std container
with an effect-free index). When E2 has an effect it is hoisted into a
constant on the line before, which is what C++17 does (E2 is sequenced
before E1); only for a whole statement in a block without destructible
temporaries, with a name no token of the unit uses. Arithmetic and pointer
operands only.

*Law, inside an expression.* The update moves before or after the
statement only when the variable is a non-static local or by-value
parameter whose every use is a read, an increment or an assignment whose
value is only read (no address, no capture), named once in the statement,
not under `&&` `||` `?:` comma or `sizeof`, in an expression statement /
return / declaration directly in a block, in a function without try block.
Nothing in the statement can observe it, and if an operand throws the
variable dies with the function.

*Refuses.* Everything else of its concern, with a finding; class types
(iterators) are left alone silently.

*Tests.* `tests/incdec/`: statements, hoist, subexpr, pointers, refused.

### default-args (RW-CXX-DEFAULT-ARGS) — proven

```cpp
static void show(int v, int base = cfg::kBase);  show(1);
// -> static void show(int v, int base);          show(1, cfg::kBase);
```

*Law.* A default argument is evaluated at each call as if written there
and copy-initialises the parameter; writing the same expression does
exactly that. Only literals, enumerators and namespace-scope constexpr
variables combined by built-in operators are written (fully qualified,
every part declared once, no macros): effect-free, so their position among
the arguments does not matter. The callee's name is not shared, so the
call binds to the same function. The default leaves the declarations only
when no call relies on it, with whole-program knowledge or internal
linkage.

*Refuses.* Defaults calling functions or naming non-constexpr, local,
shadowed or macro names; constructors (the implicit copy / move
constructors compete); operators, lambdas, virtual methods, templates,
shared names, block-scope or header redeclarations; external linkage
without whole-program knowledge (calls written, defaults kept).

*Tests.* `tests/default-args/`: basic, redeclared, refused, partial,
methods, not-whole-program.

### overloads (RW-CXX-OVERLOADS) — proven

```cpp
int max(int, int); long max(long, long); max(3L, 4L);
// -> int max_i32_i32(int, int); long max_i64_i64(long, long); max_i64_i64(3L, 4L);
```

*Names.* The old name, `_`, one code per parameter: i8 ... i64, u8 ... u64,
`usize` (spelled size_t), bool, char, ll / ull, f32 / f64 / f80, record and
enumeration names, template specialisations as name plus argument codes
(`std::string` as `string`); prefixes ref_, cref_, rref_, ptr_, cptr_;
`_void` for no parameters, `_va` for `...`.

*Law.* clang resolved every reference; the pass renames each overload's
declarations and exactly the references bound to it, to names no token of
the unit spells, so lookup finds the same function by the same route
(scope or ADL). A group is refused when an unqualified use of the old name
after it resolves elsewhere.

*Refuses.* A function template of the same name in the scope; using-
declarations of members; dependent calls; references from headers or
macros; functions reading their own name (`__func__`, source_location);
template-argument uses; asm labels; C linkage; parameter types without a
code; colliding names; external linkage without whole-program knowledge.
Methods, operators, constructors and templates are out of scope.

*Tests.* `tests/overloads/`: families, namespaces, adl, refused, clash,
not-whole-program.

### auto (RW-CXX-AUTO) — proven

```cpp
auto n = v.size();            // -> std::size_t n = v.size();
for (const auto &e : v)       // -> for (const std::int32_t &e : v)
auto f() { return 5; }        // -> std::int32_t f() { return 5; }
```

*Law.* Only the `auto` token is replaced, by the type deduction gave it;
the `const`, `&` and `*` around it stay, so the declared type is identical.
`TypeSpeller` (`passes/visible_type.cpp`) checks that the spelling names
that type at that point: every type it names is declared before and
accessible there, a local type is used only in its function, and no
declaration of the main file or `using namespace` gives a leading name
another meaning.

*Refuses.* Text that would change the type (`auto&&` deducing a
reference, a qualified `auto` deducing a pointer, a pointer `auto` with
several declarators); structured bindings; `decltype(auto)`;
`std::initializer_list`; dependent or undeduced autos; `auto` parameters
(they make the function a template); types without a spelling (iterators,
function pointers, `long long`). Lambda closure types stay, silently (they
are in the subset).

*Tests.* `tests/auto/`: basic, structs, lambdas, templates, namespaces,
refused.

### aliases (RW-CXX-ALIASES) — proven

```cpp
using Row = std::vector<unsigned>;  Row r;  // -> std::vector<std::uint32_t> r;  (alias removed)
typedef struct Node { ... } Node;          // -> struct Node { ... };
```

*Law.* An alias is another name for the same type. Every use of an alias
declared in the main file (namespace or block scope) is replaced by a
spelling TypeSpeller checked, and the declaration goes only when no use is
left.

*Refuses (alias kept).* Aliases of arrays, functions, references or
unspellable types; alias templates; member aliases (reachable as `T::x`);
typedefs naming an unnamed struct; multi-name declarations; uses in
macros, outside the main file or through a using-declaration; a qualified
or multi-declarator use of a pointer alias.

*Tests.* `tests/aliases/`: basic, c_style, pointers, scopes, chains,
refused.

### uninit (RW-CXX-UNINIT) — proven

```cpp
int n;      // -> int n = 0;
bool f;     // -> bool f = false;
Node *p;    // -> Node *p = nullptr;
int a[4];   // -> int a[4]{};
Point q;    // -> Point q{};
```

*Law.* In C++23 reading an indeterminate value is undefined
([basic.indet]), so every defined execution writes the variable before
reading it and never sees its initial value. Automatic locals of scalar
type, arrays of them, and classes with a trivial default constructor.

*Refuses.* `unsigned char`, `char8_t` or `std::byte` anywhere in the type
(their indeterminate values may be copied legally); volatile; VLAs;
declarations a jump could skip (initialising them would make the jump
ill-formed: a later case label of a switch starting before the
declaration, or any goto in the function); macros. Classes with
non-trivial default constructors are already initialised and left alone.

*Tests.* `tests/uninit/`: basic, arrays, structs, switches, refused.

### heap (RW-CXX-HEAP) — proven

```cpp
Point *p = new Point(1, 2); ... p->x ... delete p;
// -> std::unique_ptr<Point> p = std::make_unique<Point>(1, 2); ... p->x ...   (delete removed)
int *b = new int[n]; ... b[i] ... delete[] b;
// -> std::vector<int> b(static_cast<std::size_t>(n)); ... b[i] ...
```

*Law.* Allocation is unobservable: no placement new, no class-specific or
replaced operator new / delete, effect-free arguments that are neither
braced lists nor class temporaries. Nobody else reaches the object: apart
from one `delete` in the same block after the declaration, p is used only
as `*p` / `p->m` (`p[i]`). Destruction happens at an equivalent point:
either the type is trivially destructible (freeing later, or on a path that
leaked, is unobservable), or the delete is the block's last statement,
nothing leaves the block in between, no later local has a destructor and
the file has no try block, so the destructor runs exactly where `delete`
ran. Value- versus default-initialisation differs only in indeterminate
values. Arrays also need trivially destructible non-bool elements
(`vector` destroys first to last, `delete[]` last to first) and a try-free
file (a bad size throws a different exception); hardened `operator[]`
aborts exactly where the original was out of bounds.

*Refuses.* `new T{a, b}`, placement new, raw pointer uses, missing or
conditional delete, effectful or temporary arguments, a later local with a
destructor, arrays of objects with destructors.

*Tests.* `tests/heap/`: boxes, buffers, destructors, refused.

### span (RW-CXX-SPAN) — proven

```cpp
int sum(const int *a, int n)   // -> int sum(std::span<const int> a, int n)
sum(t, 4);                     // unchanged (a C array converts)
sum(v.data(), 3);              // -> sum(v, 3)
```

*Law.* Every use of p is `p[i]` or p passed on to a parameter converted in
the same run; every call passes a C array with a constant bound,
`v.data()` of a std::vector or std::array lvalue, or a converted caller
parameter (a greatest fixpoint over the unit). The span covers the whole
object the pointer pointed into, so `p[i]` is the same element wherever the
original was defined, and hardened access aborts exactly where it was out
of bounds. The length parameter stays: the caller may legally pass a
shorter n, and `p[i]` with n <= i < size is defined in the original.

*Refuses.* Pointers from `new[]`, `a + 1`, `&x`, nullptr, pointer
variables, pointer arithmetic, `&p[i]`, and functions whose signature may
not change (external linkage without whole-program knowledge, address
taken, virtual, template, overloaded, extern "C", redeclared in a header).

*Tests.* `tests/span/`: sum, vectors, chain, strings, refused.

### arrays (RW-CXX-ARRAYS) — proven

```cpp
int sq[4] = {0, 1, 4, 9};             // -> std::array<std::int32_t, 4> sq = {0, 1, 4, 9};
Point path[] = {{0, 0}, {1, 2}};      // -> std::array<Point, 2> path = {{{0, 0}, {1, 2}}};
```

*Law.* Every use is a subscript (under `&` only with a constant in-range
index), a range-for, `sizeof` / `alignof`, a dynamic-extent std::span of
the same element type, or `std::size` / `std::ssize`. In libstdc++
std::array's only member is `T[N]`: same size, elements, lifetime and
construction / destruction order. `= {L}` initialises it exactly as
`T a[N] = L` did (brace elision; a list with nested braced lists gets one
extra pair). Fields, in-class initialisers and mem-initialisers likewise.

*Refuses.* Any decay to a pointer; string-literal or designated
initialisers; multi-dimensional, extern, union-member or typedef'd arrays;
external-linkage globals outside a whole program; classes used in a
structured binding; lambda captures; several declarators in one
declaration.

*Tests.* `tests/arrays/`: locals, structs, spans, strings, refused.

### outptr (RW-CXX-OUTPTR) — proven

```cpp
void split(int v, int *hi) { *hi = v / 10; }   split(42, &h);
// -> void split(int v, int &hi) { hi = v / 10; }   split(42, h);
```

*Law.* p is only dereferenced (`*p`, `p->m`), never null-checked,
compared, offset, stored, captured or passed on, and every call passes
`&lvalue`; the reference binds the same object the non-null pointer
designated, so every read and write is identical.

*Refuses.* Null checks or any other pointer use; calls passing a pointer
variable (`f(*q)` could be undefined where `f(q)` was not); default
arguments; functions whose signature may not change.

*Tests.* `tests/outptr/`: divmod, minmax, parse (`T**` -> `T*&`), structs,
static-linkage (not whole program), refused.

### null (RW-CXX-NULL) — proven in a restricted form

```cpp
int f(const int *lim) { return lim == nullptr ? 10 : *lim; }   f(&cap); f(nullptr);
// -> int f(std::optional<std::int32_t> lim) { return lim == std::nullopt ? 10 : *lim; }
//    f(cap); f(std::nullopt);
```

*Law.* T is a const arithmetic or enumeration type; p is only read through
`*p`, compared with nullptr or used as a condition; nothing that could
change the pointee (a call, a construction, new / delete / throw, a write
to anything but a non-reference local) comes before the last use of p or
shares a loop with one, and the body has no goto; every call passes
nullptr or `&x` with x a parameter, a static or an initialised variable,
and no other argument of the call has effects. Then the copy taken at the
call equals every value `*p` read, the null checks agree, and `*p` on an
empty optional aborts where the original dereferenced null.

*Not bundled: the general form.* A copy taken at the call breaks aliasing
when the callee writes through the pointer or the pointee changes during
the call, and it reads the pointee on paths where the callee would not
(an uninitialised object passed by address). Only the restricted form
above is rewritten; every other pointer parameter compared with null is
reported.

*Tests.* `tests/null/`: defaults, refused.

### casts (RW-CXX-CASTS) — proven

```cpp
short wrapped = (short)big;           // -> short wrapped = static_cast<short>(big);
unsigned char c = 300;                // -> unsigned char c = static_cast<std::uint8_t>(300);
long s = total + xs[i];               // -> ... static_cast<std::int64_t>(xs[static_cast<std::size_t>(i)])
while (n) ...                         // -> while (n != nullptr) ... / while (n != 0) ...
bool none = !flags;                   // -> bool none = !(flags != 0);
```

*Law.* Between arithmetic and enumeration types a C-style or functional
cast is a static_cast ([expr.cast]/4: const_cast never applies to such
prvalues, and static_cast is tried before reinterpret_cast). An implicit
integral conversion is exactly `static_cast<T>(e)` with T the converted type
([expr.static.cast]/4), and since C++20 it is defined for every value
(modulo 2^N). A conversion to bool is defined as the comparison with 0 or
the null pointer. Arguments made explicit keep overload resolution: the
chosen function now receives an exact match on that argument, which no
other candidate can beat. A literal whose value the target type holds keeps
its implicit conversion (the one the subset allows, bijection §5.3).

*Not checked helpers.* The brief proposed checked helpers for narrowing
and sign-changing conversions. `cb::narrow` aborts where C++ continues with
the wrapped value, so it would change the behaviour of defined programs;
the pass writes C++20's meaning of the implicit conversion instead. Where
a program wants Rust's `try_from().unwrap()`, that is a choice of the
program, not a rewrite.

*Refuses.* C-style casts involving pointers or references (they may be
reinterpret_cast or const_cast); implicit conversions to a type without a
fixed-width name (`long long`); anything written inside a macro. Dependent
code, unevaluated operands and constant expressions are not touched.

*Tests.* `tests/casts/`: explicit, implicit, bools, calls (overload
resolution kept), refused.

### arith (RW-CXX-ARITH) — proven

```cpp
return (p.r * 299 + p.g * 587) / 1000;
// -> return cb::div(cb::add(cb::mul(static_cast<std::int32_t>(p.r), 299),
//                          cb::mul(static_cast<std::int32_t>(p.g), 587)), 1000);
h = (h ^ byte) * 16777619u;   // unsigned: -> cb::wrapping_mul(cb::bit_xor(h, ...), 16777619u)
std::printf("%d", minus < one);  // int < unsigned -> static_cast<std::uint32_t>(minus) < one
int below = INT_MIN + 10;        // -> cb::add(std::numeric_limits<std::int32_t>::min(), 10)
```

*Law.* For an operator whose operands have type T after C++'s promotions
and usual arithmetic conversions (int, unsigned, long, unsigned long),
every operand not of type T is converted explicitly (a literal T holds is
spelled as a literal of T), so the helper computes in exactly C++'s type;
narrow operands are promoted to int as C++ does, so `uint8 * uint8` is int
arithmetic and `uint16 * uint16` overflows int exactly where C++ is
undefined. Then:

| C++ | helper | why it is the same on defined executions |
|---|---|---|
| signed `+ - *` | `cb::add sub mul` | exact unless the result overflows, which is UB; the helper aborts there |
| unsigned `+ - *`, unary `-` | `cb::wrapping_add sub mul neg` | both wrap modulo 2^N |
| `/ %` | `cb::div rem` | both truncate toward zero; zero divisor and MIN / -1 are UB, the helper aborts |
| `<< >>` | `cb::shl shr` | C++20 defines them as multiplication / floor division by 2^b modulo 2^N; a negative count or one not below the promoted width is UB, the helper aborts |
| signed unary `-` | `cb::neg` | -MIN is UB, the helper aborts |
| `~ & \| ^` | `cb::bit_not and or xor` | identical |
| comparison of mixed types | operator kept, conversions written | the conversion is C++'s |

The operands of an operator and the arguments of a call are both
unsequenced (indeterminately sequenced for calls), so the set of allowed
evaluation orders does not grow. A whole macro expansion that is an
integer constant expression with arithmetic inside (INT_MIN is
`(-INT_MAX - 1)`) becomes its value, a literal of its type.

*Refuses.* Compound assignments and `++`/`--` (left to incdec, reported if
still there), arithmetic on `long long`, arithmetic on macro arguments,
dependent arithmetic in templates: with `T = std::int8_t`, `a + b`
computes in int and narrows on return, which `cb::add<std::int8_t>` would
not. Unevaluated operands (`sizeof`) and constant expressions (case labels,
array bounds, template arguments) are left as written.

*Tests.* `tests/arith/`: hash (unsigned wrap), narrow (promotions), division
(truncation, C++20 shifts of negative values), edges (every type's limits),
mixed (usual arithmetic conversions, size_t), macros, refused.

### int-types (RW-CXX-INT-TYPES) — proven

```cpp
unsigned checksum(const unsigned char *data, unsigned long n)
// -> std::uint32_t checksum(const std::uint8_t *data, std::uint64_t n)
char d = c - '0';   // a char used only as a number -> std::int8_t d = c - '0';
```

*Law.* On LP64 with glibc each fixed-width name is a typedef of exactly the
type it replaces (int32_t is int, int64_t is long, uint8_t is unsigned
char, ...), so the program after the pass is the same program to the
compiler. `int main` stays. A plain `char` local becomes std::int8_t only
when every use is a read immediately converted to another integer type,
the target of an assignment or the operand of `++`/`--`: char and signed
char have the same values and promotions on x86-64, and such a variable
never shows which of the two it is (a char passed to `operator<<` or bound
to a reference would).

*Refuses.* `long long` (std::int64_t is `long`, a different type: overloads
and templates could tell), types spelled in a macro, cv-qualifiers between
the keywords (`int const unsigned`), char variables used as characters.

*Tests.* `tests/int-types/`: basic, chars, spellings (template arguments,
casts, sizeof, new, multi-keyword types), refused.

### const (RW-CXX-CONST) — proven

```cpp
int n = v.size();                    // -> const int n = v.size();   (never modified)
long total(std::vector<long> &v)     // -> long total(const std::vector<long> &v)
```

*Law.* Adding const changes no value; every use must be one whose meaning
cannot depend on the const: a plain read, `sizeof`, a field read, passing
to a `const T&` parameter (a const argument narrows the viable overloads
and leaves their ranking unchanged), a copy by a `const T&` constructor of
a class without `T&` constructors or constructor templates, a const member
function without a non-const overload, `[]` / `at` / `front` / `back` of
std vector, array or string whose result is only read, a range-for by copy
or const reference. For parameters the function type changes, so its name
is unique in the unit, all declarations are in the main file, it is not
virtual, a template, a constructor or a lambda, it is only called, and the
program is whole unless the function is static. Parameters and locals are
decided together (a reference passed down a chain of read-only helpers
becomes const in one run).

*Refuses.* Variables that look unmodified but cannot be proven so: lambda
captures, decltype, indirect calls, non-const overloads, a declaration
shared with a modified variable, the function-level reasons above.

*Tests.* `tests/const/`: locals, params, structs, chains, overloads,
refused, linkage (not whole program).

### templates (RW-CXX-TEMPLATES) — proven

```cpp
template <typename T> T gcd(T a, T b)   // -> template <cb::Integer T> T gcd(T a, T b)
```

Function templates stay templates, the image of a generic Rust `fn`; the
owner's reference rewriter turned them into generic lambdas, which leave
the image (a Rust closure cannot be generic).

*Law.* Every specialisation clang recorded has a cb::Integer T, so the
constrained template stays viable for every call with the same deduced
arguments and the same body. Constraints only break ties between
templates, so the pass refuses when another function template of the same
name exists or there is an explicit specialisation; a non-template of the
same name wins or loses as before.

*Refuses.* Never-instantiated templates; bodies printing their own
signature; dependent calls of it in a requires-expression or declaration
(an ambiguous call is false there, not an error); header declarations;
external linkage without whole-program knowledge (the constraint is part of
the mangled name). Member templates, class templates, abbreviated `auto`
parameters and generic lambdas are reported as out of scope. Arithmetic in
template bodies is dependent and arith leaves it (T = int8_t promotes).

*Tests.* `tests/templates/`: integers, mixed, competing, redecls,
not-whole-program.

## Known limits

- **Including charybdis.hpp adds standard declarations.** Every pass that
  writes `cb::` or a fixed-width name puts `#include "charybdis.hpp"` first,
  which brings in `<vector>`, `<cstdlib>` and the rest. In a file that says
  `using namespace std` and defines its own `min`, `max` or `abs`, an
  unqualified call could then see more candidates. No test exercises it;
  the differential tests would catch a changed choice on the programs run.
- **Output buffering.** `cb::print` flushes after every call. The include
  pass refuses files that can end without flushing stdio (see its section);
  resource exhaustion (allocation failure) is outside the law.
- **Single-run idempotence.** Two shapes need a second run of the same pass
  (an incdec edit inside a local class's method whose enclosing function is
  also edited; an `x += a[i++]` inside a lambda nested in an edited
  statement): the session refuses the overlapping edit and the next round
  makes it. The driver's fixpoint covers this; the golden cases avoid the
  shapes.
- **Templates.** Dependent code is never rewritten (types unknown until
  instantiation); arith, casts and incdec report or skip it.
