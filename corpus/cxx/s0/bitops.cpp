#include "charybdis.hpp"

// Bitwise helpers and shifts: narrow types stay narrow (no promotion),
// left shifts drop the bits shifted out, right shifts of negative values are
// arithmetic, and the shift amount may have any integer type.

int main() {
  cb::println(cb::bit_and(12, 10));
  cb::println(cb::bit_or(12, 10));
  cb::println(cb::bit_xor(12, 10));
  cb::println(cb::bit_not(0));
  cb::println(cb::bit_not(5));
  cb::println(cb::bit_not(std::uint8_t{0}));
  cb::println(cb::bit_not(std::uint8_t{15}));
  cb::println(cb::bit_not(std::uint16_t{1}));
  cb::println(cb::bit_not(0U));
  cb::println(cb::bit_not(std::int8_t{127}));
  cb::println(cb::bit_and(std::int16_t{-1}, std::int16_t{255}));
  cb::println(cb::bit_xor(0UL, std::numeric_limits<std::uint64_t>::max()));
  cb::println(cb::shl(1, 31));
  cb::println(cb::shl(-1, 4));
  cb::println(cb::shl(std::uint8_t{1}, 7));
  cb::println(cb::shl(std::uint8_t{255}, 4));
  cb::println(cb::shl(std::int8_t{-1}, 7));
  cb::println(cb::shl(std::int8_t{3}, 6));
  cb::println(cb::shl(std::uint16_t{65535}, 8));
  cb::println(cb::shl(1L, 62));
  cb::println(cb::shl(1UL, 63));
  cb::println(cb::shl(5U, 3UZ));
  cb::println(cb::shl(5U, std::uint8_t{2}));
  cb::println(cb::shr(-16, 2));
  cb::println(cb::shr(-1, 31));
  cb::println(cb::shr(std::int8_t{-128}, 7));
  cb::println(cb::shr(std::uint8_t{128}, 7));
  cb::println(cb::shr(4294967295U, 31));
  cb::println(cb::shr(std::numeric_limits<std::int64_t>::min(), 63));
  cb::println(cb::shr(std::numeric_limits<std::uint64_t>::max(), 1L));
  std::uint32_t bits = 0U;
  for (const std::uint32_t i : cb::range(0U, 32U)) {
    if (cb::rem(i, 3U) == 0U) {
      bits = cb::bit_or(bits, cb::shl(1U, i));
    }
  }
  cb::println(bits);
  return 0;
}
