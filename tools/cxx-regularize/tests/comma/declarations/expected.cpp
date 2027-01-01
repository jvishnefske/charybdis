#include <cstdio>

// A comma as the initializer of a declaration: the left operands become
// statements before it, when that keeps the order.
int seq = 0;
int next() { return ++seq; }

int main() {
  next();
  int first = next();
  next();
  long wide = -7;
  seq += 10;
  const int fixed = seq * 2;
  printf("%d %ld %d %d\n", first, wide, fixed, seq);
  if (seq > 0) {
    next();
    unsigned u = 4000000000U;
    printf("%u\n", u);
  }
  // Kept: two declarators, a static, the variable named in its own
  // initializer, decltype(auto).
  int a = 1, b = (next(), 2);
  static int once = (next(), 3);
  int self = ((void)sizeof(self), 5);
  decltype(auto) ref = (next(), seq);
  printf("%d %d %d %d %d %d\n", a, b, once, self, ref, seq);
  return 0;
}
