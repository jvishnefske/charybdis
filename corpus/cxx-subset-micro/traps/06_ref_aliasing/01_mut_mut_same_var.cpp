#include <cstdint>
#include <cstdio>
void add_both(std::int32_t& a, std::int32_t& b) { a += 5; b += 7; }
int main() {
  std::int32_t x = 10;
  add_both(x, x);
  std::printf("%d\n", x);
  return 0;
}
