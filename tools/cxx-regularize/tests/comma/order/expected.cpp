#include <cstdio>
#include <string>
#include <vector>

// Calls whose arguments have side effects in more than one place: the order
// of evaluation is unspecified, so the pass reports them and changes
// nothing. Observers (size, empty) and sequenced operators are not reported.
int ticks = 0;
int tick() { return ++ticks; }

int pair(int a, int b) { return a * 100 + b; }

struct Vec2 {
  int x;
  int y;
  Vec2(int x, int y) : x(x), y(y) {}
};

Vec2 operator+(Vec2 a, Vec2 b) { return Vec2(a.x + b.x, a.y + b.y); }

int main() {
  std::vector<int> v = {1, 2, 3};
  std::string s = "abc";
  int r = pair(tick(), 7);
  int q = pair(static_cast<int>(v.size()), static_cast<int>(s.size()));
  Vec2 p(tick(), tick());
  Vec2 braced{tick(), tick()};
  Vec2 sum = Vec2(tick(), 1) + Vec2(2, tick());
  v.push_back(pair(1, 2));
  printf("%d %d\n", r, q);
  printf("%d %d %d %d %d\n", p.x + p.y, braced.x, braced.y, sum.x + sum.y, ticks);
  return 0;
}
