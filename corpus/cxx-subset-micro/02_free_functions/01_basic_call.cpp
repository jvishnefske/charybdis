#include <cstdint>
#include <cstdio>

std::int32_t mul_add(std::int32_t a, std::int32_t b, std::int32_t c) {
  return a * b + c;
}

int main() {
  std::printf("checksum=%d\n", mul_add(6, 7, 11));
  return 0;
}
