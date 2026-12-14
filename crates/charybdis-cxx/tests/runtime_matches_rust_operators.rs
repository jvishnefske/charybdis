//! The C++ helpers of `charybdis.hpp` against Rust's own operators, on the
//! integer edge cases of every type (docs/bijection.md §6.1 and §9).
//!
//! For every integer type and every operation of the subset (the checked
//! arithmetic, negation, the bitwise operators, shifts by an amount of every
//! integer type, the wrapping methods, `static_cast` / `as` and
//! `cb::narrow` / `try_from().unwrap()` between every pair of types), the
//! expected result is computed here, in Rust, from the `checked_*` /
//! `wrapping_*` / `as` / `try_from` API, where `None` means "Rust panics,
//! so the program aborts". That model is itself cross-checked against
//! Rust's real operators (`a + b`, `a << s`, ...) under `catch_unwind`
//! whenever this test is built with overflow checks on (the dev profile).
//!
//! One generated C++ program holds every case in a table. Run without an
//! argument it computes every case that should not abort and prints one
//! result per line; run with a case index it computes only that case. Each
//! case that should abort runs as its own process and must end with
//! SIGABRT and print nothing. Every result must match.

use charybdis_cxx::core::Int;
use charybdis_cxx::harness::{build_cxx, run};
use std::fmt::Write as _;
use std::hint::black_box as bb;
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The operations under test. The discriminant is the op code the C++
/// driver dispatches on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Neg,
    BitNot,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    WrappingAdd,
    WrappingSub,
    WrappingMul,
    WrappingNeg,
    Cast,
    Narrow,
}

const OPS: [Op; 18] = [
    Op::Add,
    Op::Sub,
    Op::Mul,
    Op::Div,
    Op::Rem,
    Op::Neg,
    Op::BitNot,
    Op::BitAnd,
    Op::BitOr,
    Op::BitXor,
    Op::Shl,
    Op::Shr,
    Op::WrappingAdd,
    Op::WrappingSub,
    Op::WrappingMul,
    Op::WrappingNeg,
    Op::Cast,
    Op::Narrow,
];

/// One case: `op` on a value `a` of type `t` and, for binary operators, a
/// second operand `b` of type `u` (the type of `a` for arithmetic, the
/// shift amount's type for shifts, the target type for conversions).
#[derive(Clone, Copy, Debug)]
struct Case {
    op: Op,
    t: Int,
    u: Int,
    a: i128,
    b: i128,
    /// The Rust result, `None` when Rust panics.
    expected: Option<i128>,
}

impl Case {
    fn describe(&self) -> String {
        match self.op {
            Op::Neg | Op::BitNot | Op::WrappingNeg => {
                format!("{:?}({}{})", self.op, self.a, self.t.rust())
            }
            Op::Cast => format!("{}{} as {}", self.a, self.t.rust(), self.u.rust()),
            Op::Narrow => format!(
                "{}::try_from({}{}).unwrap()",
                self.u.rust(),
                self.a,
                self.t.rust()
            ),
            _ => format!(
                "{:?}({}{}, {}{})",
                self.op,
                self.a,
                self.t.rust(),
                self.b,
                self.u.rust()
            ),
        }
    }
}

/// Runs `$body` with `$T` a type alias for the Rust type of the `Int` `$i`.
macro_rules! with_int {
    ($i:expr, $T:ident, $body:block) => {
        match $i {
            Int::I8 => {
                type $T = i8;
                $body
            }
            Int::I16 => {
                type $T = i16;
                $body
            }
            Int::I32 => {
                type $T = i32;
                $body
            }
            Int::I64 => {
                type $T = i64;
                $body
            }
            Int::U8 => {
                type $T = u8;
                $body
            }
            Int::U16 => {
                type $T = u16;
                $body
            }
            Int::U32 => {
                type $T = u32;
                $body
            }
            Int::U64 => {
                type $T = u64;
                $body
            }
            Int::Usize => {
                type $T = usize;
                $body
            }
        }
    };
}

/// Rust's `-x`, which does not exist for unsigned types (no case asks for
/// it; the generator never makes one).
trait RealNeg {
    fn real_neg(self) -> Self;
}

macro_rules! real_neg {
    (signed: $($t:ty)*; unsigned: $($u:ty)*) => {
        $(impl RealNeg for $t {
            fn real_neg(self) -> Self {
                -self
            }
        })*
        $(impl RealNeg for $u {
            fn real_neg(self) -> Self {
                unreachable!("no negation of an unsigned integer is a case")
            }
        })*
    };
}
real_neg!(signed: i8 i16 i32 i64; unsigned: u8 u16 u32 u64 usize);

/// `D::try_from(x).ok()`, written generically: for the pairs where the
/// conversion cannot fail (`i8` to `i16`) a direct call is what the test
/// means to exercise, but clippy would ask for `From` there.
fn try_from<S, D: TryFrom<S>>(x: S) -> Option<D> {
    D::try_from(x).ok()
}

/// The model: Rust's checked API, `None` where Rust's operator panics.
fn model(op: Op, t: Int, u: Int, a: i128, b: i128) -> Option<i128> {
    with_int!(t, T, {
        with_int!(u, U, {
            let x = a as T;
            let y = b as T;
            let in_width = b >= 0 && b < i128::from(T::BITS);
            match op {
                Op::Add => x.checked_add(y).map(|r| r as i128),
                Op::Sub => x.checked_sub(y).map(|r| r as i128),
                Op::Mul => x.checked_mul(y).map(|r| r as i128),
                Op::Div => x.checked_div(y).map(|r| r as i128),
                Op::Rem => x.checked_rem(y).map(|r| r as i128),
                Op::Neg => x.checked_neg().map(|r| r as i128),
                Op::BitNot => Some(!x as i128),
                Op::BitAnd => Some((x & y) as i128),
                Op::BitOr => Some((x | y) as i128),
                Op::BitXor => Some((x ^ y) as i128),
                Op::Shl => in_width.then(|| x.wrapping_shl(b as u32) as i128),
                Op::Shr => in_width.then(|| x.wrapping_shr(b as u32) as i128),
                Op::WrappingAdd => Some(x.wrapping_add(y) as i128),
                Op::WrappingSub => Some(x.wrapping_sub(y) as i128),
                Op::WrappingMul => Some(x.wrapping_mul(y) as i128),
                Op::WrappingNeg => Some(x.wrapping_neg() as i128),
                Op::Cast => Some(x as U as i128),
                Op::Narrow => try_from::<T, U>(x).map(|r| r as i128),
            }
        })
    })
}

/// Rust's real operators, a panic caught as `None`. Only meaningful with
/// overflow checks on.
fn real(op: Op, t: Int, u: Int, a: i128, b: i128) -> Option<i128> {
    with_int!(t, T, {
        with_int!(u, U, {
            let x = a as T;
            let y = b as T;
            let s = b as U;
            catch_unwind(move || match op {
                Op::Add => (bb(x) + bb(y)) as i128,
                Op::Sub => (bb(x) - bb(y)) as i128,
                Op::Mul => (bb(x) * bb(y)) as i128,
                Op::Div => (bb(x) / bb(y)) as i128,
                Op::Rem => (bb(x) % bb(y)) as i128,
                Op::Neg => bb(x).real_neg() as i128,
                Op::BitNot => !bb(x) as i128,
                Op::BitAnd => (bb(x) & bb(y)) as i128,
                Op::BitOr => (bb(x) | bb(y)) as i128,
                Op::BitXor => (bb(x) ^ bb(y)) as i128,
                Op::Shl => (bb(x) << bb(s)) as i128,
                Op::Shr => (bb(x) >> bb(s)) as i128,
                Op::WrappingAdd => bb(x).wrapping_add(bb(y)) as i128,
                Op::WrappingSub => bb(x).wrapping_sub(bb(y)) as i128,
                Op::WrappingMul => bb(x).wrapping_mul(bb(y)) as i128,
                Op::WrappingNeg => bb(x).wrapping_neg() as i128,
                Op::Cast => bb(x) as U as i128,
                Op::Narrow => try_from::<T, U>(bb(x)).unwrap() as i128,
            })
            .ok()
        })
    })
}

/// A fixed-seed splitmix64, for a few values that are not edges.
struct SplitMix(u64);

impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A value of type `t`, uniform over its bit patterns.
    fn value(&mut self, t: Int) -> i128 {
        let raw = i128::from(self.next()) & ((1i128 << t.bits()) - 1);
        if t.signed() && raw > t.max() {
            raw - (1i128 << t.bits())
        } else {
            raw
        }
    }
}

fn dedup_in(t: Int, vals: impl IntoIterator<Item = i128>) -> Vec<i128> {
    let mut out = Vec::new();
    for v in vals {
        if t.contains(v) && !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// The edge values of `t`: its extremes and their neighbours, the values
/// around zero, the width and its neighbours (shift-relevant), and three
/// fixed random values.
fn edges(t: Int, rng: &mut SplitMix) -> Vec<i128> {
    let w = i128::from(t.bits());
    let randoms = [rng.value(t), rng.value(t), rng.value(t)];
    dedup_in(
        t,
        [
            t.min(),
            t.min() + 1,
            -2,
            -1,
            0,
            1,
            2,
            t.max() - 1,
            t.max(),
            w - 1,
            w,
            w + 1,
        ]
        .into_iter()
        .chain(randoms),
    )
}

/// The shift amounts of type `u` for a value of type `t`: negative ones,
/// zero, the width and its neighbours, the extremes of `u`, and 2^32 (which
/// a shift that looked only at the low 32 bits of the amount would get
/// wrong).
fn shift_amounts(t: Int, u: Int) -> Vec<i128> {
    let w = i128::from(t.bits());
    dedup_in(
        u,
        [
            -1,
            u.min(),
            0,
            1,
            w - 1,
            w,
            w + 1,
            u.max(),
            1i128 << 32,
            (1i128 << 32) + 1,
        ],
    )
}

fn all_cases() -> Vec<Case> {
    let mut rng = SplitMix(0x00C0_FFEE_D00D_F00D);
    let edge: Vec<(Int, Vec<i128>)> = Int::ALL.iter().map(|&t| (t, edges(t, &mut rng))).collect();
    let mut cases = Vec::new();
    let mut push = |op, t, u, a, b| {
        cases.push(Case {
            op,
            t,
            u,
            a,
            b,
            expected: model(op, t, u, a, b),
        })
    };
    for (t, vals) in &edge {
        let t = *t;
        for op in OPS {
            match op {
                Op::Neg | Op::BitNot | Op::WrappingNeg => {
                    if op == Op::Neg && !t.signed() {
                        continue;
                    }
                    for &a in vals {
                        push(op, t, t, a, 0);
                    }
                }
                Op::Shl | Op::Shr => {
                    for u in Int::ALL {
                        for &a in vals {
                            for b in shift_amounts(t, u) {
                                push(op, t, u, a, b);
                            }
                        }
                    }
                }
                Op::Cast | Op::Narrow => {
                    for u in Int::ALL {
                        for &a in vals {
                            push(op, t, u, a, 0);
                        }
                    }
                }
                _ => {
                    for &a in vals {
                        for &b in vals {
                            push(op, t, t, a, b);
                        }
                    }
                }
            }
        }
    }
    cases
}

fn type_index(t: Int) -> usize {
    Int::ALL.iter().position(|&x| x == t).unwrap()
}

/// The C++ driver: the case table and a dispatch through templates on the
/// operand types.
fn cxx_program(cases: &[Case]) -> String {
    let mut s = String::from(
        r#"#include "charybdis.hpp"

#include <sys/prctl.h>

namespace {

struct Case {
  std::uint8_t op;
  std::uint8_t t;
  std::uint8_t u;
  bool aborts;
  std::uint64_t a;
  std::uint64_t b;
};

// The operands are bit patterns; static_cast to the operand type is modulo
// 2^N, so it gives back the value the test meant.
template <class T, class U> void run(int op, std::uint64_t a, std::uint64_t b) {
  const T x = static_cast<T>(a);
  const T y = static_cast<T>(b);
  const U s = static_cast<U>(b);
  switch (op) {
  case 0: cb::println(cb::add(x, y)); break;
  case 1: cb::println(cb::sub(x, y)); break;
  case 2: cb::println(cb::mul(x, y)); break;
  case 3: cb::println(cb::div(x, y)); break;
  case 4: cb::println(cb::rem(x, y)); break;
  case 5:
    if constexpr (std::is_signed_v<T>) {
      cb::println(cb::neg(x));
    } else {
      cb::println("negation of an unsigned type is not a case");
      std::exit(99);
    }
    break;
  case 6: cb::println(cb::bit_not(x)); break;
  case 7: cb::println(cb::bit_and(x, y)); break;
  case 8: cb::println(cb::bit_or(x, y)); break;
  case 9: cb::println(cb::bit_xor(x, y)); break;
  case 10: cb::println(cb::shl(x, s)); break;
  case 11: cb::println(cb::shr(x, s)); break;
  case 12: cb::println(cb::wrapping_add(x, y)); break;
  case 13: cb::println(cb::wrapping_sub(x, y)); break;
  case 14: cb::println(cb::wrapping_mul(x, y)); break;
  case 15: cb::println(cb::wrapping_neg(x)); break;
  case 16: cb::println(static_cast<U>(x)); break;
  case 17: cb::println(cb::narrow<U>(x)); break;
  default:
    cb::println("unknown op");
    std::exit(98);
  }
}

#define CB_TYPES(X) X(0, std::int8_t) X(1, std::int16_t) X(2, std::int32_t) X(3, std::int64_t) \
  X(4, std::uint8_t) X(5, std::uint16_t) X(6, std::uint32_t) X(7, std::uint64_t) X(8, std::size_t)

template <class T> void dispatch_u(const Case &c) {
  switch (c.u) {
#define CB_U(i, U) case i: run<T, U>(c.op, c.a, c.b); return;
    CB_TYPES(CB_U)
  }
  std::exit(97);
}

void dispatch(const Case &c) {
  switch (c.t) {
#define CB_T(i, T) case i: dispatch_u<T>(c); return;
    CB_TYPES(CB_T)
  }
  std::exit(96);
}

const Case CASES[] = {
"#,
    );
    for c in cases {
        let _ = writeln!(
            s,
            "    {{{}, {}, {}, {}, 0x{:x}ULL, 0x{:x}ULL}},",
            c.op as u8,
            type_index(c.t),
            type_index(c.u),
            c.expected.is_none(),
            c.a as u64,
            c.b as u64
        );
    }
    s.push_str(
        r#"};

} // namespace

int main(int argc, char **argv) {
  // No core dump: with a piped core_pattern (systemd-coredump) the kernel
  // runs the dump helper even under `ulimit -c 0`, which costs ~70 ms per
  // aborting case. A non-dumpable process skips it.
  prctl(PR_SET_DUMPABLE, 0, 0, 0, 0);
  const std::size_t n = sizeof(CASES) / sizeof(CASES[0]);
  if (argc > 1) {
    const unsigned long long i = std::strtoull(argv[1], nullptr, 10);
    if (i >= n) {
      return 95;
    }
    dispatch(CASES[i]);
    return 0;
  }
  for (std::size_t i = 0; i < n; ++i) {
    if (!CASES[i].aborts) {
      dispatch(CASES[i]);
    }
  }
  return 0;
}
"#,
    );
    s
}

fn scratch() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("runtime_matches_rust_operators");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch directory");
    dir
}

/// Runs every case in `idx` as its own process, in parallel; returns the
/// failures.
fn run_each(exe: &Path, cases: &[Case], idx: &[usize]) -> Vec<String> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = idx.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = idx
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    let mut bad = Vec::new();
                    for &i in part {
                        let c = &cases[i];
                        let o = run(exe, &[&i.to_string()], Duration::from_secs(20));
                        let out = String::from_utf8_lossy(&o.stdout).into_owned();
                        let ok = match c.expected {
                            None => o.aborted() && o.stdout.is_empty(),
                            Some(v) => o.code == Some(0) && out == format!("{v}\n"),
                        };
                        if !ok {
                            bad.push(format!(
                                "case {i}: {}: expected {}, C++ printed {out:?} and ended with {}",
                                c.describe(),
                                c.expected.map_or("an abort".to_string(), |v| v.to_string()),
                                o.status()
                            ));
                        }
                    }
                    bad
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("worker thread"))
            .collect()
    })
}

#[test]
fn every_helper_matches_rusts_operator_on_every_edge_case() {
    let start = Instant::now();
    let cases = all_cases();

    // The model against Rust's real operators.
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let overflow_checks = catch_unwind(|| bb(i32::MAX) + bb(1)).is_err();
    let mut model_errors = Vec::new();
    if overflow_checks {
        for c in &cases {
            let r = real(c.op, c.t, c.u, c.a, c.b);
            if r != c.expected {
                model_errors.push(format!(
                    "{}: model {:?}, real operator {:?}",
                    c.describe(),
                    c.expected,
                    r
                ));
            }
        }
    }
    std::panic::set_hook(prev);
    if !overflow_checks {
        println!("overflow checks are off in this build: the model is not cross-checked against Rust's operators (the C++ comparison still runs)");
    }
    assert!(
        model_errors.is_empty(),
        "{} cases where the checked model differs from Rust's operator:\n{}",
        model_errors.len(),
        model_errors[..model_errors.len().min(40)].join("\n")
    );

    // Build the driver.
    let dir = scratch();
    let t0 = Instant::now();
    let exe = build_cxx(&cxx_program(&cases), &dir).expect("the C++ driver builds");
    let compile = t0.elapsed();

    // Every non-aborting case in one run.
    let t1 = Instant::now();
    let o = run(&exe, &[], Duration::from_secs(60));
    assert_eq!(o.code, Some(0), "the batch run ended with {}", o.status());
    let out = String::from_utf8(o.stdout).expect("ASCII output");
    let lines: Vec<&str> = out.lines().collect();
    let ok: Vec<usize> = (0..cases.len())
        .filter(|&i| cases[i].expected.is_some())
        .collect();
    assert_eq!(lines.len(), ok.len(), "one line per non-aborting case");
    let mut mismatches = Vec::new();
    for (&i, line) in ok.iter().zip(&lines) {
        let want = cases[i].expected.unwrap().to_string();
        if *line != want {
            mismatches.push(format!(
                "case {i}: {}: Rust {want}, C++ {line}",
                cases[i].describe()
            ));
        }
    }
    let batch = t1.elapsed();

    // Every aborting case in its own process, and a sample of the others
    // run by index (the per-case mode prints what the batch printed).
    let t2 = Instant::now();
    let aborting: Vec<usize> = (0..cases.len())
        .filter(|&i| cases[i].expected.is_none())
        .collect();
    let mut singles = aborting.clone();
    singles.extend(ok.iter().step_by(97));
    mismatches.extend(run_each(&exe, &cases, &singles));
    let each = t2.elapsed();

    // The counts, by operator family.
    println!("{:<12} {:>9} {:>9}", "operation", "results", "aborts");
    for op in OPS {
        let n = cases.iter().filter(|c| c.op == op).count();
        let a = cases
            .iter()
            .filter(|c| c.op == op && c.expected.is_none())
            .count();
        println!("{:<12} {:>9} {:>9}", format!("{op:?}"), n - a, a);
    }
    println!(
        "{} cases: {} results compared in one run, {} aborts each in its own process (+{} sampled results by index)",
        cases.len(),
        ok.len(),
        aborting.len(),
        singles.len() - aborting.len()
    );
    println!(
        "C++ compile {:.1?}, batch run {:.1?}, per-case runs {:.1?}, total {:.1?}",
        compile,
        batch,
        each,
        start.elapsed()
    );
    assert!(
        mismatches.is_empty(),
        "{} mismatches between charybdis.hpp and Rust:\n{}",
        mismatches.len(),
        mismatches[..mismatches.len().min(40)].join("\n")
    );
}

#[test]
fn the_case_set_covers_every_type_operation_and_both_outcomes() {
    let cases = all_cases();
    for op in OPS {
        for t in Int::ALL {
            if op == Op::Neg && !t.signed() {
                continue;
            }
            let of = |c: &&Case| c.op == op && c.t == t;
            assert!(cases.iter().any(|c| of(&c)), "{op:?} on {t:?}");
            let can_abort = !matches!(
                op,
                Op::BitNot
                    | Op::BitAnd
                    | Op::BitOr
                    | Op::BitXor
                    | Op::WrappingAdd
                    | Op::WrappingSub
                    | Op::WrappingMul
                    | Op::WrappingNeg
                    | Op::Cast
            );
            if can_abort {
                assert!(
                    cases.iter().filter(of).any(|c| c.expected.is_none()),
                    "{op:?} on {t:?} never aborts"
                );
            }
            assert!(
                cases.iter().filter(of).any(|c| c.expected.is_some()),
                "{op:?} on {t:?} never returns"
            );
        }
    }
    // Shifts and conversions pair every type with every other.
    for op in [Op::Shl, Op::Shr, Op::Cast, Op::Narrow] {
        for t in Int::ALL {
            for u in Int::ALL {
                assert!(cases.iter().any(|c| c.op == op && c.t == t && c.u == u));
            }
        }
    }
}
