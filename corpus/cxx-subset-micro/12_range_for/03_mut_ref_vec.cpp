#include <cstdint>
#include <cstdio>
#include <vector>

int main() {
  std::vector<std::int32_t> v{1, 2, 3, 4};
  for (std::int32_t& x : v) x = x * 3;
  std::int32_t s = 0;
  for (const std::int32_t& x : v) s += x;
  std::printf("checksum=%d\n", s);
  return 0;
}
