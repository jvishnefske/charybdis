#include <cstdint>
#include <cstdio>
#include <vector>
int main() {
  std::vector<std::int32_t> v{10, 20, 30};
  volatile std::size_t idx = 3;
  std::printf("%d\n", v[idx] == 999999 ? 1 : 0);
  return 0;
}
