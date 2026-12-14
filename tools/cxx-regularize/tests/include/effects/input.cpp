#include <cstdio>
#include <vector>

// printf evaluates every argument before it prints. The split form keeps
// that only when at most one argument has an effect and the others cannot
// see it.
int counter = 0;

int tick() {
  printf("<tick>");
  return ++counter;
}

int square(int x) { return x * x; }

int main() {
  int base = 10;
  std::vector<int> v = {4, 5, 6};
  // The effect is printed first: nothing to hoist.
  printf("%d is first\n", tick());
  // One effect after a literal: hoisted, the other operands are locals.
  printf("base=%d tick=%d size=%zu\n", base, tick(), v.size());
  // An effect in the last position, a local that does not escape.
  for (int i = 0; i < 3; ++i) {
    printf("i=%d sq=%d\n", i, square(i));
  }
  // A global read next to the call that changes it: kept.
  printf("counter=%d tick=%d\n", counter, tick());
  // Two effects: kept (the order of evaluation is unspecified).
  printf("%d %d\n", square(2), square(3));
  // An argument whose address escapes: kept.
  int seen = 1;
  int *where = &seen;
  printf("seen=%d sq=%d\n", seen, square(*where));
  return counter;
}
