// Rewrite target: locals declared without an initialiser and assigned
// before use. The rewriter must move each first assignment into the
// declaration (`int r; if (..) r = a; else r = b;` becomes a
// `const std::int32_t r = c ? a : b;` or an initialised mutable local),
// using the definite-assignment facts clang's CFG gives.
#include <cstdio>

int classify(int n) {
  int code;
  if (n < 0) {
    code = -1;
  } else if (n == 0) {
    code = 0;
  } else {
    code = 1;
  }
  return code;
}

int main() {
  int a;
  int b;
  a = 12;
  b = 30;
  int g;
  int x = a;
  int y = b;
  while (y != 0) {
    int t;
    t = x % y;
    x = y;
    y = t;
  }
  g = x;
  printf("gcd(%d, %d) = %d\n", a, b, g);
  int sum;
  sum = 0;
  for (int i = -2; i <= 2; i++) {
    int c;
    c = classify(i);
    printf("classify(%d) = %d\n", i, c);
    sum += c * i;
  }
  printf("sum %d\n", sum);
  long big;
  big = 1L << 40;
  printf("big %ld\n", big);
  return 0;
}
