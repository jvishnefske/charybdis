#include <cstdio>

// Division truncates toward zero and the remainder takes the dividend's
// sign; shifts of negative values are defined since C++20.
int gcd(int a, int b) {
  while (b != 0) {
    int t = a % b;
    a = b;
    b = t;
  }
  return a < 0 ? -a : a;
}

int main() {
  int pairs[8] = {7, 2, -7, 2, 7, -2, -7, -2};
  for (int i = 0; i < 8; i = i + 2) {
    std::printf("%d %d %d\n", pairs[i] / pairs[i + 1], pairs[i] % pairs[i + 1], gcd(pairs[i], pairs[i + 1] * 3));
  }
  int neg = -40;
  std::printf("%d %d %d\n", neg >> 3, neg << 2, -1 << 31);
  unsigned u = 0xF0000000u;
  std::printf("%u %u %u\n", u >> 28, u << 3, u / 3u);
  long l = -9000000000L;
  std::printf("%ld %ld\n", l / 7, l % 7);
  return gcd(84, -36);
}
