#include <cstdint>
#include <cstdio>
int main() {
  volatile std::int32_t a = 10;
  volatile std::int32_t b = 0;
  std::printf("%d\n", a / b);
  return 0;
}
