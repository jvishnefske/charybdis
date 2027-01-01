#include <cstdint>
#include <cstdio>
#include <vector>

int main() {
  std::vector<std::int32_t> v{1, 2, 3};
  v.push_back(4);
  v.push_back(5);
  std::int32_t s = 0;
  for (std::size_t i = 0; i < v.size(); ++i) s += v[i];
  std::printf("checksum=%d\n", s);
  return 0;
}
