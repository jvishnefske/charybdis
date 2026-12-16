#include <cstdint>
#include <cstdio>
#include <limits>
int main() {
  volatile std::int32_t a = std::numeric_limits<std::int32_t>::min();
  volatile std::int32_t b = -1;
  std::printf("%d\n", a / b);
  return 0;
}
