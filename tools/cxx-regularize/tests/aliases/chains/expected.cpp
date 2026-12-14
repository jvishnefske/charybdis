#include "charybdis.hpp"
#include <cstdio>
#include <vector>

// Aliases of aliases: each use becomes the type at the end of the chain.
using Point = struct {
  std::int32_t x;
  std::int32_t y;
};

static std::int32_t perimeter(const std::vector<std::int32_t> &p) {
  std::int32_t s = 0;
  for (std::int32_t l : p) {
    s += l;
  }
  return s;
}

int main() {
  std::vector<std::int32_t> p = {3, 4, 5};
  std::vector<std::int32_t> more = p;
  more.push_back(6);
  Point o = {1, 2};
  std::printf("%d %d %d\n", perimeter(p), perimeter(more), o.x + o.y);
  return 0;
}
