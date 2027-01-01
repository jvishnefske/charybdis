#include <cstdint>
#include <cstdio>
void swap2(std::int32_t& a, std::int32_t& b) { std::int32_t t = a; a = b; b = t; }
int main() {
  std::int32_t x = 10;
  std::int32_t y = 20;
  swap2(x, y);
  std::printf("%d\n", x * 100 + y);
  return 0;
}
