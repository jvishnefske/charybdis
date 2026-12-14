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

int luma(Pixel p) { return (p.r * 299 + p.g * 587 + p.b * 114) / 1000; }

std::uint8_t blend(std::uint8_t a, std::uint8_t b) { return (a + b) / 2; }

int main() {
  std::uint8_t x = 200;
  std::uint8_t y = 200;
  int product = x * y;
  std::uint8_t wrapped = x * y;
  std::int16_t s = -32768;
  int negated = -s;
  int inverted = ~x;
  std::uint16_t big = 65535;
  int sum = big + big;
  std::int8_t small = -128;
  int halved = small / 2;
  Pixel p = {255, 128, 0};
  std::printf("%d %d %d %d %d %d %d\n", product, wrapped, negated, inverted, sum, halved, luma(p));
  std::printf("%d %d\n", blend(255, 254), blend(0, 1));
  return 0;
}
