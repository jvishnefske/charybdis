#include <cstdint>
#include <cstdio>

int main() {
  const auto sq = [](std::int32_t x) -> std::int32_t { return x * x; };
  std::printf("checksum=%d\n", sq(7) + sq(3));
  return 0;
}
