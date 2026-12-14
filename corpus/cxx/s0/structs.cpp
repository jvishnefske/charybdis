#include "charybdis.hpp"

// Aggregate structs: nesting, arrays of structs, copies that do not alias,
// passing by const T& and T&, and returning structs by value.

struct Point {
  std::int32_t x;
  std::int32_t y;
};

struct Rect {
  Point lo;
  Point hi;
};

struct Polygon {
  std::array<Point, 4> corners;
  std::uint8_t tag;
};

Point add_points(const Point& a, const Point& b);

std::int64_t area(const Rect& r);

void translate(Rect& r, const Point& d);

Rect bounding(const Polygon& p);

void print_point(const Point& p);

Point add_points(const Point& a, const Point& b) {
  return Point{.x = cb::add(a.x, b.x), .y = cb::add(a.y, b.y)};
}

std::int64_t area(const Rect& r) {
  const std::int64_t w = static_cast<std::int64_t>(cb::sub(r.hi.x, r.lo.x));
  const std::int64_t h = static_cast<std::int64_t>(cb::sub(r.hi.y, r.lo.y));
  return cb::mul(w, h);
}

void translate(Rect& r, const Point& d) {
  r.lo = add_points(r.lo, d);
  r.hi = add_points(r.hi, d);
}

Rect bounding(const Polygon& p) {
  Rect r = Rect{.lo = p.corners[0], .hi = p.corners[0]};
  for (const Point& c : p.corners) {
    if (c.x < r.lo.x) {
      r.lo.x = c.x;
    }
    if (c.y < r.lo.y) {
      r.lo.y = c.y;
    }
    if (c.x > r.hi.x) {
      r.hi.x = c.x;
    }
    if (c.y > r.hi.y) {
      r.hi.y = c.y;
    }
  }
  return r;
}

void print_point(const Point& p) {
  cb::print("(");
  cb::print(p.x);
  cb::print(", ");
  cb::print(p.y);
  cb::print(")");
}

int main() {
  const Point a = Point{.x = 1, .y = 2};
  const Point b = Point{.x = -4, .y = 10};
  print_point(add_points(a, b));
  cb::println("");
  Rect r = Rect{.lo = Point{.x = 0, .y = 0}, .hi = Point{.x = 3, .y = 5}};
  cb::println(area(r));
  Rect copy = r;
  translate(r, b);
  print_point(r.lo);
  print_point(r.hi);
  cb::println("");
  print_point(copy.lo);
  print_point(copy.hi);
  cb::println("");
  cb::println(area(r) == area(copy));
  Polygon poly = Polygon{.corners = std::array<Point, 4>{Point{.x = 2, .y = -1}, Point{.x = 7, .y = 3}, Point{.x = -2, .y = 4}, Point{.x = 0, .y = 9}}, .tag = std::uint8_t{7}};
  const Rect bb = bounding(poly);
  print_point(bb.lo);
  print_point(bb.hi);
  cb::println("");
  cb::println(area(bb));
  Polygon other = poly;
  other.corners[1].x = 100;
  other.tag = std::uint8_t{8};
  cb::println(poly.corners[1].x);
  cb::println(other.corners[1].x);
  cb::println(poly.tag);
  cb::println(other.tag);
  std::array<Rect, 3> rects = std::array<Rect, 3>{r, copy, bb};
  std::int64_t total = 0L;
  for (Rect& x : rects) {
    translate(x, a);
    total = cb::add(total, area(x));
  }
  cb::println(total);
  print_point(rects[2].lo);
  cb::println("");
  return cb::narrow<std::int32_t>(cb::rem(total, 100L));
}
