#include <cstdint>
#include <cstdio>

std::int32_t mix(std::int32_t x) { return x + 10; }
std::int32_t mix(std::int32_t x, std::int32_t y) { return x * y; }

int main() {
  std::printf("checksum=%d\n", mix(5) + mix(3, 4));
  return 0;
}
