#include "slice_rt.hpp"

struct Stats {
  std::int32_t sum;
  std::int32_t max_val;
};

Stats compute_stats(const std::vector<std::int32_t>& xs) {
  std::int32_t s = 0;
  std::int32_t m = 0;
  for (std::size_t i = 0; i < xs.size(); ++i) {
    const std::int32_t v = xs[i];
    s = s + v;
    if (i == 0 || v > m) {
      m = v;
    }
  }
  return Stats{.sum = s, .max_val = m};
}

int main() {
  std::vector<std::int32_t> v = std::vector<std::int32_t>{4, 9, 2, 15, 7};
  v.push_back(11);
  const Stats st = compute_stats(v);
  slice_rt::println(st.sum * 100 + st.max_val);
  return 0;
}
