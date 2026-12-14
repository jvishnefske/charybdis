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
inline auto origin() { return Point{0, 0}; }
} // namespace geo

namespace {
struct Counter {
  int hits;
};
auto bump(Counter c) { return Counter{c.hits + 1}; }
} // namespace

auto make_box(int w, int h) { return geo::detail::Box{geo::origin(), geo::Point{w, h}}; }

int main() {
  auto b = make_box(4, 3);
  auto area = (b.hi.x - b.lo.x) * (b.hi.y - b.lo.y);
  auto c = bump(bump(Counter{0}));
  auto o = geo::origin();
  std::printf("%d %d %d\n", area, c.hits, o.x + o.y);
  return area == 12 ? 0 : 1;
}
