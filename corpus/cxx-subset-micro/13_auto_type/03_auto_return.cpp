#include <cstdint>
#include <cstdio>

auto triple(std::int32_t x) {
  return x * 3;
}

int main() {
  std::printf("checksum=%d\n", triple(11));
  return 0;
}
