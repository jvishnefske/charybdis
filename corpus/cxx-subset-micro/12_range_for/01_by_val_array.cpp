#include <array>
#include <cstdint>
#include <cstdio>

int main() {
  std::array<std::int32_t, 4> a{2, 4, 6, 8};
  std::int32_t s = 0;
  for (const std::int32_t x : a) s += x;
  std::printf("checksum=%d\n", s);
  return 0;
}
