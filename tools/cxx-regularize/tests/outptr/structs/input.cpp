#include <cstdio>

struct Point {
  int x;
  int y;
};

struct Stats {
  int count;
  long sum;
  Point last;
  long mean() const { return sum / count; }
};

// Members reached through `->`, the whole object assigned through `*`,
// and the argument a member of a struct or an array element.
void record(Stats *s, Point p) {
  s->count++;
  s->sum += p.x + p.y;
  s->last = p;
}

void translate(Point *p, int dx, int dy) {
  p->x += dx;
  p->y += dy;
}

// A const member function called through `->`.
long report(const Stats *s) { return s->mean() + s->last.x; }

void reset(Point *p) { *p = Point{0, 0}; }

int main() {
  Stats st = {0, 0, {0, 0}};
  Point pts[3] = {{1, 2}, {3, 4}, {5, 6}};
  for (int i = 0; i < 3; ++i) {
    translate(&pts[i], 10, -1);
    record(&st, pts[i]);
  }
  translate(&st.last, 1, 1);
  std::printf("%d %ld (%d, %d)\n", st.count, st.sum, st.last.x, st.last.y);
  std::printf("%ld\n", report(&st));
  reset(&(st.last));
  std::printf("(%d, %d)\n", st.last.x, st.last.y);
  return 0;
}
