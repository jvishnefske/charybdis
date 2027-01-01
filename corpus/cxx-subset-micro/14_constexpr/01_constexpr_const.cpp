#include <cstdint>
#include <cstdio>

constexpr std::int32_t LIMIT = 15;

int main() {
  std::printf("checksum=%d\n", LIMIT * 2);
  return 0;
}
