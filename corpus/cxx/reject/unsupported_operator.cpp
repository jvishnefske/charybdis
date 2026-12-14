// expect: R-CXX-UNSUPPORTED
// why: a user-defined operator== on a struct is a construct the subset does not map, so the importer reports it rather than guess.
#include "charybdis.hpp"

struct Point {
  std::int32_t x;
  std::int32_t y;
};

bool operator==(const Point& a, const Point& b);

bool operator==(const Point& a, const Point& b) {
  return a.x == b.x && a.y == b.y;
}

int main() {
  const Point p = Point{.x = 1, .y = 2};
  const Point q = Point{.x = 1, .y = 2};
  cb::println(p == q);
  return 0;
}
