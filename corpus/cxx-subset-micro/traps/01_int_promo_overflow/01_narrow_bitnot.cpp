#include <cstdint>
#include <cstdio>
int main() {
  volatile std::uint8_t x = 1;
  int r = ~x;
  std::printf("%d\n", r);
  return 0;
}
