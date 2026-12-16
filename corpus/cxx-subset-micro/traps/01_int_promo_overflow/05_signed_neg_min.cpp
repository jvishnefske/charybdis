#include <cstdint>
#include <cstdio>
#include <limits>
int main() {
  volatile std::int32_t a = std::numeric_limits<std::int32_t>::min();
  std::int32_t r = -a;
  std::printf("%d\n", r);
  return 0;
}
