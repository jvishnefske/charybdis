#include "charybdis.hpp"

// S1 sum types: `using S = std::variant<A, B, C>;` is Rust's enum with one
// payload per variant; construction S{e}; matching with
// switch (s.index()) and const A& a = std::get<0>(s) per arm.

struct Circle {
  std::int32_t r;
};

struct Rect {
  std::int32_t w;
  std::int32_t h;
};

struct Tri {
  std::int32_t base;
  std::int32_t height;
};

using Shape = std::variant<Circle, Rect, Tri>;

std::int64_t area_x2(const Shape& s);

void describe(const Shape& s);

std::int64_t area_x2(const Shape& s) {
  std::int64_t a = 0L;
  switch (s.index()) {
    case 0: {
      const Circle& c = std::get<0>(s);
      const std::int64_t r = static_cast<std::int64_t>(c.r);
      a = cb::div(cb::mul(cb::mul(r, r), 628L), 100L);
      break;
    }
    case 1: {
      const Rect& r = std::get<1>(s);
      a = cb::mul(2L, cb::mul(static_cast<std::int64_t>(r.w), static_cast<std::int64_t>(r.h)));
      break;
    }
    case 2: {
      const Tri& t = std::get<2>(s);
      a = cb::mul(static_cast<std::int64_t>(t.base), static_cast<std::int64_t>(t.height));
      break;
    }
  }
  return a;
}

void describe(const Shape& s) {
  switch (s.index()) {
    case 0: {
      const Circle& c = std::get<0>(s);
      cb::print("circle r=");
      cb::println(c.r);
      break;
    }
    case 1: {
      const Rect& r = std::get<1>(s);
      cb::print("rect ");
      cb::print(r.w);
      cb::print("x");
      cb::println(r.h);
      break;
    }
    case 2: {
      const Tri& t = std::get<2>(s);
      cb::print("tri base=");
      cb::println(t.base);
      break;
    }
  }
}

int main() {
  std::vector<Shape> shapes = std::vector<Shape>{};
  shapes.push_back(Shape{Circle{.r = 10}});
  shapes.push_back(Shape{Rect{.w = 3, .h = 4}});
  shapes.push_back(Shape{Tri{.base = 6, .height = 5}});
  shapes.push_back(Shape{Rect{.w = 1, .h = 1}});
  std::int64_t total = 0L;
  for (const Shape& s : shapes) {
    describe(s);
    const std::int64_t a = area_x2(s);
    cb::println(a);
    total = cb::add(total, a);
  }
  cb::println(total);
  const Shape single = Shape{Tri{.base = 2, .height = 2}};
  describe(single);
  shapes[0] = single;
  describe(shapes[0]);
  return cb::narrow<std::int32_t>(shapes.size());
}
