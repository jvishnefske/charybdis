#include "charybdis.hpp"

// for over cb::range: ascending half-open ranges, empty ranges (a >= b),
// several index types, nested loops, break and continue.

int main() {
  for (const std::int32_t i : cb::range(0, 5)) {
    cb::print(i);
    cb::print(" ");
  }
  cb::println("");
  for (const std::int32_t i : cb::range(-3, 2)) {
    cb::print(i);
    cb::print(" ");
  }
  cb::println("");
  std::int32_t empty_runs = 0;
  for (const std::int32_t i : cb::range(5, 5)) {
    empty_runs = cb::add(empty_runs, i);
  }
  for (const std::int32_t i : cb::range(9, 2)) {
    empty_runs = cb::add(empty_runs, i);
  }
  cb::println(empty_runs);
  std::uint64_t total = 0UL;
  for (const std::uint64_t i : cb::range(1UL, 101UL)) {
    total = cb::add(total, i);
  }
  cb::println(total);
  std::size_t triangle = 0UZ;
  for (const std::size_t i : cb::range(0UZ, 6UZ)) {
    for (const std::size_t j : cb::range(0UZ, i)) {
      triangle = cb::add(triangle, j);
    }
  }
  cb::println(triangle);
  for (const std::uint8_t i : cb::range(std::uint8_t{250}, std::uint8_t{255})) {
    cb::print(i);
    cb::print(" ");
  }
  cb::println("");
  for (const std::int64_t i : cb::range(0L, 100L)) {
    if (cb::rem(i, 7L) != 3L) {
      continue;
    }
    if (i > 40L) {
      break;
    }
    cb::print(i);
    cb::print(" ");
  }
  cb::println("");
  const std::int32_t lo = 2;
  const std::int32_t hi = 6;
  std::int32_t product = 1;
  for (const std::int32_t k : cb::range(lo, hi)) {
    product = cb::mul(product, k);
  }
  cb::println(product);
  return 0;
}
