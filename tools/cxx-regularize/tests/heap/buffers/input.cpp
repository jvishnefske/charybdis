#include <cstdio>

// Heap arrays sized at run time: subscripts only, freed with delete[].
long fib(int n) {
  long *memo = new long[n + 1];
  memo[0] = 0;
  if (n > 0) {
    memo[1] = 1;
  }
  for (int i = 2; i <= n; ++i) {
    memo[i] = memo[i - 1] + memo[i - 2];
  }
  long r = memo[n];
  delete[] memo;
  return r;
}

int main() {
  unsigned long count = 8;
  unsigned char *bytes = new unsigned char[count]();
  for (unsigned long i = 0; i < count; ++i) {
    bytes[i] = static_cast<unsigned char>(i * 31);
  }
  int sum = 0;
  for (unsigned long i = 0; i < count; ++i) {
    sum += bytes[i];
  }
  delete[] bytes;
  int *fixed = new int[4];
  for (int i = 0; i < 4; ++i) {
    fixed[i] = i * i;
  }
  std::printf("%ld %ld %d %d\n", fib(10), fib(50), sum, fixed[3]);
  delete[] fixed;
  return 0;
}
