#include "slice_rt.hpp"

std::int32_t dot4(const std::array<std::int32_t, 4>& a, const std::array<std::int32_t, 4>& b) {
  std::int32_t acc = 0;
  for (std::size_t i = 0; i < 4; ++i) {
    acc = acc + (a[i] * b[i]);
  }
  return acc;
}

int main() {
  const std::array<std::int32_t, 4> x = std::array<std::int32_t, 4>{1, 2, 3, 4};
  const std::array<std::int32_t, 4> y = std::array<std::int32_t, 4>{10, 20, 30, 40};
  slice_rt::println(dot4(x, y));
  return 0;
}
