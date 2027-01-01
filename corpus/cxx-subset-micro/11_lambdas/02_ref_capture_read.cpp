#include <cstdint>
#include <cstdio>

int main() {
  const std::int32_t k = 10;
  const auto add_k = [&](std::int32_t x) -> std::int32_t { return x + k; };
  std::printf("checksum=%d\n", add_k(5) + add_k(8));
  return 0;
}
