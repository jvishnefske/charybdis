#include <cstdio>
#include <string>

struct Point {
  int x;
  int y;
};

int max_i32_i32(int a, int b) { return a > b ? a : b; }
long max_i64_i64(long a, long b) { return a > b ? a : b; }
unsigned max_u32_u32(unsigned a, unsigned b) { return a > b ? a : b; }

void print_i32(int v) { std::printf("int %d\n", v); }
void print_i64(long v) { std::printf("long %ld\n", v); }
void print_cref_Point(const Point &p) { std::printf("point %d %d\n", p.x, p.y); }
void print_cref_string(const std::string &s) { std::printf("string %s\n", s.c_str()); }
void print_void() { std::printf("nothing\n"); }

static int twice_i32(int v);
static int twice_i32(int v) { return v * 2; }
static short twice_i16(short v) { return static_cast<short>(v * 2); }

int main() {
  print_i32(max_i32_i32(3, 4));
  print_i64(max_i64_i64(3L, -4L));
  print_i32(static_cast<int>(max_u32_u32(3U, 9U)));
  print_cref_Point(Point{1, 2});
  print_cref_string(std::string("hi"));
  print_void();
  long (*pick)(long, long) = max_i64_i64;
  print_i64(pick(10L, 20L));
  print_i32(twice_i32(21));
  print_i32(twice_i16(static_cast<short>(4)));
  return 0;
}
