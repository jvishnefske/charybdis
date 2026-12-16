#include <cstdint>
#include <cstdio>
#include <utility>
#include <vector>
int main() {
  std::vector<std::int32_t> a{1, 2, 3};
  std::vector<std::int32_t> b = std::move(a);
  a = std::vector<std::int32_t>{9};
  std::printf("%zu\n", a.size() + b.size());
  return 0;
}
