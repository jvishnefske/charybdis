#include <cstdint>
#include <cstdio>

void accumulate(std::int32_t& acc, std::int32_t x) {
  acc = acc + x * 2;
}

int main() {
  std::int32_t total = 5;
  accumulate(total, 10);
  accumulate(total, 7);
  std::printf("checksum=%d\n", total);
  return 0;
}
