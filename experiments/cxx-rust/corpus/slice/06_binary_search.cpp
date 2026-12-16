#include "slice_rt.hpp"

std::int32_t bin_search(const std::vector<std::int32_t>& a, std::int32_t target) {
  std::size_t lo = 0;
  std::size_t hi = a.size();
  while (lo < hi) {
    const std::size_t mid = lo + ((hi - lo) / 2);
    const std::int32_t v = a[mid];
    if (v == target) {
      return static_cast<std::int32_t>(mid);
    } else {
      if (v < target) {
        lo = mid + 1;
      } else {
        hi = mid;
      }
    }
  }
  return -1;
}

int main() {
  const std::vector<std::int32_t> sorted = std::vector<std::int32_t>{2, 5, 9, 14, 21, 33, 47, 60};
  const std::int32_t r1 = bin_search(sorted, 21);
  const std::int32_t r2 = bin_search(sorted, 15);
  const std::int32_t r3 = bin_search(sorted, 60);
  slice_rt::println(r1 * 100 + r2 * 10 + r3);
  return 0;
}
