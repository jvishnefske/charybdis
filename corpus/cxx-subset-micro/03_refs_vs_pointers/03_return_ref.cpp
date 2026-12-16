#include <cstdint>
#include <cstdio>

const std::int32_t& pick_max(const std::int32_t& a, const std::int32_t& b) {
  return a > b ? a : b;
}

int main() {
  std::int32_t x = 14;
  std::int32_t y = 27;
  std::printf("checksum=%d\n", pick_max(x, y));
  return 0;
}
