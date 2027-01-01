#include <array>
#include <cstdint>
#include <cstdio>
int main() {
  std::array<std::int32_t, 4> a{10, 20, 30, 40};
  std::printf("%d\n", a[2] + a[3]);
  return 0;
}
