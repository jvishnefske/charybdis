#include <cstdint>
#include <cstdio>
#include <vector>
std::vector<std::int32_t> make_v() {
  std::vector<std::int32_t> v{4, 5, 6};
  return v;
}
int main() {
  std::vector<std::int32_t> r = make_v();
  std::printf("%zu\n", r.size());
  return 0;
}
