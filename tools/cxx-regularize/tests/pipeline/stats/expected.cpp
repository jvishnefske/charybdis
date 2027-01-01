#include "charybdis.hpp"

// A checksum over a small table, in the types ordinary code uses.
std::uint32_t checksum(std::span<const std::uint8_t> data, std::uint64_t n) {
  std::uint32_t sum = 0;
  for (const std::uint64_t i : cb::range(0UL, n)) {
    sum = cb::wrapping_add(cb::wrapping_mul(sum, 31U), static_cast<std::uint32_t>(data[i]));
  }
  return sum;
}

std::int64_t scale(std::int32_t x, std::int16_t factor) { return cb::mul(static_cast<std::int64_t>(x), static_cast<std::int64_t>(factor)); }

int main() {
  std::array<std::uint8_t, 5> table = {1, 2, 3, 250, 251};
  const std::uint16_t width = 640;
  const std::int8_t delta = -3;
  std::int32_t total = 0;
  for (const std::int32_t i : cb::range(0, 5)) {
    total = cb::add(total, cb::add(static_cast<std::int32_t>(table[static_cast<std::size_t>(i)]), static_cast<std::int32_t>(delta)));
  }
  std::printf("%u %ld %d %u\n", checksum(table, 5), scale(total, 7), total, static_cast<std::uint32_t>(width));
  return total > 0 ? 0 : 1;
}
