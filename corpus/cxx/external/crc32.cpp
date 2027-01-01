// In the style of the classic table-driven CRC-32 (IEEE 802.3, reflected polynomial). Own code.
#include "charybdis.hpp"

constexpr std::size_t TABLE = 256UZ;

std::array<std::uint32_t, TABLE> make_table();

std::uint32_t crc32_table(const std::array<std::uint32_t, TABLE>& table, std::span<const std::uint8_t> data);

std::uint32_t crc32_bitwise(std::span<const std::uint8_t> data);

std::array<std::uint32_t, TABLE> make_table() {
  std::array<std::uint32_t, TABLE> table = cb::array_repeat<std::uint32_t, TABLE>(0U);
  for (const std::size_t n : cb::range(0UZ, TABLE)) {
    std::uint32_t c = static_cast<std::uint32_t>(n);
    std::uint32_t k = 0U;
    while (k < 8U) {
      if (cb::bit_and(c, 1U) == 1U) {
        c = cb::bit_xor(3988292384U, cb::shr(c, 1U));
      } else {
        c = cb::shr(c, 1U);
      }
      k = cb::add(k, 1U);
    }
    table[n] = c;
  }
  return table;
}

std::uint32_t crc32_table(const std::array<std::uint32_t, TABLE>& table, std::span<const std::uint8_t> data) {
  std::uint32_t c = 4294967295U;
  for (const std::uint8_t b : data) {
    const std::uint32_t idx = cb::bit_and(cb::bit_xor(c, static_cast<std::uint32_t>(b)), 255U);
    c = cb::bit_xor(table[static_cast<std::size_t>(idx)], cb::shr(c, 8U));
  }
  return cb::bit_xor(c, 4294967295U);
}

std::uint32_t crc32_bitwise(std::span<const std::uint8_t> data) {
  std::uint32_t c = 4294967295U;
  for (const std::uint8_t b : data) {
    c = cb::bit_xor(c, static_cast<std::uint32_t>(b));
    std::uint32_t k = 0U;
    while (k < 8U) {
      const std::uint32_t mask = cb::wrapping_neg(cb::bit_and(c, 1U));
      c = cb::bit_xor(cb::shr(c, 1U), cb::bit_and(3988292384U, mask));
      k = cb::add(k, 1U);
    }
  }
  return cb::bit_not(c);
}

int main() {
  const std::array<std::uint32_t, TABLE> table = make_table();
  const std::array<std::uint8_t, 9> digits = std::array<std::uint8_t, 9>{std::uint8_t{49}, std::uint8_t{50}, std::uint8_t{51}, std::uint8_t{52}, std::uint8_t{53}, std::uint8_t{54}, std::uint8_t{55}, std::uint8_t{56}, std::uint8_t{57}};
  const std::array<std::uint8_t, 3> abc = std::array<std::uint8_t, 3>{std::uint8_t{97}, std::uint8_t{98}, std::uint8_t{99}};
  cb::print("table[1] = ");
  cb::println(table[1UZ]);
  cb::print("table[255] = ");
  cb::println(table[255UZ]);
  const std::uint32_t t1 = crc32_table(table, digits);
  const std::uint32_t b1 = crc32_bitwise(digits);
  cb::print("crc32(\"123456789\") = ");
  cb::print(t1);
  cb::print(" / ");
  cb::println(b1);
  const std::uint32_t t2 = crc32_table(table, abc);
  const std::uint32_t b2 = crc32_bitwise(abc);
  cb::print("crc32(\"abc\") = ");
  cb::print(t2);
  cb::print(" / ");
  cb::println(b2);
  if (t1 != b1 || t2 != b2) {
    return 1;
  }
  if (t1 != 3421780262U) {
    return 2;
  }
  return 0;
}
