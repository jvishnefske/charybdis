#include "charybdis.hpp"
#include <cstdio>

struct Point {
  int x;
  int y;
  Point(int x, int y) : x(x), y(y) {}
  int norm1() const { return (x < 0 ? -x : x) + (y < 0 ? -y : y); }
};

struct Counter {
  long count;
  long limit;
};

// Single objects owned by one local: trivially destructible, so the delete
// may sit anywhere after the last use.
int main() {
  std::unique_ptr<Point> p = std::make_unique<Point>(3, -4);
  p->x += 1;
  int n = p->norm1();
  std::unique_ptr<Counter> c = std::make_unique<Counter>();
  for (int i = 0; i < 10; ++i) {
    c->count += i;
  }
  c->limit = 100;
  std::printf("%d %ld %ld\n", n, c->count, c->limit);
  std::unique_ptr<std::int32_t> answer = std::make_unique<std::int32_t>(41);
  *answer += 1;
  std::printf("%d\n", *answer);
  return 0;
}
