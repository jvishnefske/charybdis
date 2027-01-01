#include "charybdis.hpp"

// S1 Box<T> as std::unique_ptr<T> (never null): std::make_unique, ->, *b,
// a box as a struct field, a box passed on by const T& through *b, a box
// returned from a function, and a box moved once with std::move.

struct Point {
  std::int32_t x;
  std::int32_t y;
};

struct Sprite {
  std::uint16_t id;
  std::unique_ptr<Point> pos;
};

std::int32_t manhattan(const Point& p);

std::unique_ptr<Point> boxed_origin();

void nudge(Point& p, std::int32_t d);

std::int32_t manhattan(const Point& p) {
  const std::int32_t ax = p.x < 0 ? cb::neg(p.x) : p.x;
  const std::int32_t ay = p.y < 0 ? cb::neg(p.y) : p.y;
  return cb::add(ax, ay);
}

std::unique_ptr<Point> boxed_origin() {
  return std::make_unique<Point>(Point{.x = 0, .y = 0});
}

void nudge(Point& p, std::int32_t d) {
  p.x = cb::add(p.x, d);
  p.y = cb::sub(p.y, d);
}

int main() {
  std::unique_ptr<Point> b = std::make_unique<Point>(Point{.x = 3, .y = -4});
  cb::println(b->x);
  cb::println(manhattan(*b));
  b->x = 10;
  nudge(*b, 2);
  const Point copy = *b;
  cb::print(copy.x);
  cb::print(" ");
  cb::println(copy.y);
  const std::unique_ptr<Point> o = boxed_origin();
  cb::println(manhattan(*o));
  Sprite s = Sprite{.id = std::uint16_t{9}, .pos = std::make_unique<Point>(Point{.x = -7, .y = 1})};
  s.pos->y = cb::mul(s.pos->y, 5);
  cb::println(s.id);
  cb::println(manhattan(*s.pos));
  const std::unique_ptr<Point> moved = std::move(b);
  cb::println(moved->x);
  const std::unique_ptr<std::vector<std::int32_t>> bv = std::make_unique<std::vector<std::int32_t>>(std::vector<std::int32_t>{1, 2, 3});
  cb::println(bv->size());
  return 0;
}
