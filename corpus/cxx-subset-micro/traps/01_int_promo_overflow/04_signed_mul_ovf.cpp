#include <cstdint>
#include <cstdio>
int main() {
  volatile std::int32_t a = 100000;
  std::int32_t r = a * a;
  std::printf("%d\n", r);
  return 0;
}
