#include <cstdint>
#include <cstdio>

namespace math {
std::int32_t add(std::int32_t a, std::int32_t b) { return a + b; }
}

int main() {
  std::printf("checksum=%d\n", math::add(18, 24));
  return 0;
}
