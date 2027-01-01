#include <cstdint>
#include <cstdio>
#include <vector>

struct Item { std::int32_t k; std::int32_t v; };

int main() {
  std::vector<Item> items{Item{1, 10}, Item{2, 20}, Item{3, 30}};
  std::int32_t s = 0;
  for (const Item& it : items) s += it.k * it.v;
  std::printf("checksum=%d\n", s);
  return 0;
}
