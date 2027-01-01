#include <cstdint>
#include <cstdio>

int main() {
  auto x = std::int32_t{7};
  auto y = x * 6;
  std::printf("checksum=%d\n", y);
  return 0;
}
