#include "charybdis.hpp"

// Division by zero aborts.

std::int32_t average(std::span<const std::int32_t> xs);

std::int32_t average(std::span<const std::int32_t> xs) {
  std::int32_t s = 0;
  for (const std::int32_t x : xs) {
    s = cb::add(s, x);
  }
  return cb::div(s, cb::narrow<std::int32_t>(xs.size()));
}

int main() {
  const std::vector<std::int32_t> some = std::vector<std::int32_t>{3, 4, 8};
  cb::println(average(some));
  const std::vector<std::int32_t> none = std::vector<std::int32_t>{};
  cb::println(average(none));
  return 0;
}
