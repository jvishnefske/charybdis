#include <cstdint>
#include <cstdio>
#include <vector>

int main() {
  std::vector<std::int32_t> v{5, 10, 15};
  std::int32_t s = 0;
  for (const std::int32_t& x : v) s += x;
  std::printf("checksum=%d\n", s);
  return 0;
}
