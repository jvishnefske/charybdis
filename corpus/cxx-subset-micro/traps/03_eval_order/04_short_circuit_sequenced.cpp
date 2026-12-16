#include <cstdint>
#include <cstdio>
bool step(std::int32_t& x, std::int32_t d, bool res) { x += d; return res; }
int main() {
  std::int32_t x = 0;
  bool ok = step(x, 10, false) && step(x, 100, true);
  std::printf("%d:%d\n", ok ? 1 : 0, x);
  return 0;
}
