#include "slice_rt.hpp"

struct Point {
  std::int32_t x;
  std::int32_t y;
};

struct Rect {
  Point tl;
  Point br;
};

std::int32_t rect_area(const Rect& r) {
  const std::int32_t w = r.br.x - r.tl.x;
  const std::int32_t h = r.br.y - r.tl.y;
  return w * h;
}

int main() {
  const Rect r = Rect{.tl = Point{.x = 2, .y = 5}, .br = Point{.x = 14, .y = 21}};
  const std::int32_t a = rect_area(r);
  slice_rt::println(a);
  return 0;
}
