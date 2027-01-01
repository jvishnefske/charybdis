#include <cstdint>
#include <cstdio>

std::int32_t read_or_zero(const std::int32_t* p) {
  if (p == nullptr) return 0;
  return *p;
}

int main() {
  std::int32_t v = 77;
  std::printf("checksum=%d\n", read_or_zero(&v) + read_or_zero(nullptr));
  return 0;
}
