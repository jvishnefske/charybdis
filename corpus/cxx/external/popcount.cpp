// In the style of the classic bit-counting exercises (naive shift loop, Kernighan, SWAR). Own code.
#include "charybdis.hpp"

std::uint32_t pop_naive(std::uint32_t x);

std::uint32_t pop_kernighan(std::uint32_t x);

std::uint32_t pop_swar(std::uint32_t x);

std::uint32_t pop_naive(std::uint32_t x) {
  std::uint32_t n = 0U;
  while (x != 0U) {
    n = cb::add(n, cb::bit_and(x, 1U));
    x = cb::shr(x, 1U);
  }
  return n;
}

std::uint32_t pop_kernighan(std::uint32_t x) {
  std::uint32_t n = 0U;
  while (x != 0U) {
    x = cb::bit_and(x, cb::sub(x, 1U));
    n = cb::add(n, 1U);
  }
  return n;
}

std::uint32_t pop_swar(std::uint32_t x) {
  x = cb::sub(x, cb::bit_and(cb::shr(x, 1U), 1431655765U));
  x = cb::add(cb::bit_and(x, 858993459U), cb::bit_and(cb::shr(x, 2U), 858993459U));
  x = cb::bit_and(cb::add(x, cb::shr(x, 4U)), 252645135U);
  return cb::shr(cb::wrapping_mul(x, 16843009U), 24U);
}

int main() {
  const std::array<std::uint32_t, 7> xs = std::array<std::uint32_t, 7>{0U, 1U, 7U, 255U, 2863311530U, 4294967295U, 3735928559U};
  std::uint32_t total = 0U;
  for (const std::uint32_t x : xs) {
    const std::uint32_t a = pop_naive(x);
    const std::uint32_t b = pop_kernighan(x);
    const std::uint32_t c = pop_swar(x);
    cb::print(x);
    cb::print(": ");
    cb::print(a);
    cb::print(" ");
    cb::print(b);
    cb::print(" ");
    cb::println(c);
    if (a != b || b != c) {
      return 99;
    }
    total = cb::add(total, a);
  }
  std::uint32_t sum = 0U;
  for (const std::uint32_t i : cb::range(0U, 65536U)) {
    sum = cb::add(sum, pop_kernighan(i));
  }
  cb::print("bits set in 0..65535: ");
  cb::println(sum);
  cb::print("total: ");
  cb::println(total);
  return cb::narrow<std::int32_t>(cb::rem(total, 64U));
}
