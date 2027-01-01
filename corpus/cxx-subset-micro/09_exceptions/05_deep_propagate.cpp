#include <cstdint>
#include <cstdio>

std::int32_t f3(std::int32_t x) { if (x == 0) throw 55; return 100 / x; }
std::int32_t f2(std::int32_t x) { return f3(x) + 1; }
std::int32_t f1(std::int32_t x) { return f2(x) + 2; }

int main() {
  std::int32_t r = 0;
  try {
    r = f1(0);
  } catch (int e) {
    r = e;
  }
  std::printf("checksum=%d\n", r);
  return 0;
}
