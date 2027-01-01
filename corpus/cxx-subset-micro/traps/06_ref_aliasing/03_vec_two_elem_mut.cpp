#include <cstdint>
#include <cstdio>
#include <vector>
void swap2(std::int32_t& a, std::int32_t& b) { std::int32_t t = a; a = b; b = t; }
int main() {
  std::vector<std::int32_t> v{10, 20, 30};
  swap2(v[0], v[2]);
  std::printf("%d\n", v[0] * 100 + v[2]);
  return 0;
}
