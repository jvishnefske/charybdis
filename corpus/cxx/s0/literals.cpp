#include "charybdis.hpp"

// Integer literals of every type of the subset, with their edge values.

void line(std::string_view label);

void line(std::string_view label) {
  cb::print(label);
  cb::print(": ");
}

int main() {
  const std::int8_t i8_lo = std::numeric_limits<std::int8_t>::min();
  const std::int8_t i8_hi = std::numeric_limits<std::int8_t>::max();
  const std::int8_t i8_v = std::int8_t{-7};
  const std::int16_t i16_lo = std::numeric_limits<std::int16_t>::min();
  const std::int16_t i16_hi = std::numeric_limits<std::int16_t>::max();
  const std::int16_t i16_v = std::int16_t{-300};
  const std::int32_t i32_lo = std::numeric_limits<std::int32_t>::min();
  const std::int32_t i32_hi = std::numeric_limits<std::int32_t>::max();
  const std::int32_t i32_v = -5;
  const std::int64_t i64_lo = std::numeric_limits<std::int64_t>::min();
  const std::int64_t i64_hi = std::numeric_limits<std::int64_t>::max();
  const std::int64_t i64_v = -5000000000L;
  const std::uint8_t u8_hi = std::numeric_limits<std::uint8_t>::max();
  const std::uint8_t u8_v = std::uint8_t{200};
  const std::uint16_t u16_hi = std::numeric_limits<std::uint16_t>::max();
  const std::uint16_t u16_v = std::uint16_t{40000};
  const std::uint32_t u32_hi = std::numeric_limits<std::uint32_t>::max();
  const std::uint32_t u32_v = 3000000000U;
  const std::uint64_t u64_hi = std::numeric_limits<std::uint64_t>::max();
  const std::uint64_t u64_v = 10000000000000000000UL;
  const std::size_t usize_hi = std::numeric_limits<std::size_t>::max();
  const std::size_t usize_v = 12UZ;
  line("i8");
  cb::print(i8_lo);
  cb::print(" ");
  cb::print(i8_v);
  cb::print(" ");
  cb::println(i8_hi);
  line("i16");
  cb::print(i16_lo);
  cb::print(" ");
  cb::print(i16_v);
  cb::print(" ");
  cb::println(i16_hi);
  line("i32");
  cb::print(i32_lo);
  cb::print(" ");
  cb::print(i32_v);
  cb::print(" ");
  cb::println(i32_hi);
  line("i64");
  cb::print(i64_lo);
  cb::print(" ");
  cb::print(i64_v);
  cb::print(" ");
  cb::println(i64_hi);
  line("u8");
  cb::print(std::uint8_t{0});
  cb::print(" ");
  cb::print(u8_v);
  cb::print(" ");
  cb::println(u8_hi);
  line("u16");
  cb::print(std::uint16_t{0});
  cb::print(" ");
  cb::print(u16_v);
  cb::print(" ");
  cb::println(u16_hi);
  line("u32");
  cb::print(0U);
  cb::print(" ");
  cb::print(u32_v);
  cb::print(" ");
  cb::println(u32_hi);
  line("u64");
  cb::print(0UL);
  cb::print(" ");
  cb::print(u64_v);
  cb::print(" ");
  cb::println(u64_hi);
  line("usize");
  cb::print(0UZ);
  cb::print(" ");
  cb::print(usize_v);
  cb::print(" ");
  cb::println(usize_hi);
  line("zero");
  cb::print(0);
  cb::print(" ");
  cb::println(0L);
  line("neg");
  cb::print(-1);
  cb::print(" ");
  cb::println(-1L);
  return 0;
}
