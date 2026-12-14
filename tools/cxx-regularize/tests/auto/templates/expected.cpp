#include "charybdis.hpp"
#include <cstdio>
#include <vector>

// Inside a template, an auto that does not depend on the parameter is
// spelled; one that does stays.
template <class T> T sum_all(const std::vector<T> &v) {
  auto n = v.size();
  T acc{};
  for (std::uint64_t i = 0UL; i < n; ++i) {
    auto x = v[i];
    acc += x;
  }
  return acc;
}

template <class T> struct Box {
  T value;
  auto get() const { return value; }
  auto twice() const { return 2; }
};

int main() {
  std::vector<int> a = {1, 2, 3, 4};
  std::vector<long> b = {10, 20, 30};
  Box<int> box{7};
  std::int32_t s1 = sum_all(a);
  std::int64_t s2 = sum_all(b);
  std::int32_t g = box.get();
  std::printf("%d %ld %d %d\n", s1, s2, g, box.twice());
  return 0;
}
