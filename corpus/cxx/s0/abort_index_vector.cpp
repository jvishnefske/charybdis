#include "charybdis.hpp"

// An out-of-bounds index into a std::vector read through a span parameter
// aborts.

std::int32_t at(std::span<const std::int32_t> xs, std::size_t i);

std::int32_t at(std::span<const std::int32_t> xs, std::size_t i) {
  return xs[i];
}

int main() {
  std::vector<std::int32_t> v = std::vector<std::int32_t>{10, 20, 30};
  cb::println(at(v, 2UZ));
  v.pop_back();
  cb::println(at(v, 1UZ));
  cb::println(at(v, 2UZ));
  return 0;
}
