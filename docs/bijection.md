# Regular C++ and safe Rust: the bijection

This document defines a subset **S** of C++ ("regular C++", SC++) and a
subset **R** of safe Rust, with two translations

- φ : S → R (`charybdis cxx to-rust`), and
- ψ : R → S (`charybdis cxx to-cxx`),

that are mutually inverse on canonical forms and preserve behaviour. It is
the specification that `crates/charybdis-cxx` implements and that the
corpus ledger (`scripts/cxx-ledger.sh`) and the property tests check.

The idea is the owner's: Rust read as a subset of C++. A C++ program that
avoids undefined behaviour, raw pointers, exceptions, inheritance and the
preprocessor, spells its integer types, initialises everything, and borrows
the way Rust borrows, *is* a Rust program written in C++ syntax. S makes
"the way Rust borrows" and "avoids undefined behaviour" checkable, and
fixes one spelling per construct on each side so the correspondence is a
function both ways.

This supersedes the "Not on the roadmap: C++" note in
[product.md](product.md): the C++ track lives next to the C → regular C →
Scylla → Rust track and shares nothing with it but the front-end approach
(clang's JSON AST, D-1) and the ledger discipline.

## 1. Architecture

There is one syntax tree, the **core** (`crates/charybdis-cxx/src/core.rs`),
and four functions around it:

```
         cxx_import                rust_print
  C++ ──────────────▶  core  ──────────────────▶ Rust
      ◀──────────────        ◀──────────────────
         cxx_print                 rust_parse
```

φ = `rust_print ∘ cxx_import` and ψ = `cxx_print ∘ rust_parse`. The core is
explicit about everything one language writes and the other leaves
implicit (a Rust `&x` that C++ writes as `x`, a C++ copy that Rust writes
as `.clone()`, a C++ `std::move(x)` that Rust writes as `x`, a Rust `*p`
that C++ writes as `p`), so neither printer needs type information. The
importers need it: `cxx_import` takes it from clang, `rust_parse` from the
core type checker (`typeck.rs`), which also enforces the rules of §6 that
are stated on the core and so hold for both sides by construction.

The canonical form of a program on either side is the printer's output
for its core tree: `canon_cxx(s) = cxx_print(cxx_import(s))`,
`canon_rust(r) = rust_print(rust_parse(r))`.

## 2. The laws

| Law | Statement | Checked by |
|---|---|---|
| L1a | ψ(φ(s)) = canon_cxx(s), byte for byte, for every s ∈ S | `roundtrip` per corpus program (ledger column L1); property test `prop_l1` over generated programs |
| L1b | φ(ψ(r)) = canon_rust(r), byte for byte, for every r in φ(S) | the same, starting from the Rust side |
| L1c | `rust_parse(rust_print(t)) = t` and `cxx_import(cxx_print(t)) = t` for every core tree t the generator makes | property test; L1a and L1b follow from it |
| L2 | s built as C++ (clang++, `-std=c++23`) and φ(s) built with rustc (`panic = "abort"`, `overflow-checks = true`) print the same bytes on stdout and end the same way: the same exit code, or both killed by SIGABRT | ledger column L2 over the corpus; ignored-by-default property test `prop_l2` over generated programs, run by the ledger script |
| L3 | every input outside S (resp. R) is rejected with at least one finding `file:line:col: [RULE] message`, and nothing is emitted; no rule fires on a program in S | the 63 reject samples in `corpus/cxx/reject`, each naming the rule it must produce (ledger); a located test per rule; every accepted corpus program |
| L4 | φ(s) contains no `unsafe` token, and no `#[allow]` other than the two in the fixed prelude (§5) | test `no_unsafe_anywhere` greps every Rust output of every test and corpus run |

What L1 and L2 do and do not establish is in §9.

## 3. Types

| Rust (R) | C++ (S) | Notes |
|---|---|---|
| `bool` | `bool` | |
| `i8` `i16` `i32` `i64` | `std::int8_t` `std::int16_t` `std::int32_t` `std::int64_t` | `int`, `long`, `short`, `char`, `unsigned` are not in S (R-CXX-TYPE): their widths are platform choices |
| `u8` `u16` `u32` `u64` | `std::uint8_t` ... `std::uint64_t` | |
| `usize` | `std::size_t` | the same C++ type as `std::uint64_t` on LP64; the subset tells them apart by the name the program spells, and never mixes them |
| `&str` | `std::string_view` | a view (§6.3) |
| `String` | `std::string` | |
| `[T; N]` | `std::array<T, N>` | `N` a literal or a `usize` constant |
| `&[T]` | `std::span<const T>` | a view |
| `&mut [T]` | `std::span<T>` | a view |
| `&T` | `const T&` | parameters, `for` loop variables and S1 match bindings only |
| `&mut T` | `T&` | the same |
| `Option<T>` | `std::optional<T>` | |
| `Vec<T>` | `std::vector<T>` | |
| `struct S` | `struct S` (aggregate) | §4 |
| `enum E` (fieldless, `#[repr(int)]`) | `enum class E : int` | §4 |
| `Box<T>` | `std::unique_ptr<T>` | S1, never null |
| `Result<T, E>` | `std::expected<T, E>` | S1 |
| `enum S { A(A), B(B) }` | `using S = std::variant<A, B>;` | S1 |
| `T: cb::Integer` | `template <cb::Integer T>` | S1 |
| (no return type) | `void` | return types only |

No floating point in S0 or S1: Rust's `as` from a float saturates where
C++'s conversion is undefined, and printing floats identically needs a
shortest-round-trip formatter on both sides (roadmap).

## 4. Constructs

Every line is one construct: the core node, its one Rust spelling, its one
C++ spelling. Importers accept the canonical spelling and the few lenient
spellings listed in §5.3; anything else is a finding.

### 4.1 Items

| Core | Rust | C++ |
|---|---|---|
| program prelude | the fixed prelude (§5.1) | `#include "charybdis.hpp"` |
| `Const` | `const N: usize = 4usize;` | `constexpr std::size_t N = 4UZ;` |
| `Struct` | `#[derive(Clone, Copy, Debug)] struct P { x: i32, a: [i32; 3] }` (`#[derive(Clone, Debug)]` when a field is not `Copy`) | `struct P { std::int32_t x; std::array<std::int32_t, 3> a; };` |
| `Enum` | `#[derive(Clone, Copy, Debug, PartialEq, Eq)] #[repr(i32)] enum C { Red = 0, Green = 1 }` | `enum class C : std::int32_t { Red = 0, Green = 1 };` |
| `Function` | `fn f(a: i32, p: &P, s: &mut [u8]) -> i32 { .. }` | `std::int32_t f(std::int32_t a, const P& p, std::span<std::uint8_t> s) { .. }` |
| mutated by-value parameter | `fn f(mut a: i32)` | `std::int32_t f(std::int32_t a)` |
| `main` | `fn cxx_main() -> i32 { .. }` and the fixed `fn main() { std::process::exit(cxx_main()); }` | `int main() { .. }` (the one place `int` is allowed) |

Every discriminant is written. Struct fields are never references or views.

### 4.2 Statements

| Core | Rust | C++ |
|---|---|---|
| `Let` (not mutated) | `let x: T = e;` | `const T x = e;` |
| `Let` (mutated) | `let mut x: T = e;` | `T x = e;` |
| `Assign` | `p = e;` / `*r = e;` | `p = e;` / `r = e;` |
| `Expr` | `f(a);` | `f(a);` |
| `If` | `if c { .. } else if d { .. } else { .. }` | `if (c) { .. } else if (d) { .. } else { .. }` |
| `While` | `while c { .. }` | `while (c) { .. }` |
| `Loop` | `loop { .. }` | `while (true) { .. }` |
| `ForRange` | `for i in a..b { .. }` | `for (const T i : cb::range(a, b)) { .. }` |
| `ForEach` Ref | `for x in c.iter() { .. }` | `for (const T& x : c) { .. }` |
| `ForEach` Mut | `for x in c.iter_mut() { .. }` | `for (T& x : c) { .. }` |
| `ForEach` Copied | `for x in c.iter().copied() { .. }` | `for (const T x : c) { .. }` |
| `Match` | `match e { 1 \| 2 => { .. } _ => { .. } }` | `switch (e) { case 1: case 2: { .. break; } default: { .. break; } }` |
| `Break` / `Continue` | `break;` / `continue;` | `break;` / `continue;` |
| `Return` | `return e;`, and `e` as the tail of a function body | `return e;` |
| `Block` | `{ .. }` | `{ .. }` |

"Mutated" is derived (`core::mutated_locals`): assigned, borrowed `&mut`,
the receiver of `push`/`pop`/`clear`/`push_str` or of an S1 `&mut self`
method, or iterated with `iter_mut()`. A `switch` arm ends with `break;`
unless its last statement is `return` or `continue`; `default` comes last.

### 4.3 Expressions

| Core | Rust | C++ |
|---|---|---|
| integer literal | `5` (i32), `5i64`, `5u8`, `5usize`, ..., `-5`, `i32::MIN` | `5`, `5L`, `5U`, `5UL`, `5UZ`, `std::uint8_t{5}`, `-5`, `std::numeric_limits<std::int32_t>::min()` |
| `true` / `false` | same | same |
| string literal | `"a\n"` | `"a\n"` |
| `a + b` `a - b` `a * b` `a / b` `a % b` | same | `cb::add(a, b)` `cb::sub` `cb::mul` `cb::div` `cb::rem` |
| `a & b` `a \| b` `a ^ b` `a << b` `a >> b` | same | `cb::bit_and` `cb::bit_or` `cb::bit_xor` `cb::shl` `cb::shr` |
| `-a` (signed) / `!a` (integer) | same | `cb::neg(a)` / `cb::bit_not(a)` |
| `a == b` ... `a >= b`, `&&`, `\|\|`, `!` (bool) | same | same |
| `a.wrapping_add(b)` (`_sub`, `_mul`), `a.wrapping_neg()` | same | `cb::wrapping_add(a, b)`, ..., `cb::wrapping_neg(a)` |
| `e as T` | same | `static_cast<T>(e)` |
| `T::try_from(e).unwrap()` | same | `cb::narrow<T>(e)` |
| call | `f(a, &b, &mut c)` | `f(a, b, c)` |
| print | `cb::print(&x)`, `cb::println(&x)`, `cb::print("lit")` | `cb::print(x)`, `cb::println(x)`, `cb::print("lit")` |
| abort | `cb::abort()` | `cb::abort()` |
| `Deref` | `*r` | `r` |
| `Field` / `Index` | `e.f` / `e[i]` | `e.f` / `e[i]` |
| `SliceFrom` / `SliceTo` | `&s[a..]` / `&s[..n]` (`&mut` for mutable) | `s.subspan(a)` / `s.first(n)` |
| `Clone` | `e.clone()` | `e` (a copy) |
| struct literal | `P { x: 1, a: [1, 2, 3] }` | `P{.x = 1, .a = std::array<std::int32_t, 3>{1, 2, 3}}` |
| array literal / repeat | `[a, b]` / `[x; N]` | `std::array<T, 2>{a, b}` / `cb::array_repeat<T, N>(x)` |
| vector literal / repeat | `vec![a, b]`, `Vec::new()` / `vec![x; n]` | `std::vector<T>{a, b}`, `std::vector<T>{}` / `std::vector<T>(n, x)` |
| `String::from(s)` | same | `std::string{s}` |
| `None` / `Some(e)` | same | `std::nullopt` / `std::make_optional(e)` |
| enum variant | `E::A` | `E::A` |
| conditional | `if c { a } else { b }` | `c ? a : b` |
| `len`, `is_empty` | `v.len()`, `v.is_empty()` | `v.size()`, `v.empty()` |
| `push`, `pop`, `clear` | `v.push(x)`, `v.pop().unwrap();`, `v.clear()` | `v.push_back(x)`, `v.pop_back();`, `v.clear()` |
| `is_some`, `unwrap`, `unwrap_or` | `o.is_some()`, `o.unwrap()`, `o.unwrap_or(d)` | `o.has_value()`, `o.value()`, `o.value_or(d)` |
| `push_str`, `as_str` | `s.push_str(t)`, `s.as_str()` | `s.append(t)`, `std::string_view(s)` |

Arguments: a parameter of type `&T` or `&mut T` (`const T&`, `T&`), a slice
or `&str` receives `&e` / `&mut e` when `e` is an owned place, and the
reference itself when `e` already has the expected reference type. The
runtime print functions take `&T` in Rust and `const T&` in C++, so the
same rule applies.

### 4.4 S1

| Core | Rust | C++ |
|---|---|---|
| method `&self` / `&mut self` | `impl P { fn get(&self) -> i32 { self.x } }` | declared in the struct, defined after it: `std::int32_t P::get() const { return this->x; }` |
| associated function | `fn make(x: i32) -> P` in `impl P`, called `P::make(1)` | `static P make(std::int32_t x);`, called `P::make(1)` |
| constructor | `fn new(x: i32) -> P { P { x: x } }`, called `P::new(1)` | `P(std::int32_t x) : x(x) {}`, called `P(1)` |
| destructor | `impl Drop for P { fn drop(&mut self) { .. } }` | `~P() { .. }` |
| `self` / field of self | `self`, `self.x`, `self.m()` | `(*this)`, `this->x`, `this->m()` |
| `Box<T>` | `Box::new(e)`, `*b`, `b.x` | `std::make_unique<T>(e)`, `*b`, `b->x` |
| move | `x` (a non-`Copy` value) | `std::move(x)` |
| generic function | `fn m<T: cb::Integer>(a: T, b: T) -> T` | `template <cb::Integer T> T m(T a, T b)` |
| sum type | `enum S { A(A), B(B) }`, `S::A(e)` | `using S = std::variant<A, B>;`, `S{e}` |
| match on a sum | `match &s { S::A(a) => { .. } S::B(b) => { .. } }` | `switch (s.index()) { case 0: { const A& a = std::get<0>(s); .. break; } .. }` |
| `Result` | `Ok(e)`, `Err(e)`, `r.is_ok()`, `r.unwrap()`, `r.unwrap_err()` | `std::expected<T, E>{std::in_place, e}`, `std::unexpected(e)`, `r.has_value()`, `r.value()`, `r.error()` |
| closure | `let f = \|x: i32\| -> i32 { x + k };`, `f(1)` | `const auto f = [&](std::int32_t x) -> std::int32_t { return cb::add(x, k); };`, `f(1)` |

Restrictions that keep S1 bijective and defined: a struct is the payload
of at most one sum type (so a sum `match` prints with a definite type); a
type with a destructor is never copied, never a temporary, and holds at
most one field with a destructor, only if it has its own (C++ destroys
fields in reverse declaration order, Rust in declaration order); a moved
variable is not used until it is assigned again; closures capture by
shared reference, do not assign their captures, and are only called.

Generic lambdas are outside the image: a Rust closure cannot be generic, so
the owner's reference rewriter (function template → generic lambda) leaves
S. Function templates stay function templates; their image is a generic
`fn`.

## 5. Canonical form

### 5.1 Rust

The file is a fixed prelude followed by `prettyplease`'s rendering of the
items, constants first, then types (each struct followed by its `impl`
block and its `impl Drop`), then functions in source order, then the fixed
`fn main`. The prelude is exactly:

```rust
// Generated from regular C++ (docs/bijection.md).
// The subset defines overflow and division by zero as a panic at run
// time; these two lints would reject such programs when the operands are
// constants, so they are allowed here and nowhere else.
#![allow(arithmetic_overflow, unconditional_panic)]

mod cb;
```

Integer literals carry a suffix unless they are `i32`; an `i32` literal
that is the operand of `as` or the receiver of a method keeps its suffix
too (`-5i32 as u32`, `5i32.wrapping_add(x)`), because rustc types an
unsuffixed literal from the cast target and cannot pick the method of
one. Parentheses appear
only where precedence requires them (and around nested comparisons, which
Rust does not chain). Every `let` has a type, except a closure's.

### 5.2 C++

`#include "charybdis.hpp"`, a blank line, the constants, the type
definitions (methods declared inside, defined later), the prototypes of
every function but `main`, then the function and method definitions in
source order. Two-space indentation, the opening brace on the line of its
statement, `} else {` on one line, one statement per line, a blank line
between top-level items, no line wrapping, minimal parentheses.

### 5.3 What the importers canonicalise

The importers accept a few spellings besides the canonical one, so that
ordinary code is in S without rewriting; each maps to the same core tree,
which is why L1 is stated against `canon`:

- C++: an integer literal implicitly converted to a type that holds its
  value (`std::uint8_t x = 5;`) is that type's literal; `const` on a
  local that is never mutated, or its absence, is free; items may come in
  any order the C++ compiler accepts; `else { if .. }` is `else if`;
  `std::numeric_limits<T>::max()` is a literal.
- Rust: `return e;` as the last statement is the tail `e`; field init
  shorthand `P { x }` is `P { x: x }`; `while true` is `loop`; `let mut`
  on a local that is never mutated is `let`; `i32::MAX` is a literal; an
  unsuffixed literal where the position fixes its type (a `let` with a
  type, an argument, an operand next to a typed one) has that type;
  `vec![]` is `Vec::new()`; a unit call without its semicolon at the end
  of a block is a statement.
- Both: an arm body (of a `match`/`switch`) whose only statement is a
  nested block is that block (`core::normalize`); Rust's printer cannot
  keep the extra braces, and they declare nothing.

## 6. Semantics: why S has no undefined behaviour

The rule for every operation: either C++ and Rust define it the same way,
or S writes it through a `cb::` helper (`runtime/charybdis.hpp`) that
computes Rust's result and calls `std::abort()` exactly where Rust
panics. Rust's side is built with `overflow-checks = true` and `panic =
"abort"`, so a Rust panic ends the process with SIGABRT, as `std::abort()`
does. Both sides flush stdout after every print, so output before an abort
is the same.

### 6.1 Integers

| Operation | C++ by itself | Rust (overflow-checks on) | S |
|---|---|---|---|
| signed `+ - *` overflow | undefined | panic | `cb::add` etc. abort |
| unsigned `+ - *` overflow | wraps (32, 64 bit); narrow types promote to `int` | panic | `cb::add` etc. abort; `cb::wrapping_*` = `wrapping_*` |
| narrow operands (`i8`, `u16`, ...) | promoted to `int`, result type `int` | stay in their type | helpers compute in the operand type |
| `/`, `%` by zero; `MIN / -1`, `MIN % -1` | undefined | panic | abort |
| `/`, `%` rounding | toward zero; remainder has the dividend's sign | the same | identical |
| shift by a negative amount or ≥ the width | undefined | panic | abort |
| left shift of a negative value | defined since C++20 (two's complement) | defined (bits shifted out are lost) | identical |
| right shift of a negative value | arithmetic since C++20 | arithmetic | identical |
| `-MIN` | undefined | panic | `cb::neg` aborts |
| conversion between integer types | modulo 2^N since C++20 | `as`: modulo 2^N | `static_cast` = `as`; `cb::narrow` = `try_from().unwrap()` |
| comparison of mixed signedness | converts (surprising) | does not compile | operands have the same type (R-CXX-MIXED) |
| implicit conversion | everywhere | nowhere | none, except a literal to a type that holds it |

### 6.2 Memory

| Hazard | How S excludes it |
|---|---|
| out-of-bounds `[]`, `front`, `back`, `pop_back`, empty `optional` access | `charybdis.hpp` turns on standard library hardening (`_GLIBCXX_ASSERTIONS`, libc++ hardening; C++26 P3471): an abort, where Rust panics. The header must come first (it `#error`s otherwise) |
| uninitialised reads | every variable is initialised at its declaration (R-CXX-UNINIT) |
| dangling references | references and views exist only as parameters, loop variables and match bindings (R-CXX-REF-LOCAL), plus view locals initialised from a literal or a view parameter; no function returns one (R-CXX-REF-RETURN); no field holds one (R-CXX-REF-FIELD) |
| iterator invalidation | the body of a `for` over a container does not mutate the container's root variable (R-CORE-FOR-MUT) |
| raw pointers, `new`/`delete`, pointer arithmetic | not in S (R-CXX-POINTER) |
| use after move | (S1) a moved variable is not used again before it is assigned (R-CORE-USE-AFTER-MOVE, a data-flow analysis) |

### 6.3 Aliasing: what the borrow checker would reject

Rust forbids a `&mut` that overlaps any other live reference. S keeps
references so short-lived that one rule at each call suffices:

- **R-CORE-ALIAS**: in a call, an argument bound to `T&` or `std::span<T>`
  (a mutable borrow) must be a place whose root variable no other argument
  mentions. `swap(a[0], a[1])` is rejected (Rust rejects it too);
  `f(a, b)` with distinct roots is fine. A `T&` parameter passed on to a
  `const T&` parameter is a shared reborrow: other arguments may read
  through it (`f(p.x, p)`) but not pass it to another call or borrow it
  mutably (`k(p, h(p))`, which rustc rejects).
- Since references live only as parameters, two reference parameters of
  one function never overlap: every call site was checked.
- A method of a built-in type that mutates its receiver (`push_back`) may
  read the receiver in its arguments (`v.push_back(v.size())`, Rust's
  two-phase borrows accept it); it may not borrow it.

### 6.4 Evaluation order

Rust evaluates operands and arguments left to right. C++ leaves the order
of function arguments and of most binary operands unspecified (clang and
gcc differ), and S's helpers are function calls. **R-CORE-ORDER**: among
the operands of one operator or the arguments of one call, if one contains
a call that can print or mutate (a function of the program, a print, a
mutating method), no other may contain anything that can abort or have an
effect (another such call, a helper that can abort, indexing, `value()`).
Short-circuit operators, `?:` and assignment (right side first, then the
place, in both languages since C++17) are sequenced and exempt. The rule
is on the core, so R satisfies it too: a Rust program that relies on
left-to-right order across such operands is outside R and is reported
with the same finding (R-CORE-ORDER) and the fix (bind the first operand
with `let`). A function of the program counts as effectful when it can
print or mutate what its caller sees: it prints, takes a `&mut`, or calls
such a function (computed over the call graph); possible non-termination
is not counted.

### 6.5 Control flow

- A non-`void` function returns on every path (R-CORE-RETURN); flowing
  off its end is undefined in C++ and does not compile in Rust.
- `break` never appears inside a `switch` except as the last statement of
  an arm (in Rust, `break` in a `match` leaves the loop; in C++ it leaves
  the `switch`).
- A `switch` arm never falls through.
- No `goto`, no labels, no exceptions (`throw`, `try`), no `do`/`while`
  (roadmap), no C-style `for` (the rewriting tool turns it into
  `cb::range` or `while`).

## 7. Outside S, and why

| Construct | Why it is out | Rule |
|---|---|---|
| `int`, `long`, `char`, `unsigned`, floats | width is a platform choice / no S0 float semantics | R-CXX-TYPE |
| raw pointers, `nullptr`, `new`, `delete`, pointer arithmetic | no safe Rust image without ownership facts the rewriting tool must supply first | R-CXX-POINTER |
| C arrays | `std::array` is the image of `[T; N]` | R-CXX-C-ARRAY |
| references outside parameters and loops, returned references | lifetimes; R has none | R-CXX-REF-LOCAL, R-CXX-REF-RETURN, R-CXX-REF-FIELD |
| classes with private members, inheritance, virtual functions | no image in R (traits are not inheritance) | R-CXX-CLASS |
| exceptions | Rust has none; `Result` is S1 | R-CXX-EXCEPTION |
| `goto`, labels, `do`, C `for`, comma operator | control flow that R spells differently or not at all | R-CXX-CONTROL |
| `++`, `--`, compound assignment, assignment as a value | side effects inside expressions | R-CXX-SIDE-EFFECT |
| macros (other than the header), `using namespace`, typedefs, `auto` | the image has one spelling per type | R-CXX-PREPROCESSOR, R-CXX-ALIAS-TYPE, R-CXX-AUTO |
| default arguments, overloading | Rust has neither | R-CXX-OVERLOAD |
| global variables | Rust `static mut` needs `unsafe` | R-CXX-GLOBAL |
| unions, bit-fields, `reinterpret_cast`, `const_cast`, C casts | no defined image | R-CXX-CAST, R-CXX-UNION |
| generic lambdas | Rust closures cannot be generic | R-CXX-LAMBDA |
| anything else clang shows us | never guessed | R-CXX-UNSUPPORTED |

The rule ids are listed with a one-line description in
`cxx_import::RULES` (R-CXX-*, what clang shows that S does not have),
`check::RULES` (R-CORE-*, the rules of §6 stated on the core, which both
sides obey) and `rust_parse::RULES` (R-RS-*, Rust outside R). Each has a
located test (`tests/cxx_rules.rs`, `tests/rust_reject.rs`), and the
C++-facing ones a reject sample in `corpus/cxx/reject/` whose first line
names the rule the ledger requires.

## 8. Stages

- **S0**: everything in §3 and §4 except §4.4.
- **S1**: §4.4, as far as the ledger proves it; what it covers today is in
  the README table.
- **Roadmap**: floats (needs shortest round-trip printing on both sides);
  `do`/`while`; traits beyond the fixed bounds (C++ concepts ↔ traits with
  methods); slices of vectors and arrays (`std::span(v).subspan(a)`);
  `if let` / `std::optional` pattern matching; multiple files (modules ↔
  headers); returning references (needs lifetime inference: the image of
  `const T& f(const T& a)` is `fn f<'a>(a: &'a T) -> &'a T`).

## 9. What the laws establish, and what they do not

- L1c is checked on every tree the generator makes and every corpus
  program; L1a and L1b follow from it for those inputs. It is not proved
  for all of S.
- L2 is a differential test: it holds on the programs and inputs that were
  run. It is evidence that the helper semantics match, not a proof; the
  helpers themselves are tested exhaustively on the integer edge cases of
  every type (`runtime_matches_rust_operators`).
- L3's "no undefined behaviour reachable from S" rests on the rules of §6
  being complete. They are a design argument, reviewed, with a sample per
  rule; standard library hardening is a property of the library build
  (libstdc++ with `_GLIBCXX_ASSERTIONS`), not of ISO C++20/23.
