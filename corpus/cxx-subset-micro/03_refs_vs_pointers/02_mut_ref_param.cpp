#include <cstdint>
#include <cstdio>

void swap_vals(std::int32_t& a, std::int32_t& b) {
  std::int32_t t = a;
  a = b;
  b = t;
}

int main() {
  std::int32_t x = 11;
  std::int32_t y = 29;
  swap_vals(x, y);
  std::printf("checksum=%d\n", x * 10 + y);
  return 0;
}
