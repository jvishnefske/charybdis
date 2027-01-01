#include "charybdis.hpp"

// Arithmetic on narrow and unsigned types. Plain C++ promotes std::int8_t,
// std::uint8_t, std::int16_t and std::uint16_t operands to int; the helpers
// compute in the operand type, as Rust does, so every result here has the
// operand's type and prints as such.

int main() {
  const std::uint8_t a = std::uint8_t{200};
  const std::uint8_t b = std::uint8_t{55};
  cb::println(cb::add(a, b));
  cb::println(cb::sub(a, b));
  cb::println(cb::div(a, b));
  cb::println(cb::rem(a, b));
  cb::println(cb::mul(std::uint8_t{15}, std::uint8_t{17}));
  const std::int8_t c = std::int8_t{-100};
  const std::int8_t d = std::int8_t{27};
  cb::println(cb::sub(c, d));
  cb::println(cb::add(c, d));
  cb::println(cb::div(c, d));
  cb::println(cb::rem(c, d));
  cb::println(cb::neg(c));
  cb::println(cb::mul(std::int8_t{-8}, std::int8_t{16}));
  const std::uint16_t e = std::uint16_t{65000};
  cb::println(cb::add(e, std::uint16_t{535}));
  cb::println(cb::mul(std::uint16_t{255}, std::uint16_t{257}));
  cb::println(cb::div(e, std::uint16_t{7}));
  const std::int16_t f = std::int16_t{-32000};
  cb::println(cb::sub(f, std::int16_t{768}));
  cb::println(cb::rem(f, std::int16_t{-7}));
  const std::uint32_t g = 4000000000U;
  cb::println(cb::add(g, 294967295U));
  cb::println(cb::sub(g, 4000000000U));
  cb::println(cb::div(g, 3U));
  cb::println(cb::rem(g, 7U));
  const std::uint64_t h = 18000000000000000000UL;
  cb::println(cb::add(h, 446744073709551615UL));
  cb::println(cb::div(h, 1000000007UL));
  const std::size_t n = 10UZ;
  cb::println(cb::mul(n, n));
  cb::println(cb::sub(n, 10UZ));
  std::uint8_t total = std::uint8_t{0};
  for (const std::uint8_t i : cb::range(std::uint8_t{0}, std::uint8_t{22})) {
    total = cb::add(total, i);
  }
  cb::println(total);
  return 0;
}
