#include "charybdis.hpp"
#include <cstdio>

// Types in named, nested and anonymous namespaces are spelled so that the
// name denotes them where the auto was.
namespace geo {
struct Point {
  int x;
  int y;
};
namespace detail {
struct Box {
  Point lo;
  Point hi;
};
} // namespace detail
inline geo::Point origin() { return Point{0, 0}; }
} // namespace geo

namespace {
struct Counter {
  int hits;
};
Counter bump(Counter c) { return Counter{c.hits + 1}; }
} // namespace

geo::detail::Box make_box(int w, int h) { return geo::detail::Box{geo::origin(), geo::Point{w, h}}; }

int main() {
  geo::detail::Box b = make_box(4, 3);
  std::int32_t area = (b.hi.x - b.lo.x) * (b.hi.y - b.lo.y);
  Counter c = bump(bump(Counter{0}));
  geo::Point o = geo::origin();
  std::printf("%d %d %d\n", area, c.hits, o.x + o.y);
  return area == 12 ? 0 : 1;
}
