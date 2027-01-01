#include <cstdint>
#include <cstdio>

std::int32_t fib(std::int32_t n) {
  if (n <= 1) return n;
  return fib(n - 1) + fib(n - 2);
}

int main() {
  std::printf("checksum=%d\n", fib(10));
  return 0;
}
