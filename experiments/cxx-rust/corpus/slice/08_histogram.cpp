#include "slice_rt.hpp"

std::array<std::int32_t, 8> build_hist(const std::vector<std::int32_t>& xs) {
  std::array<std::int32_t, 8> h = std::array<std::int32_t, 8>{0, 0, 0, 0, 0, 0, 0, 0};
  for (std::size_t i = 0; i < xs.size(); ++i) {
    const std::size_t bucket = static_cast<std::size_t>(xs[i] % 8);
    h[bucket] = h[bucket] + 1;
  }
  return h;
}

int main() {
  std::vector<std::int32_t> vals = std::vector<std::int32_t>{};
  for (std::size_t i = 0; i < 20; ++i) {
    vals.push_back(static_cast<std::int32_t>(i * 3 + 1));
  }
  const std::array<std::int32_t, 8> h = build_hist(vals);
  std::int32_t sum = 0;
  for (std::size_t i = 0; i < 8; ++i) {
    sum = sum + h[i] * static_cast<std::int32_t>(i + 1);
  }
  slice_rt::println(sum);
  return 0;
}
