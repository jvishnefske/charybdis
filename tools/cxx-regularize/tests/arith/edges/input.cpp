#include <climits>
#include <cstdio>

// Values at the edges of every type, all defined: the helpers must give
// C++'s results here and abort only where C++ is undefined.
int main() {
  int max = INT_MAX;
  int min = INT_MIN;
  unsigned zero = 0;
  unsigned long ulmax = 18446744073709551615UL;
  long lmin = LONG_MIN;
  std::printf("%d %d %d\n", max - 1 + 1, min + 0, -(min + 1));
  std::printf("%u %u\n", zero - 1, -zero);
  std::printf("%lu %lu\n", ulmax + 1, ulmax * 2);
  std::printf("%ld %ld\n", lmin / 1, lmin % 3);
  std::printf("%d %u %d\n", 1 << 30, 1u << 31, (max >> 30) & 3);
  std::printf("%d %d\n", max / -1, min / 2);
  std::printf("%d\n", ~0 ^ 5 | 8);
  return 0;
}
