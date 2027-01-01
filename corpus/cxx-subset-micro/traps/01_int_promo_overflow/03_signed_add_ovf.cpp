#include <cstdint>
#include <cstdio>
#include <limits>
int main() {
  volatile std::int32_t a = std::numeric_limits<std::int32_t>::max();
  volatile std::int32_t b = 1;
  std::int32_t r = a + b;
  std::printf("%d\n", r);
  return 0;
}
