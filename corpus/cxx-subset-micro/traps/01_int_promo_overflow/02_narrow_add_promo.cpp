#include <cstdint>
#include <cstdio>
int main() {
  volatile std::uint8_t a = 200;
  volatile std::uint8_t b = 100;
  int r = a + b;
  std::printf("%d\n", r);
  return 0;
}
