#include <array>
#include <cstdint>
#include <cstdio>

template <std::size_t N>
std::int32_t sum_arr(const std::array<std::int32_t, N>& a) {
  std::int32_t s = 0;
  for (std::size_t i = 0; i < N; ++i) s += a[i];
  return s;
}

int main() {
  std::array<std::int32_t, 3> a{1, 2, 3};
  std::array<std::int32_t, 5> b{10, 20, 30, 40, 50};
  std::printf("checksum=%d\n", sum_arr(a) + sum_arr(b));
  return 0;
}
