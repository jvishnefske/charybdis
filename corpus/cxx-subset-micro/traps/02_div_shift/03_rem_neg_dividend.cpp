#include <cstdint>
#include <cstdio>
int main() {
  volatile std::int32_t a = -7;
  volatile std::int32_t b = 3;
  std::printf("%d\n", a % b);
  return 0;
}
