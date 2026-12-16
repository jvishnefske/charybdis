#include <cstdint>
#include <cstdio>

namespace a::b {
std::int32_t mul(std::int32_t x, std::int32_t y) { return x * y; }
}

int main() {
  std::printf("checksum=%d\n", a::b::mul(6, 9));
  return 0;
}
