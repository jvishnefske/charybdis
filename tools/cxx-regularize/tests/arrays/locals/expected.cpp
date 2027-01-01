#include "charybdis.hpp"
#include <cstdio>

// Local tables: subscripts, range-for, sizeof, an unsized declaration and
// an uninitialised buffer that is filled before it is read.
int main() {
  std::array<std::int32_t, 5> squares = {0, 1, 4, 9, 16};
  const std::array<std::int32_t, 6> primes = {2, 3, 5, 7, 11, 13};
  std::array<std::uint8_t, 4> hist = {};
  std::array<std::int64_t, 3> acc;
  for (int i = 0; i < 3; ++i) {
    acc[i] = 100L * i;
  }
  int total = 0;
  for (int s : squares) {
    total += s;
  }
  for (int i = 0; i < 6; ++i) {
    hist[primes[i] % 4]++;
  }
  std::printf("%d %zu %zu\n", total, sizeof(squares), sizeof primes / sizeof primes[0]);
  std::printf("%d %d %d %d\n", hist[0], hist[1], hist[2], hist[3]);
  std::printf("%ld %ld %ld\n", acc[0], acc[1], acc[2]);
  return 0;
}
