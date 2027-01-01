// In the style of the classic FNV-1a hash (Fowler, Noll, Vo). Own code.
#include "charybdis.hpp"

std::uint32_t fnv1a32(std::span<const std::uint8_t> data);

std::uint64_t fnv1a64(std::span<const std::uint8_t> data);

std::uint32_t fnv1a32(std::span<const std::uint8_t> data) {
  std::uint32_t h = 2166136261U;
  for (const std::uint8_t b : data) {
    h = cb::bit_xor(h, static_cast<std::uint32_t>(b));
    h = cb::wrapping_mul(h, 16777619U);
  }
  return h;
}

std::uint64_t fnv1a64(std::span<const std::uint8_t> data) {
  std::uint64_t h = 14695981039346656037UL;
  for (const std::uint8_t b : data) {
    h = cb::bit_xor(h, static_cast<std::uint64_t>(b));
    h = cb::wrapping_mul(h, 1099511628211UL);
  }
  return h;
}

int main() {
  const std::array<std::uint8_t, 1> a = std::array<std::uint8_t, 1>{std::uint8_t{97}};
  const std::array<std::uint8_t, 6> foobar = std::array<std::uint8_t, 6>{std::uint8_t{102}, std::uint8_t{111}, std::uint8_t{111}, std::uint8_t{98}, std::uint8_t{97}, std::uint8_t{114}};
  const std::vector<std::uint8_t> empty = std::vector<std::uint8_t>{};
  cb::print("fnv1a32(\"\") = ");
  cb::println(fnv1a32(empty));
  cb::print("fnv1a32(\"a\") = ");
  cb::println(fnv1a32(a));
  cb::print("fnv1a32(\"foobar\") = ");
  cb::println(fnv1a32(foobar));
  cb::print("fnv1a64(\"a\") = ");
  cb::println(fnv1a64(a));
  cb::print("fnv1a64(\"foobar\") = ");
  cb::println(fnv1a64(foobar));
  const std::uint32_t check = fnv1a32(a);
  if (check != 3826002220U) {
    return 1;
  }
  return 0;
}
