#include <cstdint>
#include <cstdio>
#include <vector>
int main() {
  std::vector<std::int32_t> v{};
  v.pop_back();
  std::printf("ok\n");
  return 0;
}
