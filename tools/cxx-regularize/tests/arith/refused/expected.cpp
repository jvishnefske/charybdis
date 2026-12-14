#include "charybdis.hpp"
#include <cstdio>

#define SQUARE(x) ((x) * (x))

// What arith leaves alone: long long, dependent arithmetic in templates
// (T = signed char computes in int), compound assignments and increments
// (the incdec pass's), arithmetic inside a macro argument, constant
// expressions, unevaluated operands.
template <typename T> T twice(T a) { return a + a; }

long long cube(long long x) { return x * x * x; }

int main() {
  int n = 6;
  n += 2;
  ++n;
  int sq = SQUARE(n + 1);
  int arr[2 + 1] = {1, 2, 3};
  switch (n) {
  case 4 + 5:
    std::printf("nine\n");
    break;
  default:
    break;
  }
  std::printf("%d %d %lld %d %zu %d\n", twice(n), twice<signed char>(100), cube(3), sq, sizeof(n * 2), arr[2]);
  return 0;
}
