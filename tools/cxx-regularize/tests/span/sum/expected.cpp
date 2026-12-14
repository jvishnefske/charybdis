#include "charybdis.hpp"
#include <cstdio>

// Pointer-and-length helpers over C arrays: the classic C interface.
int sum(std::span<const int> a, int n) {
  int s = 0;
  for (int i = 0; i < n; ++i) {
    s += a[i];
  }
  return s;
}

void scale(std::span<int> a, int n, int k) {
  for (int i = 0; i < n; ++i) {
    a[i] = a[i] * k;
  }
}

int main() {
  int small[3] = {1, 2, 3};
  int big[8] = {5, 4, 3, 2, 1, 0, -1, -2};
  scale(small, 3, 10);
  std::printf("%d\n", sum(small, 3));
  // A prefix of the array: the length is kept, the span covers it all.
  std::printf("%d\n", sum(big, 4));
  std::printf("%d\n", sum(big, 8));
  return 0;
}
