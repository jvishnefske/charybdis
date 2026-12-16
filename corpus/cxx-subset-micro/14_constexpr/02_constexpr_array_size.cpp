#include <array>
#include <cstdint>
#include <cstdio>

constexpr std::size_t N = 5;

int main() {
  std::array<std::int32_t, N> a{1, 2, 3, 4, 5};
  std::int32_t s = 0;
  for (std::size_t i = 0; i < N; ++i) s += a[i];
  std::printf("checksum=%d\n", s);
  return 0;
}
