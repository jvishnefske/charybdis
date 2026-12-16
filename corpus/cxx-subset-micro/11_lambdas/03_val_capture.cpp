#include <cstdint>
#include <cstdio>

int main() {
  std::int32_t k = 4;
  auto mul_k = [k](std::int32_t x) -> std::int32_t { return x * k; };
  k = 99;
  std::printf("checksum=%d\n", mul_k(6));
  return 0;
}
