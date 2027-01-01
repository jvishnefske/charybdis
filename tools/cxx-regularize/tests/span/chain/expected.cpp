#include "charybdis.hpp"
#include <cstdio>

// Helpers that pass their pointer on: the parameters become spans together
// (a fixpoint over the program), including through a recursive call and a
// prototype declared before use.
int maxOf(std::span<const int> v, int lo, int hi);

int maxOf(std::span<const int> v, int lo, int hi) {
  if (hi - lo == 1) {
    return v[lo];
  }
  int mid = lo + (hi - lo) / 2;
  int a = maxOf(v, lo, mid);
  int b = maxOf(v, mid, hi);
  return a > b ? a : b;
}

int range(std::span<int> v, int n) {
  int lo = v[0];
  for (int i = 1; i < n; ++i) {
    if (v[i] < lo) {
      lo = v[i];
    }
  }
  return maxOf(v, 0, n) - lo;
}

struct Samples {
  int count;
  int data[5];
};

int main() {
  Samples s = {5, {3, 9, -4, 7, 1}};
  std::printf("max %d range %d\n", maxOf(s.data, 0, s.count), range(s.data, s.count));
  return 0;
}
