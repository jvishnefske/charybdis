#include "charybdis.hpp"
#include <climits>
#include <cstdio>

// Values at the edges of every type, all defined: the helpers must give
// C++'s results here and abort only where C++ is undefined.
int main() {
  int max = INT_MAX;
  int min = std::numeric_limits<std::int32_t>::min();
  unsigned zero = 0;
  unsigned long ulmax = 18446744073709551615UL;
  long lmin = std::numeric_limits<std::int64_t>::min();
  std::printf("%d %d %d\n", cb::add(cb::sub(max, 1), 1), cb::add(min, 0), cb::neg(cb::add(min, 1)));
  std::printf("%u %u\n", cb::wrapping_sub(zero, 1U), cb::wrapping_neg(zero));
  std::printf("%lu %lu\n", cb::wrapping_add(ulmax, 1UL), cb::wrapping_mul(ulmax, 2UL));
  std::printf("%ld %ld\n", cb::div(lmin, 1L), cb::rem(lmin, 3L));
  std::printf("%d %u %d\n", cb::shl(1, 30), cb::shl(1u, 31), cb::bit_and(cb::shr(max, 30), 3));
  std::printf("%d %d\n", cb::div(max, -1), cb::div(min, 2));
  std::printf("%d\n", cb::bit_or(cb::bit_xor(cb::bit_not(0), 5), 8));
  return 0;
}
