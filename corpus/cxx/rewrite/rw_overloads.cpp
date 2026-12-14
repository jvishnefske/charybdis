// Rewrite target: overloading. The rewriter must give each overload a
// distinct name (derived from its parameter types) and rename the calls
// clang resolved to it; int/long/unsigned become fixed-width types and
// std::string concatenation becomes a copy plus append.
#include <cstdio>
#include <string>

int twice(int x) { return 2 * x; }
long twice(long x) { return 2 * x; }
std::string twice(const std::string &s) { return s + s; }

int area(int side) { return side * side; }
int area(int w, int h) { return w * h; }

void show(int x) { printf("int %d\n", x); }
void show(unsigned x) { printf("unsigned %u\n", x); }
void show(const char *s) { printf("text %s\n", s); }

int main() {
  printf("%d\n", twice(21));
  printf("%ld\n", twice(3000000000L));
  printf("%s\n", twice(std::string("ab")).c_str());
  printf("%d %d\n", area(4), area(3, 5));
  show(-1);
  show(1u);
  show("x");
  return 0;
}
