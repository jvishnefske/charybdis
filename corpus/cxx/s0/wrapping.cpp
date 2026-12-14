#include "charybdis.hpp"

// The wrapping helpers on every width: they wrap where cb::add and friends
// would abort, and they stay in the operand type (no promotion to int).

int main() {
  cb::println(cb::wrapping_add(std::uint8_t{250}, std::uint8_t{10}));
  cb::println(cb::wrapping_sub(std::uint8_t{3}, std::uint8_t{5}));
  cb::println(cb::wrapping_mul(std::uint8_t{16}, std::uint8_t{17}));
  cb::println(cb::wrapping_neg(std::uint8_t{1}));
  cb::println(cb::wrapping_add(std::numeric_limits<std::int8_t>::max(), std::int8_t{1}));
  cb::println(cb::wrapping_sub(std::numeric_limits<std::int8_t>::min(), std::int8_t{1}));
  cb::println(cb::wrapping_neg(std::numeric_limits<std::int8_t>::min()));
  cb::println(cb::wrapping_mul(std::int8_t{-128}, std::int8_t{-1}));
  cb::println(cb::wrapping_mul(std::uint16_t{65535}, std::uint16_t{65535}));
  cb::println(cb::wrapping_add(std::int16_t{32767}, std::int16_t{32767}));
  cb::println(cb::wrapping_add(std::numeric_limits<std::int32_t>::max(), 1));
  cb::println(cb::wrapping_mul(65536, 65536));
  cb::println(cb::wrapping_mul(123456789, 987654321));
  cb::println(cb::wrapping_neg(std::numeric_limits<std::int32_t>::min()));
  cb::println(cb::wrapping_sub(0U, 1U));
  cb::println(cb::wrapping_mul(4294967295U, 4294967295U));
  cb::println(cb::wrapping_neg(7U));
  cb::println(cb::wrapping_add(std::numeric_limits<std::int64_t>::max(), 2L));
  cb::println(cb::wrapping_mul(6364136223846793005UL, 1442695040888963407UL));
  cb::println(cb::wrapping_sub(0UZ, 1UZ));
  cb::println(cb::wrapping_neg(-5L));
  std::uint32_t h = 2166136261U;
  for (const std::uint32_t i : cb::range(0U, 10U)) {
    h = cb::bit_xor(h, i);
    h = cb::wrapping_mul(h, 16777619U);
  }
  cb::println(h);
  return 0;
}
