#include <cstdint>
#include <cstdio>
static std::int32_t g = 0;
std::int32_t bump(std::int32_t d) { g = g * 10 + d; return g; }
std::int32_t combine(std::int32_t a, std::int32_t b) { return a * 100 + b; }
int main() {
  std::printf("%d\n", combine(bump(1), bump(2)));
  return 0;
}
