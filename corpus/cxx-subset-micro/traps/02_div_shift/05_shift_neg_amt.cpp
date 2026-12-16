#include <cstdint>
#include <cstdio>
int main() {
  volatile std::int32_t a = 8;
  volatile std::int32_t s = -1;
  std::printf("%d\n", a << s);
  return 0;
}
