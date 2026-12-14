#include <cstdio>
#include <cstdlib>

// A program that ends with abort(): printf's buffered output is lost when
// stdout is a pipe, cb::print's would not be. Every output call is kept.
int checked_div(int a, int b) {
  if (b == 0) {
    printf("division by zero\n");
    std::abort();
  }
  return a / b;
}

int main() {
  printf("start\n");
  for (int d = 3; d >= 0; --d) {
    printf("%d / %d = %d\n", 12, d, checked_div(12, d));
  }
  puts("unreachable");
  return 0;
}
