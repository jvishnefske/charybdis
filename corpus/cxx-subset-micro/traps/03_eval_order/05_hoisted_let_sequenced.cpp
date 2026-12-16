#include <cstdint>
#include <cstdio>
std::int32_t bump(std::int32_t& x, std::int32_t d) { x = x * 10 + d; return x; }
std::int32_t combine(std::int32_t a, std::int32_t b) { return a * 100 + b; }
int main() {
  std::int32_t g = 0;
  const std::int32_t a = bump(g, 1);
  const std::int32_t b = bump(g, 2);
  std::printf("%d\n", combine(a, b));
  return 0;
}
