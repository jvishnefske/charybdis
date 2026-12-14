#include <cstdio>
#include <vector>

// Aliases of aliases: each use becomes the type at the end of the chain.
using Coord = int;
using Point = struct {
  Coord x;
  Coord y;
};
typedef Coord Length;
using Lengths = std::vector<Length>;
typedef Lengths Path;

static Length perimeter(const Path &p) {
  Length s = 0;
  for (Length l : p) {
    s += l;
  }
  return s;
}

int main() {
  Path p = {3, 4, 5};
  Lengths more = p;
  more.push_back(6);
  Point o = {1, 2};
  std::printf("%d %d %d\n", perimeter(p), perimeter(more), o.x + o.y);
  return 0;
}
