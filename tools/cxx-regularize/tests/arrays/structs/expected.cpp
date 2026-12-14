#include "charybdis.hpp"
#include <cstdio>

// Arrays of structs (nested braces: the pass writes the extra pair) and an
// array field, initialised in aggregate initialisation and by default.
struct Point {
  int x;
  int y;
};

struct Polygon {
  int count;
  std::array<Point, 4> corners;
  std::array<std::int32_t, 2> tags = {7, 8};
};

int perimeterish(const Polygon &p) {
  int s = 0;
  for (int i = 0; i < p.count; ++i) {
    const Point &a = p.corners[i];
    const Point &b = p.corners[(i + 1) % p.count];
    int dx = a.x - b.x;
    int dy = a.y - b.y;
    s += (dx < 0 ? -dx : dx) + (dy < 0 ? -dy : dy);
  }
  return s;
}

int main() {
  std::array<Point, 3> path = {{{0, 0}, {3, 0}, {3, 4}}};
  Polygon square = {4, {{{0, 0}, {2, 0}, {2, 2}, {0, 2}}}};
  Polygon tri = {3, {{{path[0].x, path[0].y}, {path[1].x, path[1].y}, {path[2].x, path[2].y}}}, {1, 2}};
  Polygon copy = square;
  copy.corners[2].y = 5;
  std::printf("%d %d %d\n", perimeterish(square), perimeterish(tri), perimeterish(copy));
  std::printf("%d %d %d %d\n", square.tags[0], square.tags[1], tri.tags[0], tri.tags[1]);
  std::printf("%zu\n", sizeof(Polygon));
  return 0;
}
