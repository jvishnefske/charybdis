// In the style of the classic integer square root by Newton's method (Heron). Own code.
#include "charybdis.hpp"

std::uint64_t isqrt(std::uint64_t n);

std::uint64_t isqrt_bitwise(std::uint64_t n);

std::uint64_t isqrt(std::uint64_t n) {
  if (n < 2UL) {
    return n;
  }
  std::uint64_t x = n;
  std::uint64_t y = cb::add(cb::div(x, 2UL), cb::rem(x, 2UL));
  while (y < x) {
    x = y;
    y = cb::div(cb::add(x, cb::div(n, x)), 2UL);
  }
  return x;
}

std::uint64_t isqrt_bitwise(std::uint64_t n) {
  std::uint64_t res = 0UL;
  std::uint64_t bit = cb::shl(1UL, 62UL);
  while (bit > n) {
    bit = cb::shr(bit, 2UL);
  }
  while (bit != 0UL) {
    if (n >= cb::add(res, bit)) {
      n = cb::sub(n, cb::add(res, bit));
      res = cb::add(cb::shr(res, 1UL), bit);
    } else {
      res = cb::shr(res, 1UL);
    }
    bit = cb::shr(bit, 2UL);
  }
  return res;
}

int main() {
  const std::array<std::uint64_t, 10> xs = std::array<std::uint64_t, 10>{0UL, 1UL, 2UL, 3UL, 15UL, 16UL, 99UL, 1000000UL, 1000000000000000000UL, std::numeric_limits<std::uint64_t>::max()};
  for (const std::uint64_t x : xs) {
    const std::uint64_t a = isqrt(x);
    const std::uint64_t b = isqrt_bitwise(x);
    cb::print("isqrt(");
    cb::print(x);
    cb::print(") = ");
    cb::println(a);
    if (a != b) {
      return 1;
    }
  }
  std::uint64_t squares = 0UL;
  for (const std::uint64_t n : cb::range(1UL, 100000UL)) {
    const std::uint64_t r = isqrt(n);
    if (cb::mul(r, r) == n) {
      squares = cb::add(squares, 1UL);
    }
  }
  cb::print("perfect squares below 100000: ");
  cb::println(squares);
  return 0;
}
