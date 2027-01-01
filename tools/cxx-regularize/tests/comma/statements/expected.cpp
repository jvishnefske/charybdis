#include <cstdio>

// Commas as statement separators: the swap idiom, paired updates in
// branches and loop bodies, a label and a switch case.
struct Pair {
  int lo;
  int hi;
};

int calls = 0;
int note(int v) {
  printf("note %d\n", v);
  ++calls;
  return v;
}

void order(Pair &p) {
  int t;
  if (p.lo > p.hi) {
    t = p.lo;
    p.lo = p.hi;
    p.hi = t;
  }
}

int main() {
  Pair ps[3] = {{5, 1}, {-2, 7}, {0, 0}};
  for (Pair &p : ps) {
    order(p);
    printf("[%d,%d]\n", p.lo, p.hi);
  }
  int a = 0, b = 0;
  a = 10;
  b = -10;
  a += 1;
  b -= 1;
  note(a);
  note(b);
  note(a + b);
  int n = 3;
  while (n > 0) {
    --n;
    ++a;
  }
  switch (a % 3) {
  case 0:
    a = 0;
    b = 0;
    break;
  default:
    a = 1;
    b = 1;
    break;
  }
  if (a == b) {
    note(1);
    note(2);
  } else {
    note(3);
    note(4);
  }
  printf("%d %d %d %d\n", a, b, n, calls);
  return 0;
}
