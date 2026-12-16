#include <cstdint>
#include <cstdio>
int main() {
  volatile bool cond = false;
  std::int32_t x;
  if (cond) { x = 42; }
  std::printf("%d\n", x);
  return 0;
}
