#include "charybdis.hpp"

// Recursion: direct, mutual, with several recursive calls whose results are
// bound to locals first (§6.4), and over a span.

std::uint64_t factorial(std::uint64_t n);

std::int64_t fib(std::int64_t n);

bool is_even(std::uint32_t n);

bool is_odd(std::uint32_t n);

std::uint64_t ackermann(std::uint64_t m, std::uint64_t n);

std::uint32_t hanoi(std::uint32_t n, std::uint8_t from, std::uint8_t to, std::uint8_t via);

std::uint64_t gcd(std::uint64_t a, std::uint64_t b);

std::uint64_t factorial(std::uint64_t n) {
  if (n <= 1UL) {
    return 1UL;
  }
  return cb::mul(n, factorial(cb::sub(n, 1UL)));
}

std::int64_t fib(std::int64_t n) {
  if (n < 2L) {
    return n;
  }
  const std::int64_t a = fib(cb::sub(n, 1L));
  const std::int64_t b = fib(cb::sub(n, 2L));
  return cb::add(a, b);
}

bool is_even(std::uint32_t n) {
  if (n == 0U) {
    return true;
  }
  return is_odd(cb::sub(n, 1U));
}

bool is_odd(std::uint32_t n) {
  if (n == 0U) {
    return false;
  }
  return is_even(cb::sub(n, 1U));
}

std::uint64_t ackermann(std::uint64_t m, std::uint64_t n) {
  if (m == 0UL) {
    return cb::add(n, 1UL);
  }
  if (n == 0UL) {
    return ackermann(cb::sub(m, 1UL), 1UL);
  }
  const std::uint64_t inner = ackermann(m, cb::sub(n, 1UL));
  return ackermann(cb::sub(m, 1UL), inner);
}

std::uint32_t hanoi(std::uint32_t n, std::uint8_t from, std::uint8_t to, std::uint8_t via) {
  if (n == 0U) {
    return 0U;
  }
  const std::uint32_t before = hanoi(cb::sub(n, 1U), from, via, to);
  if (n == 3U) {
    cb::print(from);
    cb::print("->");
    cb::print(to);
    cb::print(" ");
  }
  const std::uint32_t after = hanoi(cb::sub(n, 1U), via, to, from);
  return cb::add(cb::add(before, after), 1U);
}

std::uint64_t gcd(std::uint64_t a, std::uint64_t b) {
  return b == 0UL ? a : gcd(b, cb::rem(a, b));
}

int main() {
  cb::println(factorial(20UL));
  cb::println(fib(25L));
  cb::println(is_even(101U));
  cb::println(is_odd(101U));
  cb::println(ackermann(2UL, 3UL));
  const std::uint32_t moves = hanoi(5U, std::uint8_t{1}, std::uint8_t{3}, std::uint8_t{2});
  cb::println("");
  cb::println(moves);
  cb::println(gcd(1071UL, 462UL));
  cb::println(gcd(17UL, 0UL));
  return 0;
}
