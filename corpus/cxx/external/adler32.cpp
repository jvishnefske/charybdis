// In the style of the classic Adler-32 checksum (Mark Adler, zlib). Own code.
#include "charybdis.hpp"

std::uint32_t adler32(std::span<const std::uint8_t> data);

std::uint32_t adler32(std::span<const std::uint8_t> data) {
  std::uint32_t a = 1U;
  std::uint32_t b = 0U;
  for (const std::uint8_t byte : data) {
    a = cb::rem(cb::add(a, static_cast<std::uint32_t>(byte)), 65521U);
    b = cb::rem(cb::add(b, a), 65521U);
  }
  return cb::bit_or(cb::shl(b, 16U), a);
}

int main() {
  const std::array<std::uint8_t, 9> wikipedia = std::array<std::uint8_t, 9>{std::uint8_t{87}, std::uint8_t{105}, std::uint8_t{107}, std::uint8_t{105}, std::uint8_t{112}, std::uint8_t{101}, std::uint8_t{100}, std::uint8_t{105}, std::uint8_t{97}};
  const std::vector<std::uint8_t> ffs = std::vector<std::uint8_t>(5000UZ, std::uint8_t{255});
  const std::vector<std::uint8_t> empty = std::vector<std::uint8_t>{};
  cb::print("adler32(\"\") = ");
  cb::println(adler32(empty));
  cb::print("adler32(\"Wikipedia\") = ");
  cb::println(adler32(wikipedia));
  cb::print("adler32(5000 x 0xff) = ");
  cb::println(adler32(ffs));
  const std::uint32_t w = adler32(wikipedia);
  if (w == 300286872U) {
    return 0;
  }
  return 1;
}
