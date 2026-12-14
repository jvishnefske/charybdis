// Overloads found by argument-dependent lookup are renamed too: the new
// name is found through the same associated namespace. A group whose name
// some unqualified call resolves to another function is refused.
#include <cstdio>

namespace geo {
struct Circle {
  int r;
};
struct Square {
  int side;
};
static int area_cref_Circle(const Circle &c) { return 3 * c.r * c.r; }
static int area_cref_Square(const Square &s) { return s.side * s.side; }
} // namespace geo

namespace ui {
struct Label {
  const char *text;
};
static void show(const Label &l) { std::printf("[%s]\n", l.text); }
} // namespace ui

namespace app {
static void show(int v) { std::printf("int %d\n", v); }
static void show(long v) { std::printf("long %ld\n", v); }

static void run() {
  show(1);
  show(2L);
  // Finds ui::show by argument-dependent lookup next to app::show: renaming
  // app::show could let lookup of `show` reach further scopes.
  show(ui::Label{"ok"});
}
} // namespace app

int main() {
  geo::Circle c{2};
  geo::Square s{5};
  std::printf("%d %d\n", area_cref_Circle(c), area_cref_Square(s));
  app::run();
  return 0;
}
