#include <cstdint>
#include <cstdio>

namespace ops {
std::int32_t sub(std::int32_t a, std::int32_t b) { return a - b; }
}

using namespace ops;

int main() {
  std::printf("checksum=%d\n", sub(50, 8));
  return 0;
}
