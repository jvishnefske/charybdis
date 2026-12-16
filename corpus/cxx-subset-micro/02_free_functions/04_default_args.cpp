#include <cstdint>
#include <cstdio>

std::int32_t scale(std::int32_t x, std::int32_t factor = 3, std::int32_t bias = 1) {
  return x * factor + bias;
}

int main() {
  std::int32_t r = scale(4) + scale(4, 5) + scale(4, 5, 2);
  std::printf("checksum=%d\n", r);
  return 0;
}
