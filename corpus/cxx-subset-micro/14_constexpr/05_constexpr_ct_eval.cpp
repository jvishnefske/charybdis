#include <cstdint>
#include <cstdio>

constexpr std::int32_t fact(std::int32_t n) {
  std::int32_t r = 1;
  for (std::int32_t i = 2; i <= n; ++i) r *= i;
  return r;
}

constexpr std::int32_t F6 = fact(6);

int main() {
  std::printf("checksum=%d\n", F6);
  return 0;
}
