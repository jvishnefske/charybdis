#include "charybdis.hpp"
#include <cstdio>
#include <vector>

// Implicit conversions on initialisation, assignment, return and argument
// passing, including the narrowing ones C++ defines modulo 2^N.
short clamp16(long v) {
  if (v > 32767) {
    return 32767;
  }
  if (v < -32768) {
    return -32768;
  }
  return static_cast<std::int16_t>(v);
}

unsigned char byte_of(int v) { return static_cast<std::uint8_t>(v); }

long sum(const std::vector<int> &xs) {
  long s = 0;
  for (int i = 0; i < 3; i = i + 1) {
    s = s + static_cast<std::int64_t>(xs[static_cast<std::size_t>(i)]);
  }
  return s;
}

int main() {
  std::vector<int> xs = {100000, -5, 7};
  long total = sum(xs);
  int narrowed = static_cast<std::int32_t>(5000000000L);
  unsigned from_negative = static_cast<std::uint32_t>(-2);
  int from_unsigned = static_cast<std::int32_t>(4294967295u);
  unsigned char c = static_cast<std::uint8_t>(300);
  std::printf("%ld %d %u %d %d\n", total, narrowed, from_negative, from_unsigned, static_cast<std::int32_t>(c));
  std::printf("%d %d %d\n", static_cast<std::int32_t>(clamp16(100000)), static_cast<std::int32_t>(clamp16(-7)), static_cast<std::int32_t>(byte_of(-1)));
  return 0;
}
