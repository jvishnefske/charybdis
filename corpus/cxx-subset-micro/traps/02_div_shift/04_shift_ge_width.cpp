#include <cstdint>
#include <cstdio>
int main() {
  volatile std::uint32_t a = 1;
  volatile std::uint32_t s = 32;
  std::printf("%u\n", a << s);
  return 0;
}
