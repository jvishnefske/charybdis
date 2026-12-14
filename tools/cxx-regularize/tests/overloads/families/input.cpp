#include <cstdio>
#include <string>

struct Point {
  int x;
  int y;
};

int max(int a, int b) { return a > b ? a : b; }
long max(long a, long b) { return a > b ? a : b; }
unsigned max(unsigned a, unsigned b) { return a > b ? a : b; }

void print(int v) { std::printf("int %d\n", v); }
void print(long v) { std::printf("long %ld\n", v); }
void print(const Point &p) { std::printf("point %d %d\n", p.x, p.y); }
void print(const std::string &s) { std::printf("string %s\n", s.c_str()); }
void print() { std::printf("nothing\n"); }

static int twice(int v);
static int twice(int v) { return v * 2; }
static short twice(short v) { return static_cast<short>(v * 2); }

int main() {
  print(max(3, 4));
  print(max(3L, -4L));
  print(static_cast<int>(max(3U, 9U)));
  print(Point{1, 2});
  print(std::string("hi"));
  print();
  long (*pick)(long, long) = max;
  print(pick(10L, 20L));
  print(twice(21));
  print(twice(static_cast<short>(4)));
  return 0;
}
