#include "charybdis.hpp"

// subspan past the end of a span aborts (Rust: range start index out of
// range for slice).

std::int32_t sum_from(std::span<const std::int32_t> xs, std::size_t from);

std::int32_t sum_from(std::span<const std::int32_t> xs, std::size_t from) {
  std::int32_t s = 0;
  for (const std::int32_t x : xs.subspan(from)) {
    s = cb::add(s, x);
  }
  return s;
}

int main() {
  const std::array<std::int32_t, 3> a = std::array<std::int32_t, 3>{1, 2, 3};
  cb::println(sum_from(a, 0UZ));
  cb::println(sum_from(a, 3UZ));
  cb::println(sum_from(a, 4UZ));
  return 0;
}
