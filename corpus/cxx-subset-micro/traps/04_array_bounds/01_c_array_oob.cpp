#include <cstdint>
#include <cstdio>
int main() {
  std::int32_t a[4] = {10, 20, 30, 40};
  volatile std::size_t idx = 4;
  std::printf("%d\n", a[idx] == 999999 ? 1 : 0);
  return 0;
}
