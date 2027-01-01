// In the style of the classic Fibonacci benchmark (naive recursion vs iteration). Own code.
#include "charybdis.hpp"

std::int32_t fib_rec(std::int32_t n);

std::uint64_t fib_iter(std::uint32_t n);

std::int32_t fib_rec(std::int32_t n) {
  if (n < 2) {
    return n;
  }
  const std::int32_t a = fib_rec(cb::sub(n, 1));
  const std::int32_t b = fib_rec(cb::sub(n, 2));
  return cb::add(a, b);
}

std::uint64_t fib_iter(std::uint32_t n) {
  std::uint64_t a = 0UL;
  std::uint64_t b = 1UL;
  std::uint32_t i = 0U;
  while (i < n) {
    const std::uint64_t next = cb::add(a, b);
    a = b;
    b = next;
    i = cb::add(i, 1U);
  }
  return a;
}

int main() {
  for (const std::int32_t n : cb::range(0, 15)) {
    cb::print(fib_rec(n));
    cb::print(" ");
  }
  cb::println("");
  cb::print("fib_rec(25) = ");
  cb::println(fib_rec(25));
  cb::print("fib_iter(50) = ");
  cb::println(fib_iter(50U));
  cb::print("fib_iter(90) = ");
  cb::println(fib_iter(90U));
  const std::int32_t r = fib_rec(20);
  const std::uint64_t i = fib_iter(20U);
  if (static_cast<std::uint64_t>(r) != i) {
    return 1;
  }
  return 0;
}
