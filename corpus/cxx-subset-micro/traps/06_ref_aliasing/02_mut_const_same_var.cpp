#include <cstdint>
#include <cstdio>
void add_from(std::int32_t& dst, const std::int32_t& src) { dst += src; dst += src; }
int main() {
  std::int32_t x = 10;
  add_from(x, x);
  std::printf("%d\n", x);
  return 0;
}
