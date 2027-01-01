#include "charybdis.hpp"
#include <cstdio>

// Division truncates toward zero and the remainder takes the dividend's
// sign; shifts of negative values are defined since C++20.
int gcd(int a, int b) {
  while (b != 0) {
    int t = cb::rem(a, b);
    a = b;
    b = t;
  }
  return a < 0 ? cb::neg(a) : a;
}

int main() {
  int pairs[8] = {7, 2, -7, 2, 7, -2, -7, -2};
  for (int i = 0; i < 8; i = cb::add(i, 2)) {
    std::printf("%d %d %d\n", cb::div(pairs[i], pairs[cb::add(i, 1)]), cb::rem(pairs[i], pairs[cb::add(i, 1)]), gcd(pairs[i], cb::mul(pairs[cb::add(i, 1)], 3)));
  }
  int neg = -40;
  std::printf("%d %d %d\n", cb::shr(neg, 3), cb::shl(neg, 2), cb::shl(-1, 31));
  unsigned u = 0xF0000000u;
  std::printf("%u %u %u\n", cb::shr(u, 28), cb::shl(u, 3), cb::div(u, 3u));
  long l = -9000000000L;
  std::printf("%ld %ld\n", cb::div(l, 7L), cb::rem(l, 7L));
  return gcd(84, -36);
}
