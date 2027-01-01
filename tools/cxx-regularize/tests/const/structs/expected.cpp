#include <cstdio>

// Aggregates read through their fields and const member functions.
struct Point {
  int x;
  int y;
  int dot(const Point &o) const { return x * o.x + y * o.y; }
};

struct Rect {
  Point lo;
  Point hi;
  int corners[4];
  int area() const { return (hi.x - lo.x) * (hi.y - lo.y); }
  void grow(int d) {
    hi.x += d;
    hi.y += d;
  }
};

static Point shifted(Point p, int d) { return Point{p.x + d, p.y + d}; }

int main() {
  const Point a{1, 2};
  const Point b{3, 4};
  const Rect r{{0, 0}, {4, 5}, {1, 2, 3, 4}};
  Rect g{{0, 0}, {1, 1}, {0, 0, 0, 0}};
  g.grow(2);
  const Point c = shifted(a, 3);
  const Point copy = b;
  const int d = a.dot(b);
  const int corner = r.corners[2];
  std::printf("%d %d %d %d %d %d %d\n", d, r.area(), g.area(), c.x, c.y, copy.y, corner);
  return 0;
}
