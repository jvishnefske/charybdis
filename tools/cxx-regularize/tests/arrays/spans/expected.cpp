#include "charybdis.hpp"
#include <cstdio>

// After the span pass: arrays handed to span parameters become std::array,
// and the call sites keep compiling unchanged.
int sum(std::span<const int> v, int n) {
  int s = 0;
  for (int i = 0; i < n; ++i) {
    s += v[i];
  }
  return s;
}

void negate(std::span<int> v, int n) {
  for (int i = 0; i < n; ++i) {
    v[i] = -v[i];
  }
}

static std::array<std::int32_t, 4> lookup = {10, 20, 30, 40};

int main() {
  std::array<std::int32_t, 6> data = {1, 2, 3, 4, 5, 6};
  negate(data, 3);
  std::printf("%d %d\n", sum(data, 6), sum(lookup, 4));
  std::printf("%zu\n", std::size(data));
  return 0;
}
