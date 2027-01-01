#include "charybdis.hpp"

// A sieve of Eratosthenes with a heap-allocated table, and a digit sum.
std::int32_t digit_sum(std::int32_t n) {
  std::int32_t s = 0;
  while (n > 0) {
    s = cb::add(s, cb::rem(n, 10));
    n = cb::div(n, 10);
  }
  return s;
}

int main() {
  const std::int32_t limit = 60;
  bool *composite = new bool[static_cast<std::uint64_t>(cb::add(limit, 1))];
  {
    std::int32_t i = 0;
    while (i <= limit) {
      composite[i] = false;
      i = cb::add(i, 1);
    }
  }
  std::int32_t count = 0;
  {
    std::int32_t p = 2;
    while (p <= limit) {
      if (composite[p]) {
        { p = cb::add(p, 1); continue; }
      }
      count = cb::add(count, 1);
      cb::print(p);
      cb::print(" ");
      {
        std::int32_t m = cb::mul(p, p);
        while (m <= limit) {
          composite[m] = true;
          m = cb::add(m, p);
        }
      }
      p = cb::add(p, 1);
    }
  }
  cb::print("\n");
  cb::print(count);
  cb::print(" primes, digit sum of the limit ");
  cb::println(digit_sum(limit));
  delete[] composite;
  return 0;
}
