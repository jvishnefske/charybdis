#include <cstdint>
#include <cstdio>

int main() {
  std::int32_t a = 8;
  decltype(a) b = a + 12;
  std::printf("checksum=%d\n", b);
  return 0;
}
