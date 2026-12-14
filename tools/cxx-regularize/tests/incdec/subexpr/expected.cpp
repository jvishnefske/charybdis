#include "charybdis.hpp"
#include <cstdio>

// Increments inside expressions of local variables nothing else can see.
struct Stack {
  int items[8];
  int top;
};

int pop(Stack &s) {
  int n = s.top;
  n = n - 1;
  int v = s.items[n];
  s.top = n;
  return v;
}

int last_of(const int *xs, int n) { n = n - 1; return xs[n]; }

int square(int x) { return x * x; }

int main() {
  int buf[6] = {0};
  int n = 0;
  buf[n] = 4;
  n = n + 1;
  buf[n] = -9;
  n = n + 1;
  buf[n++] = square(n);
  n = n - 1;
  int first = buf[n];
  const std::int32_t t1 = n;
  n = n - 1;
  int copy = buf[t1];
  std::printf("n=%d first=%d copy=%d\n", n, first, copy);
  // A postfix increment in a declaration and in a return.
  int idx = 1;
  const std::int32_t t2 = idx;
  idx = idx + 1;
  int got = buf[t2] + 100;
  std::printf("got=%d idx=%d\n", got, idx);
  Stack st{{3, 1, 4, 1, 5}, 5};
  int a = pop(st);
  int b = pop(st);
  std::printf("%d %d %d %d\n", a, b, st.top, last_of(buf, 3));
  // Two variables in one statement.
  int src[3] = {7, 8, 9};
  int dst[3] = {0, 0, 0};
  int i = 0, j = 2;
  dst[j] = src[i];
  j = j - 1;
  i = i + 1;
  dst[j] = src[i];
  j = j - 1;
  i = i + 1;
  std::printf("%d %d %d i=%d j=%d\n", dst[0], dst[1], dst[2], i, j);
  // A call argument.
  int calls = 0;
  std::printf("call %d\n", calls);
  calls = calls + 1;
  std::printf("calls=%d\n", calls);
  return 0;
}
