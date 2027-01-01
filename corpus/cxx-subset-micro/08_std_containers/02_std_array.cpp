#include <array>
#include <cstdint>
#include <cstdio>

int main() {
  std::array<std::int32_t, 4> a{3, 6, 9, 12};
  std::int32_t s = 0;
  for (std::size_t i = 0; i < a.size(); ++i) s += a[i];
  std::printf("checksum=%d\n", s);
  return 0;
}
