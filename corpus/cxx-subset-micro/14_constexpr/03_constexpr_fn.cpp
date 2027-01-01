#include <cstdint>
#include <cstdio>

constexpr std::int32_t sq(std::int32_t x) { return x * x; }

int main() {
  constexpr std::int32_t v = sq(9);
  std::printf("checksum=%d\n", v + sq(4));
  return 0;
}
