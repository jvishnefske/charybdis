#include <cstdint>
#include <cstdio>

namespace util {
std::int32_t inc(std::int32_t x) { return x + 1; }
}

using util::inc;

int main() {
  std::printf("checksum=%d\n", inc(41));
  return 0;
}
