#include "charybdis.hpp"
#include <cstdint>
#include <cstdio>

// Narrow operands: C++ promotes them to int before the operator, so
// 200 * 200 is 40000 (not 64), ~0 on a uint8_t is -1, and the result is
// only narrowed by the assignment.
struct Pixel {
  std::uint8_t r;
  std::uint8_t g;
  std::uint8_t b;
};

int luma(Pixel p) { return cb::div(cb::add(cb::add(cb::mul(static_cast<std::int32_t>(p.r), 299), cb::mul(static_cast<std::int32_t>(p.g), 587)), cb::mul(static_cast<std::int32_t>(p.b), 114)), 1000); }

std::uint8_t blend(std::uint8_t a, std::uint8_t b) { return cb::div(cb::add(static_cast<std::int32_t>(a), static_cast<std::int32_t>(b)), 2); }

int main() {
  std::uint8_t x = 200;
  std::uint8_t y = 200;
  int product = cb::mul(static_cast<std::int32_t>(x), static_cast<std::int32_t>(y));
  std::uint8_t wrapped = cb::mul(static_cast<std::int32_t>(x), static_cast<std::int32_t>(y));
  std::int16_t s = -32768;
  int negated = cb::neg(static_cast<std::int32_t>(s));
  int inverted = cb::bit_not(static_cast<std::int32_t>(x));
  std::uint16_t big = 65535;
  int sum = cb::add(static_cast<std::int32_t>(big), static_cast<std::int32_t>(big));
  std::int8_t small = -128;
  int halved = cb::div(static_cast<std::int32_t>(small), 2);
  Pixel p = {255, 128, 0};
  std::printf("%d %d %d %d %d %d %d\n", product, wrapped, negated, inverted, sum, halved, luma(p));
  std::printf("%d %d\n", blend(255, 254), blend(0, 1));
  return 0;
}
