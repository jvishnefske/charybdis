#include <array>
#include <cstdint>
#include <cstdio>
int main() {
  std::array<std::int32_t, 4> a{10, 20, 30, 40};
  volatile std::size_t idx = 4;
  std::printf("%d\n", a[idx] == 999999 ? 1 : 0);
  return 0;
}
