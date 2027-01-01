#include "charybdis.hpp"

// Conversions: static_cast is Rust's `as` (modulo 2^N, sign extension when
// widening a signed value); cb::narrow checks that the value fits.

enum class Level : std::int32_t { Low = 1, Mid = 5, High = 100 };

int main() {
  const std::int32_t big = 300;
  const std::int32_t neg = -1;
  const std::int64_t huge = 1099511627777L;
  cb::println(static_cast<std::uint8_t>(big));
  cb::println(static_cast<std::int8_t>(big));
  cb::println(static_cast<std::uint8_t>(neg));
  cb::println(static_cast<std::uint32_t>(neg));
  cb::println(static_cast<std::uint64_t>(neg));
  cb::println(static_cast<std::int64_t>(neg));
  cb::println(static_cast<std::int32_t>(huge));
  cb::println(static_cast<std::uint16_t>(huge));
  cb::println(static_cast<std::int64_t>(4294967295U));
  cb::println(static_cast<std::int32_t>(4294967295U));
  cb::println(static_cast<std::int16_t>(std::uint16_t{40000}));
  cb::println(static_cast<std::size_t>(neg));
  cb::println(static_cast<std::uint64_t>(12UZ));
  cb::println(static_cast<std::size_t>(77UL));
  cb::println(static_cast<std::int8_t>(std::uint8_t{128}));
  cb::println(static_cast<std::int32_t>(std::int8_t{-128}));
  cb::println(static_cast<std::uint32_t>(std::int8_t{-128}));
  cb::println(static_cast<std::int32_t>(Level::Low));
  cb::println(static_cast<std::int32_t>(Level::Mid));
  cb::println(static_cast<std::int64_t>(Level::High));
  cb::println(static_cast<std::uint8_t>(Level::High));
  cb::println(cb::narrow<std::uint8_t>(255));
  cb::println(cb::narrow<std::int8_t>(-128));
  cb::println(cb::narrow<std::int32_t>(-2147483648L));
  cb::println(cb::narrow<std::uint32_t>(4294967295UL));
  cb::println(cb::narrow<std::size_t>(42));
  cb::println(cb::narrow<std::int64_t>(18UZ));
  cb::println(cb::narrow<std::uint16_t>(std::uint8_t{9}));
  std::uint64_t sum = 0UL;
  for (const std::int32_t i : cb::range(-3, 4)) {
    sum = cb::wrapping_add(sum, static_cast<std::uint64_t>(i));
  }
  cb::println(sum);
  return 0;
}
