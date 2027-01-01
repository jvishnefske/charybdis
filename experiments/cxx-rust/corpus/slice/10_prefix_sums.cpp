#include "slice_rt.hpp"

void prefix_in_place(std::vector<std::int32_t>& a) {
  std::int32_t run = 0;
  for (std::size_t i = 0; i < a.size(); ++i) {
    run = run + a[i];
    a[i] = run;
  }
}

std::int32_t range_sum(const std::vector<std::int32_t>& p, std::size_t l, std::size_t r) {
  if (l == 0) {
    return p[r];
  }
  return p[r] - p[l - 1];
}

int main() {
  std::vector<std::int32_t> a = std::vector<std::int32_t>{3, 1, 4, 1, 5, 9, 2, 6};
  prefix_in_place(a);
  const std::int32_t s1 = range_sum(a, 0, 7);
  const std::int32_t s2 = range_sum(a, 2, 5);
  slice_rt::println(s1 * 100 + s2);
  return 0;
}
