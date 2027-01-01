#include "charybdis.hpp"
#include <cstdio>

// A checksum over a small table, in the types ordinary code uses.
std::uint32_t checksum(const std::uint8_t *data, std::uint64_t n) {
  std::uint32_t sum = 0;
  for (std::uint64_t i = 0; i < n; ++i) {
    sum = sum * 31 + data[i];
  }
  return sum;
}

std::int64_t scale(std::int32_t x, std::int16_t factor) { return static_cast<std::int64_t>(x) * factor; }

int main() {
  std::uint8_t table[5] = {1, 2, 3, 250, 251};
  std::uint16_t width = 640;
  std::int8_t delta = -3;
  std::int32_t total = 0;
  for (std::int32_t i = 0; i < 5; ++i) {
    total += table[i] + delta;
  }
  std::printf("%u %ld %d %u\n", checksum(table, 5), scale(total, 7), total, static_cast<std::uint32_t>(width));
  return total > 0 ? 0 : 1;
}
