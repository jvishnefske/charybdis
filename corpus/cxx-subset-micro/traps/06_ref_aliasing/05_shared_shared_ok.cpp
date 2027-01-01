#include <cstdint>
#include <cstdio>
std::int32_t sum2(const std::int32_t& a, const std::int32_t& b) { return a + b; }
int main() {
  std::int32_t x = 15;
  std::printf("%d\n", sum2(x, x));
  return 0;
}
