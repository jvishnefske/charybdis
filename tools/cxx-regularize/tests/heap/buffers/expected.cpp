#include "charybdis.hpp"
#include <cstdio>

// Heap arrays sized at run time: subscripts only, freed with delete[].
long fib(int n) {
  std::vector<std::int64_t> memo(static_cast<std::size_t>(n + 1));
  memo[0] = 0;
  if (n > 0) {
    memo[1] = 1;
  }
  for (int i = 2; i <= n; ++i) {
    memo[i] = memo[i - 1] + memo[i - 2];
  }
  long r = memo[n];
  return r;
}

int main() {
  unsigned long count = 8;
  std::vector<std::uint8_t> bytes(static_cast<std::size_t>(count));
  for (unsigned long i = 0; i < count; ++i) {
    bytes[i] = static_cast<unsigned char>(i * 31);
  }
  int sum = 0;
  for (unsigned long i = 0; i < count; ++i) {
    sum += bytes[i];
  }
  std::vector<std::int32_t> fixed(4);
  for (int i = 0; i < 4; ++i) {
    fixed[i] = i * i;
  }
  std::printf("%ld %ld %d %d\n", fib(10), fib(50), sum, fixed[3]);
  return 0;
}
