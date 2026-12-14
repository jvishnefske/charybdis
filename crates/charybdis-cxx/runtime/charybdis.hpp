// charybdis.hpp: the runtime of regular C++ (SC++), the subset of C++ that
// maps one to one onto a subset of safe Rust. See docs/bijection.md.
//
// A program of the subset includes this header and nothing else. Every
// operation whose C++ meaning differs from Rust's (signed overflow,
// division, shifts, promotions of narrow types) is a function here that
// computes Rust's result or aborts exactly where Rust panics. The Rust side
// of each function is named in its comment; `cb.rs` is the Rust runtime.
//
// SPDX-License-Identifier: AGPL-3.0-or-later
#pragma once

// The subset relies on standard library hardening (C++26 P3471): an
// out-of-range `operator[]`, `front`, `back`, `pop_back` or an empty
// `optional` dereference must abort, as the same operation panics in Rust.
// libstdc++ implements it as _GLIBCXX_ASSERTIONS, libc++ as its hardening
// modes. The macros only take effect if they are defined before the first
// standard header, so a standard header included earlier is an error.
#if defined(_GLIBCXX_RELEASE) || defined(_LIBCPP_VERSION)
#error "charybdis.hpp must be the first header (standard library hardening)"
#endif
#define _GLIBCXX_ASSERTIONS 1
#define _LIBCPP_HARDENING_MODE _LIBCPP_HARDENING_MODE_FAST

#include <array>
#include <charconv>
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <expected>
#include <limits>
#include <memory>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <type_traits>
#include <utility>
#include <variant>
#include <vector>

static_assert(sizeof(void *) == 8 && sizeof(long) == 8, "the subset is LP64 only");

namespace cb {

// The integer types of the subset: the fixed-width types and size_t. Not
// bool and not the character types.
template <class T>
concept Integer = std::integral<T> && !std::same_as<std::remove_cv_t<T>, bool> &&
                  !std::same_as<std::remove_cv_t<T>, char> &&
                  !std::same_as<std::remove_cv_t<T>, wchar_t> &&
                  !std::same_as<std::remove_cv_t<T>, char8_t> &&
                  !std::same_as<std::remove_cv_t<T>, char16_t> &&
                  !std::same_as<std::remove_cv_t<T>, char32_t>;

// Rust: a panic under panic=abort, or std::process::abort(). Output is
// flushed by every print, so nothing is pending here.
[[noreturn]] inline void abort() noexcept { std::abort(); }

// ---- Arithmetic: Rust's operators with overflow-checks on. ----------------

// Rust: a + b (panics on overflow).
template <Integer T> constexpr T add(T a, T b) noexcept {
  T r{};
  if (__builtin_add_overflow(a, b, &r)) {
    cb::abort();
  }
  return r;
}

// Rust: a - b.
template <Integer T> constexpr T sub(T a, T b) noexcept {
  T r{};
  if (__builtin_sub_overflow(a, b, &r)) {
    cb::abort();
  }
  return r;
}

// Rust: a * b.
template <Integer T> constexpr T mul(T a, T b) noexcept {
  T r{};
  if (__builtin_mul_overflow(a, b, &r)) {
    cb::abort();
  }
  return r;
}

// Rust: a / b (panics on b == 0 and on MIN / -1; truncates toward zero).
template <Integer T> constexpr T div(T a, T b) noexcept {
  if (b == 0) {
    cb::abort();
  }
  if constexpr (std::is_signed_v<T>) {
    if (a == std::numeric_limits<T>::min() && b == T(-1)) {
      cb::abort();
    }
  }
  return static_cast<T>(a / b);
}

// Rust: a % b (panics on b == 0 and on MIN % -1; the sign of a).
template <Integer T> constexpr T rem(T a, T b) noexcept {
  if (b == 0) {
    cb::abort();
  }
  if constexpr (std::is_signed_v<T>) {
    if (a == std::numeric_limits<T>::min() && b == T(-1)) {
      cb::abort();
    }
  }
  return static_cast<T>(a % b);
}

// Rust: -a (signed only; panics on MIN).
template <Integer T> constexpr T neg(T a) noexcept {
  static_assert(std::is_signed_v<T>, "Rust has no negation of unsigned integers");
  if (a == std::numeric_limits<T>::min()) {
    cb::abort();
  }
  return static_cast<T>(-a);
}

// Rust: !a on an integer.
template <Integer T> constexpr T bit_not(T a) noexcept { return static_cast<T>(~a); }

// Rust: a & b.
template <Integer T> constexpr T bit_and(T a, T b) noexcept { return static_cast<T>(a & b); }

// Rust: a | b.
template <Integer T> constexpr T bit_or(T a, T b) noexcept { return static_cast<T>(a | b); }

// Rust: a ^ b.
template <Integer T> constexpr T bit_xor(T a, T b) noexcept { return static_cast<T>(a ^ b); }

namespace detail {
// The shift amount as a non-negative count below the width of T, or abort
// (Rust: "attempt to shift left/right with overflow").
template <Integer T, Integer S> constexpr unsigned shift_count(S b) noexcept {
  if constexpr (std::is_signed_v<S>) {
    if (b < 0) {
      cb::abort();
    }
  }
  if (static_cast<std::uint64_t>(b) >= static_cast<std::uint64_t>(std::numeric_limits<T>::digits +
                                                                   (std::is_signed_v<T> ? 1 : 0))) {
    cb::abort();
  }
  return static_cast<unsigned>(b);
}
} // namespace detail

// Rust: a << b (the bits shifted out are lost; panics when b is negative or
// not below the width of a).
template <Integer T, Integer S> constexpr T shl(T a, S b) noexcept {
  const unsigned n = detail::shift_count<T>(b);
  using U = std::make_unsigned_t<T>;
  return static_cast<T>(static_cast<U>(static_cast<std::uint64_t>(static_cast<U>(a)) << n));
}

// Rust: a >> b (arithmetic for signed a).
template <Integer T, Integer S> constexpr T shr(T a, S b) noexcept {
  const unsigned n = detail::shift_count<T>(b);
  return static_cast<T>(a >> n);
}

// ---- Wrapping arithmetic: Rust's wrapping_* methods. ----------------------

namespace detail {
// An unsigned type at least as wide as unsigned int, so that the arithmetic
// below is never promoted to a signed int.
template <Integer T>
using wide_unsigned =
    std::conditional_t<(sizeof(T) < sizeof(unsigned)), unsigned, std::make_unsigned_t<T>>;
} // namespace detail

// Rust: a.wrapping_add(b).
template <Integer T> constexpr T wrapping_add(T a, T b) noexcept {
  using W = detail::wide_unsigned<T>;
  return static_cast<T>(static_cast<W>(static_cast<std::make_unsigned_t<T>>(a)) +
                        static_cast<W>(static_cast<std::make_unsigned_t<T>>(b)));
}

// Rust: a.wrapping_sub(b).
template <Integer T> constexpr T wrapping_sub(T a, T b) noexcept {
  using W = detail::wide_unsigned<T>;
  return static_cast<T>(static_cast<W>(static_cast<std::make_unsigned_t<T>>(a)) -
                        static_cast<W>(static_cast<std::make_unsigned_t<T>>(b)));
}

// Rust: a.wrapping_mul(b).
template <Integer T> constexpr T wrapping_mul(T a, T b) noexcept {
  using W = detail::wide_unsigned<T>;
  return static_cast<T>(static_cast<W>(static_cast<std::make_unsigned_t<T>>(a)) *
                        static_cast<W>(static_cast<std::make_unsigned_t<T>>(b)));
}

// Rust: a.wrapping_neg().
template <Integer T> constexpr T wrapping_neg(T a) noexcept {
  using W = detail::wide_unsigned<T>;
  return static_cast<T>(W{0} - static_cast<W>(static_cast<std::make_unsigned_t<T>>(a)));
}

// ---- Conversions. ----------------------------------------------------------

// Rust: T::try_from(x).unwrap() (panics when x does not fit). `static_cast`
// is Rust's `as`: modulo 2^N, defined since C++20.
template <Integer T, Integer S> constexpr T narrow(S x) noexcept {
  if (!std::in_range<T>(x)) {
    cb::abort();
  }
  return static_cast<T>(x);
}

// ---- Arrays and ranges. ----------------------------------------------------

// Rust: [x; N].
template <class T, std::size_t N> constexpr std::array<T, N> array_repeat(const T &x) {
  std::array<T, N> a{};
  a.fill(x);
  return a;
}

// Rust: a..b in a `for` loop (empty when a >= b, unlike std::views::iota,
// whose precondition is a <= b).
template <Integer T> class range {
public:
  class iterator {
  public:
    constexpr explicit iterator(T v) noexcept : v_(v) {}
    constexpr T operator*() const noexcept { return v_; }
    constexpr iterator &operator++() noexcept {
      v_ = static_cast<T>(v_ + 1);
      return *this;
    }
    constexpr bool operator!=(const iterator &o) const noexcept { return v_ != o.v_; }

  private:
    T v_;
  };
  constexpr range(T a, T b) noexcept : a_(a), b_(a < b ? b : a) {}
  constexpr iterator begin() const noexcept { return iterator(a_); }
  constexpr iterator end() const noexcept { return iterator(b_); }

private:
  T a_;
  T b_;
};

// ---- Printing: Rust cb::print / cb::println. --------------------------------

namespace detail {
inline void write(std::string_view s) noexcept {
  std::fwrite(s.data(), 1, s.size(), stdout);
  std::fflush(stdout);
}
} // namespace detail

// Rust: cb::print(&x). Writes x and flushes, so output before an abort is
// never lost (Rust's stdout is line buffered, C's is not).
inline void print(std::string_view s) noexcept { detail::write(s); }
inline void print(const std::string &s) noexcept { detail::write(s); }
inline void print(const char *s) noexcept { detail::write(s); }
inline void print(bool b) noexcept { detail::write(b ? "true" : "false"); }
template <Integer T> void print(T x) noexcept {
  std::array<char, 24> buf{};
  const auto res = std::to_chars(buf.data(), buf.data() + buf.size(), x);
  detail::write(std::string_view(buf.data(), static_cast<std::size_t>(res.ptr - buf.data())));
}

// Rust: cb::println(&x).
template <class T> void println(const T &x) noexcept {
  cb::print(x);
  detail::write("\n");
}

} // namespace cb
